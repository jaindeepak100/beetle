use crate::config::BeetleConfig;
use crate::ir::{
    create_finding, normalize_route_path, DetectionMethod, Evidence, Finding, Severity, SiteGraph,
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

fn is_noindex(robots: Option<&str>) -> bool {
    robots
        .map(|r| r.to_lowercase().contains("noindex"))
        .unwrap_or(false)
}

fn static_target_exists(root: &Path, path_only: &str) -> bool {
    let clean = path_only.trim_start_matches('/');
    if clean.is_empty() {
        return root.join("index.html").exists();
    }
    root.join(clean).exists()
        || root.join(format!("{clean}.html")).exists()
        || root.join(clean).join("index.html").exists()
}

pub fn check(
    graph: &SiteGraph,
    config: &BeetleConfig,
    sitemap_urls: &BTreeSet<String>,
    static_root: Option<&Path>,
) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut h1_index: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut title_index: BTreeMap<String, Vec<String>> = BTreeMap::new();

    let known_paths: BTreeSet<String> = graph.routes.values().map(|r| r.path.clone()).collect();
    let anchors_by_path: BTreeMap<String, BTreeSet<String>> = graph
        .routes
        .values()
        .map(|r| (r.path.clone(), r.anchor_ids.iter().cloned().collect()))
        .collect();

    for route in graph.routes.values() {
        let noindex = is_noindex(route.robots.as_deref());

        // 1. Live HTTP error status
        if let Some(code) = route.status_code {
            if code >= 400 {
                findings.push(create_finding(
                    "http_error_status",
                    Severity::P0,
                    DetectionMethod::Deterministic,
                    &route.id,
                    format!("HTTP {code} on {}", route.path),
                    format!("Route {} returned HTTP {code}.", route.url),
                    vec![Evidence {
                        route: Some(route.path.clone()),
                        selector: None,
                        excerpt: None,
                        observed_value: Some(serde_json::json!(code)),
                        source_type: Some(route.source_type),
                        source_location: route.source_location.clone(),
                        observation_id: None,
                    }],
                    vec![route.path.clone()],
                    vec![],
                    vec![route.template_id.clone()],
                    Some("Fix route handler or remove broken URL from internal links and sitemaps.".to_string()),
                    "beetle:structural",
                ));
            }
        }

        // 2. Redirect–canonical loop
        if let Some(canon) = &route.canonical_url {
            if !noindex && !route.redirect_chain.is_empty() {
                let canon_path = normalize_route_path(canon, &graph.base_url);
                if canon_path != route.path {
                    findings.push(create_finding(
                        "redirect_canonical_loop",
                        Severity::P0,
                        DetectionMethod::Deterministic,
                        &route.id,
                        format!("Redirect–canonical mismatch on {}", route.path),
                        format!(
                            "Route redirected to {} but emits canonical \"{canon}\".",
                            route.path
                        ),
                        vec![Evidence {
                            route: Some(route.path.clone()),
                            selector: Some("link[rel='canonical']".to_string()),
                            excerpt: Some(route.redirect_chain.join(" | ")),
                            observed_value: Some(serde_json::json!(canon)),
                            source_type: Some(route.source_type),
                            source_location: route.source_location.clone(),
                            observation_id: None,
                        }],
                        vec![route.path.clone()],
                        vec![],
                        vec![route.template_id.clone()],
                        Some("Ensure final URL and <link rel='canonical'> match exactly.".to_string()),
                        "beetle:structural",
                    ));
                }
            }
        }

        // 3. Native offline broken internal link check (replaces linkinator with zero port binding!)
        if config.check_static_links {
            if let Some(root) = static_root {
                for href in &route.outgoing_links {
                    let path_only = href.split('?').next().unwrap_or(href).split('#').next().unwrap_or(href);
                    let norm = normalize_route_path(path_only, &graph.base_url);
                    if !known_paths.contains(&norm) && !static_target_exists(root, &norm) {
                        findings.push(create_finding(
                            "broken_internal_link",
                            Severity::P0,
                            DetectionMethod::Deterministic,
                            &format!("{}::{norm}", route.id),
                            format!("Broken internal link to {norm} on {}", route.path),
                            format!("Link href=\"{href}\" on {} does not resolve to any built route or static file.", route.path),
                            vec![Evidence {
                                route: Some(route.path.clone()),
                                selector: Some(format!("a[href='{href}']")),
                                excerpt: None,
                                observed_value: Some(serde_json::json!(norm)),
                                source_type: Some(route.source_type),
                                source_location: route.source_location.clone(),
                                observation_id: None,
                            }],
                            vec![route.path.clone()],
                            vec![],
                            vec![route.template_id.clone()],
                            Some("Fix the broken href target or restore the missing route/asset.".to_string()),
                            "beetle:structural",
                        ));
                    }
                }

                // 3b. Native offline local static asset check (<img src>, <link rel="stylesheet">, <script src>)
                for asset_path in &route.local_assets {
                    let clean = asset_path.trim_start_matches('/');
                    if !clean.is_empty()
                        && !known_paths.contains(asset_path)
                        && !root.join(clean).exists()
                    {
                        findings.push(create_finding(
                            "broken_static_asset",
                            Severity::P1,
                            DetectionMethod::Deterministic,
                            &format!("{}::asset::{asset_path}", route.id),
                            format!("Missing static asset {asset_path} on {}", route.path),
                            format!(
                                "Local asset \"{asset_path}\" referenced on {} does not exist in the build output.",
                                route.path
                            ),
                            vec![Evidence {
                                route: Some(route.path.clone()),
                                selector: Some(format!("[src='{asset_path}'], [href='{asset_path}']")),
                                excerpt: None,
                                observed_value: Some(serde_json::json!(asset_path)),
                                source_type: Some(route.source_type),
                                source_location: route.source_location.clone(),
                                observation_id: None,
                            }],
                            vec![route.path.clone()],
                            vec![],
                            vec![route.template_id.clone()],
                            Some("Verify the asset file is emitted into the build directory or update the broken path.".to_string()),
                            "beetle:structural",
                        ));
                    }
                }
            }
        }

        // 3c. Broken #fragment anchor check (same-page and cross-page)
        for (target_path, frag) in &route.outgoing_anchors {
            if let Some(target_ids) = anchors_by_path.get(target_path) {
                if !target_ids.contains(frag) {
                    findings.push(create_finding(
                        "broken_fragment_anchor",
                        Severity::P1,
                        DetectionMethod::Deterministic,
                        &format!("{}::anchor::{target_path}#{frag}", route.id),
                        format!("Broken anchor link {target_path}#{frag} on {}", route.path),
                        format!(
                            "Anchor link pointing to \"#{frag}\" on {target_path} does not match any element id on the target page."
                        ),
                        vec![Evidence {
                            route: Some(route.path.clone()),
                            selector: Some(format!("a[href*='#{frag}']")),
                            excerpt: None,
                            observed_value: Some(serde_json::json!(format!("{target_path}#{frag}"))),
                            source_type: Some(route.source_type),
                            source_location: route.source_location.clone(),
                            observation_id: None,
                        }],
                        vec![route.path.clone()],
                        vec![],
                        vec![route.template_id.clone()],
                        Some(format!(
                            "Add id=\"{frag}\" to the target section on {target_path} or fix the anchor href."
                        )),
                        "beetle:structural",
                    ));
                }
            }
        }

        // 4. Native HTML duplicate ID check (replaces html-validate no-dup-id!)
        if !route.text_flags.duplicate_html_ids.is_empty() {
            findings.push(create_finding(
                "html_duplicate_id",
                Severity::P1,
                DetectionMethod::Deterministic,
                &format!("{}::dup-id", route.id),
                format!(
                    "Duplicate HTML id attribute(s) ({}) on {}",
                    route.text_flags.duplicate_html_ids.join(", "),
                    route.path
                ),
                format!(
                    "Multiple DOM elements share the same id on {}: {}.",
                    route.path,
                    route.text_flags.duplicate_html_ids.join(", ")
                ),
                vec![Evidence {
                    route: Some(route.path.clone()),
                    selector: Some("[id]".to_string()),
                    excerpt: None,
                    observed_value: Some(serde_json::json!(route.text_flags.duplicate_html_ids)),
                    source_type: Some(route.source_type),
                    source_location: route.source_location.clone(),
                    observation_id: None,
                }],
                vec![route.path.clone()],
                vec![],
                vec![route.template_id.clone()],
                Some("Ensure every HTML id attribute is unique within the document.".to_string()),
                "beetle:structural",
            ));
        }

        // 5. Missing <title> / <h1>
        if !noindex && route.title.is_none() {
            findings.push(create_finding(
                "missing_title",
                Severity::P1,
                DetectionMethod::Deterministic,
                &route.id,
                format!("Missing <title> on {}", route.path),
                format!("Indexable route {} has no <title> element.", route.path),
                vec![Evidence {
                    route: Some(route.path.clone()),
                    selector: Some("title".to_string()),
                    excerpt: None,
                    observed_value: None,
                    source_type: Some(route.source_type),
                    source_location: route.source_location.clone(),
                    observation_id: None,
                }],
                vec![route.path.clone()],
                vec![],
                vec![route.template_id.clone()],
                Some("Add a unique, descriptive <title> tag.".to_string()),
                "beetle:structural",
            ));
        }

        if !noindex && route.h1s.is_empty() {
            findings.push(create_finding(
                "missing_h1",
                Severity::P2,
                DetectionMethod::Deterministic,
                &route.id,
                format!("Missing <h1> on {}", route.path),
                format!("Indexable route {} has no <h1> heading.", route.path),
                vec![Evidence {
                    route: Some(route.path.clone()),
                    selector: Some("h1".to_string()),
                    excerpt: None,
                    observed_value: None,
                    source_type: Some(route.source_type),
                    source_location: route.source_location.clone(),
                    observation_id: None,
                }],
                vec![route.path.clone()],
                vec![],
                vec![route.template_id.clone()],
                Some("Add one clear, unique <h1> heading per indexable page.".to_string()),
                "beetle:structural",
            ));
        }

        if !noindex {
            if let Some(h1) = route.h1s.first() {
                h1_index.entry(h1.clone()).or_default().push(route.path.clone());
            }
            if let Some(t) = &route.title {
                title_index.entry(t.clone()).or_default().push(route.path.clone());
            }
        }
    }

    // 6. Global duplicate <h1> & <title> collisions
    for (h1, paths) in h1_index {
        if paths.len() > 1 {
            findings.push(create_finding(
                "duplicate_h1",
                Severity::P2,
                DetectionMethod::Deterministic,
                &format!("h1:{}", h1.to_lowercase()),
                format!(
                    "Duplicate <h1> across {} routes: \"{}\"",
                    paths.len(),
                    &h1[..h1.len().min(60)]
                ),
                format!("{} indexable routes share the exact same <h1> heading.", paths.len()),
                paths
                    .iter()
                    .take(5)
                    .map(|p| Evidence {
                        route: Some(p.clone()),
                        selector: Some("h1".to_string()),
                        excerpt: None,
                        observed_value: Some(serde_json::json!(h1)),
                        source_type: None,
                        source_location: None,
                        observation_id: None,
                    })
                    .collect(),
                paths,
                vec![],
                vec![],
                Some("Make each indexable route's <h1> specific to its entity or topic.".to_string()),
                "beetle:structural",
            ));
        }
    }

    for (title, paths) in title_index {
        if paths.len() > 1 {
            findings.push(create_finding(
                "duplicate_title",
                Severity::P2,
                DetectionMethod::Deterministic,
                &format!("title:{}", title.to_lowercase()),
                format!(
                    "Duplicate <title> across {} routes: \"{}\"",
                    paths.len(),
                    &title[..title.len().min(60)]
                ),
                format!("{} indexable routes share the exact same <title>.", paths.len()),
                paths
                    .iter()
                    .take(5)
                    .map(|p| Evidence {
                        route: Some(p.clone()),
                        selector: Some("title".to_string()),
                        excerpt: None,
                        observed_value: Some(serde_json::json!(title)),
                        source_type: None,
                        source_location: None,
                        observation_id: None,
                    })
                    .collect(),
                paths,
                vec![],
                vec![],
                Some("Give each indexable route a distinct <title>.".to_string()),
                "beetle:structural",
            ));
        }
    }

    // 7. Noindex route listed in sitemap XML
    if !sitemap_urls.is_empty() {
        let sitemap_paths: BTreeSet<String> = sitemap_urls
            .iter()
            .map(|u| normalize_route_path(u, &graph.base_url))
            .collect();
        for route in graph.routes.values() {
            if is_noindex(route.robots.as_deref()) && sitemap_paths.contains(&route.path) {
                findings.push(create_finding(
                    "noindex_in_sitemap",
                    Severity::P1,
                    DetectionMethod::Deterministic,
                    &route.id,
                    format!("Noindex route listed in sitemap: {}", route.path),
                    format!(
                        "Route {} emits robots=\"{}\" but is included in sitemap XML.",
                        route.path,
                        route.robots.as_deref().unwrap_or("")
                    ),
                    vec![Evidence {
                        route: Some(route.path.clone()),
                        selector: Some("meta[name='robots']".to_string()),
                        excerpt: None,
                        observed_value: Some(serde_json::json!(route.robots)),
                        source_type: Some(route.source_type),
                        source_location: route.source_location.clone(),
                        observation_id: None,
                    }],
                    vec![route.path.clone()],
                    vec![],
                    vec![route.template_id.clone()],
                    Some("Remove noindex pages from sitemap XML so crawlers do not waste crawl budget.".to_string()),
                    "beetle:structural",
                ));
            }
        }
    }

    findings
}
