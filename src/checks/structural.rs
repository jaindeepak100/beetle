use crate::config::BeetleConfig;
use crate::ingest::{LlmsTxtDoc, RobotsRules};
use crate::ir::{
    create_finding, normalize_route_path, DetectionMethod, Evidence, Finding, Severity, SiteGraph,
    SourceType,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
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
    robots_rules: Option<&RobotsRules>,
    llms_txt: Option<&LlmsTxtDoc>,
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

    let route_by_path_fast: BTreeMap<&str, &crate::ir::RouteNode> = graph
        .routes
        .values()
        .map(|r| (r.path.as_str(), r))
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

        // 3d. Link-promise vs destination reconciliation (editorial genre & currency metric drift)
        for (target_path, anchor_text) in &route.outgoing_link_texts {
            let Some(&target) = route_by_path_fast.get(target_path.as_str()) else {
                continue;
            };
            let lower_txt = anchor_text.to_lowercase();
            let target_heading = format!(
                "{} {}",
                target.title.as_deref().unwrap_or(""),
                target.h1s.join(" ")
            )
            .to_lowercase();

            // Check A: Editorial genre promise pointing to a generic entity profile route
            let is_entity_profile = [
                "/users/",
                "/products/",
                "/profiles/",
                "/items/",
                "/orgs/",
            ]
            .iter()
            .any(|prefix| {
                target_path.starts_with(prefix)
                    && !target_path[prefix.len()..].trim_matches('/').is_empty()
                    && !target_path[prefix.len()..].trim_matches('/').contains('/')
            });
            if is_entity_profile {
                let genre_hit = [
                    "case study",
                    "deep dive",
                    "explainer",
                    "tutorial",
                    "methodology",
                ]
                .iter()
                .find(|kw| lower_txt.contains(*kw));
                if let Some(kw) = genre_hit {
                    if !target_heading.contains(kw) {
                        findings.push(create_finding(
                            "link_promise_mismatch",
                            Severity::P1,
                            DetectionMethod::Deterministic,
                            &format!("{}::promise-genre::{target_path}::{kw}", route.id),
                            format!(
                                "Link promise mismatch on {} -> {target_path} (promises \"{kw}\")",
                                route.path
                            ),
                            format!(
                                "Anchor text \"{anchor_text}\" on {} promises a \"{kw}\", but links to generic entity profile {target_path} (H1: \"{}\").",
                                route.path,
                                target.h1s.first().map(|s| s.as_str()).unwrap_or("")
                            ),
                            vec![Evidence {
                                route: Some(route.path.clone()),
                                selector: Some(format!("a[href='{target_path}']")),
                                excerpt: Some(anchor_text.clone()),
                                observed_value: Some(serde_json::json!({
                                    "target": target_path,
                                    "promised_genre": kw,
                                    "target_h1": target.h1s.first(),
                                })),
                                source_type: Some(route.source_type),
                                source_location: route.source_location.clone(),
                                observation_id: None,
                            }],
                            vec![route.path.clone(), target_path.clone()],
                            vec![],
                            vec![route.template_id.clone()],
                            Some(format!(
                                "Link to a dedicated {kw} page/section, or rewrite the anchor text to accurately describe {target_path}."
                            )),
                            "beetle:structural",
                        ));
                    }
                }
            }

            // Check B: Promised currency figure in anchor text missing from destination page
            if !target.currency_numbers.is_empty() || !target.numeric_tokens.is_empty() {
                static CURRENCY_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
                let re = CURRENCY_RE.get_or_init(|| {
                    regex::Regex::new(r"(?:₹|\$|€|£|A\$)\s*(\d{1,3}(?:,\d{3})*(?:\.\d+)?|\d+(?:\.\d+)?)").expect("valid currency regex")
                });
                for cap in re.captures_iter(anchor_text) {
                    if let Ok(val) = cap[1].replace(',', "").parse::<f64>() {
                        let in_target = target.currency_numbers.iter().any(|n| (*n - val).abs() < 0.015)
                            || target.numeric_tokens.iter().any(|n| (*n - val).abs() < 0.015);
                        if val > 0.0 && !in_target {
                            let raw_tok = cap[0].trim();
                            findings.push(create_finding(
                                "link_promise_mismatch",
                                Severity::P1,
                                DetectionMethod::Deterministic,
                                &format!("{}::promise-metric::{target_path}::{raw_tok}", route.id),
                                format!(
                                    "Link metric drift on {} -> {target_path} (anchor cites {raw_tok})",
                                    route.path
                                ),
                                format!(
                                    "Anchor text \"{anchor_text}\" on {} cites {raw_tok}, but {target_path} does not display {val} anywhere on the page.",
                                    route.path
                                ),
                                vec![Evidence {
                                    route: Some(route.path.clone()),
                                    selector: Some(format!("a[href='{target_path}']")),
                                    excerpt: Some(anchor_text.clone()),
                                    observed_value: Some(serde_json::json!({
                                        "target": target_path,
                                        "promised_metric": raw_tok,
                                    })),
                                    source_type: Some(route.source_type),
                                    source_location: route.source_location.clone(),
                                    observation_id: None,
                                }],
                                vec![route.path.clone(), target_path.clone()],
                                vec![],
                                vec![route.template_id.clone()],
                                Some(format!(
                                    "Reconcile the cited figure ({raw_tok}) with the live value on {target_path} or regenerate stale cards."
                                )),
                                "beetle:structural",
                            ));
                        }
                    }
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
                if t.chars().count() > 65 {
                    findings.push(create_finding(
                        "title_too_long",
                        Severity::P3,
                        DetectionMethod::Deterministic,
                        &format!("{}::title-len", route.id),
                        format!("Long <title> ({} chars) on {}", t.chars().count(), route.path),
                        format!("Title on {} exceeds 65 characters and may truncate in search results.", route.path),
                        vec![Evidence {
                            route: Some(route.path.clone()),
                            selector: Some("title".to_string()),
                            excerpt: Some(t.clone()),
                            observed_value: Some(serde_json::json!(t.chars().count())),
                            source_type: Some(route.source_type),
                            source_location: route.source_location.clone(),
                            observation_id: None,
                        }],
                        vec![route.path.clone()],
                        vec![],
                        vec![route.template_id.clone()],
                        Some("Keep <title> tags concise (<= 65 characters) so they do not truncate in SERPs.".to_string()),
                        "beetle:structural",
                    ));
                }
            }

            if route.description.is_none() {
                findings.push(create_finding(
                    "missing_meta_description",
                    Severity::P2,
                    DetectionMethod::Deterministic,
                    &format!("{}::meta-desc", route.id),
                    format!("Missing meta description on {}", route.path),
                    format!("Indexable route {} has no <meta name=\"description\"> tag.", route.path),
                    vec![Evidence {
                        route: Some(route.path.clone()),
                        selector: Some("meta[name='description']".to_string()),
                        excerpt: None,
                        observed_value: None,
                        source_type: Some(route.source_type),
                        source_location: route.source_location.clone(),
                        observation_id: None,
                    }],
                    vec![route.path.clone()],
                    vec![],
                    vec![route.template_id.clone()],
                    Some("Add a concise 120–160 character <meta name=\"description\"> summarizing the page.".to_string()),
                    "beetle:structural",
                ));
            } else if let Some(desc) = &route.description {
                if desc.chars().count() > 165 {
                    findings.push(create_finding(
                        "description_too_long",
                        Severity::P3,
                        DetectionMethod::Deterministic,
                        &format!("{}::desc-len", route.id),
                        format!("Long meta description ({} chars) on {}", desc.chars().count(), route.path),
                        format!("Meta description on {} exceeds 165 characters.", route.path),
                        vec![Evidence {
                            route: Some(route.path.clone()),
                            selector: Some("meta[name='description']".to_string()),
                            excerpt: Some(desc.chars().take(180).collect()),
                            observed_value: Some(serde_json::json!(desc.chars().count())),
                            source_type: Some(route.source_type),
                            source_location: route.source_location.clone(),
                            observation_id: None,
                        }],
                        vec![route.path.clone()],
                        vec![],
                        vec![route.template_id.clone()],
                        Some("Trim <meta name=\"description\"> to <= 160 characters for clean search snippets.".to_string()),
                        "beetle:structural",
                    ));
                }
            }

            if route.og_title.is_none() || route.og_image.is_none() {
                let mut missing = Vec::new();
                if route.og_title.is_none() {
                    missing.push("og:title");
                }
                if route.og_image.is_none() {
                    missing.push("og:image");
                }
                findings.push(create_finding(
                    "missing_open_graph",
                    Severity::P3,
                    DetectionMethod::Deterministic,
                    &format!("{}::og", route.id),
                    format!("Missing OpenGraph tags ({}) on {}", missing.join(", "), route.path),
                    format!("Indexable route {} is missing social-share OpenGraph metadata: {}.", route.path, missing.join(", ")),
                    vec![Evidence {
                        route: Some(route.path.clone()),
                        selector: Some("meta[property^='og:']".to_string()),
                        excerpt: None,
                        observed_value: Some(serde_json::json!(missing)),
                        source_type: Some(route.source_type),
                        source_location: route.source_location.clone(),
                        observation_id: None,
                    }],
                    vec![route.path.clone()],
                    vec![],
                    vec![route.template_id.clone()],
                    Some("Add og:title and og:image meta tags so shared links render rich preview cards.".to_string()),
                    "beetle:structural",
                ));
            }
        }

        // 5b. Live HTTP security headers check
        if route.source_type == SourceType::Live
            && route.status_code == Some(200)
            && !route.response_headers.is_empty()
        {
            let mut missing_hdrs = Vec::new();
            if !route.response_headers.contains_key("x-content-type-options") {
                missing_hdrs.push("X-Content-Type-Options");
            }
            let has_frame_guard = route.response_headers.contains_key("x-frame-options")
                || route
                    .response_headers
                    .get("content-security-policy")
                    .map(|v| v.to_ascii_lowercase().contains("frame-ancestors"))
                    .unwrap_or(false);
            if !has_frame_guard {
                missing_hdrs.push("X-Frame-Options / CSP frame-ancestors");
            }
            if route.url.starts_with("https://")
                && !route.response_headers.contains_key("strict-transport-security")
            {
                missing_hdrs.push("Strict-Transport-Security");
            }
            if !missing_hdrs.is_empty() {
                findings.push(create_finding(
                    "missing_security_headers",
                    Severity::P2,
                    DetectionMethod::Deterministic,
                    &format!("{}::sec-hdrs", route.id),
                    format!("Missing HTTP security header(s) ({}) on {}", missing_hdrs.join(", "), route.path),
                    format!("Live response for {} omitted standard security headers: {}.", route.url, missing_hdrs.join(", ")),
                    vec![Evidence {
                        route: Some(route.path.clone()),
                        selector: None,
                        excerpt: None,
                        observed_value: Some(serde_json::json!(missing_hdrs)),
                        source_type: Some(route.source_type),
                        source_location: route.source_location.clone(),
                        observation_id: None,
                    }],
                    vec![route.path.clone()],
                    vec![],
                    vec![route.template_id.clone()],
                    Some("Configure X-Content-Type-Options: nosniff, X-Frame-Options (or CSP frame-ancestors), and HSTS on your edge/CDN.".to_string()),
                    "beetle:structural",
                ));
            }
        }
    }

    // 6. Global duplicate <h1> & <title> collisions
    for (h1, paths) in h1_index {
        if paths.len() > 1 {
            let preview_h1: String = h1.chars().take(60).collect();
            findings.push(create_finding(
                "duplicate_h1",
                Severity::P2,
                DetectionMethod::Deterministic,
                &format!("h1:{}", h1.to_lowercase()),
                format!(
                    "Duplicate <h1> across {} routes: \"{preview_h1}\"",
                    paths.len(),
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
            let preview_title: String = title.chars().take(60).collect();
            findings.push(create_finding(
                "duplicate_title",
                Severity::P2,
                DetectionMethod::Deterministic,
                &format!("title:{}", title.to_lowercase()),
                format!(
                    "Duplicate <title> across {} routes: \"{preview_title}\"",
                    paths.len(),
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

        // 7-pre-a. Sitemap URL with no page behind it (static mode). These redirect or 404 once
        // deployed, which Search Console reports as "Page with redirect" / "Not found (404)".
        if let Some(root) = static_root {
            for sm_path in &sitemap_paths {
                let dynamic = config
                    .dynamic_route_prefixes
                    .iter()
                    .any(|pfx| !pfx.is_empty() && sm_path.starts_with(pfx.as_str()));
                if dynamic || known_paths.contains(sm_path) || static_target_exists(root, sm_path) {
                    continue;
                }
                findings.push(create_finding(
                    "sitemap_url_missing_page",
                    Severity::P1,
                    DetectionMethod::Deterministic,
                    &format!("sitemap-missing::{sm_path}"),
                    format!("Sitemap lists {sm_path} but no page exists for it"),
                    format!(
                        "{sm_path} is submitted in sitemap XML but there is no built page or static file for it, so it will redirect or 404 when Google crawls it."
                    ),
                    vec![Evidence {
                        route: Some(sm_path.clone()),
                        selector: Some("sitemap.xml <loc>".to_string()),
                        excerpt: None,
                        observed_value: Some(serde_json::json!(sm_path)),
                        source_type: None,
                        source_location: None,
                        observation_id: None,
                    }],
                    vec![sm_path.clone()],
                    vec![],
                    vec![],
                    Some("Build the page, remove the URL from the sitemap, or (if it is served by server code) add its prefix to dynamic_route_prefixes and verify with --crawl.".to_string()),
                    "beetle:structural",
                ));
            }
        }

        // 7-pre-b. Sitemap URL whose own canonical points elsewhere ("Alternate page with proper canonical tag").
        for route in graph.routes.values() {
            if !sitemap_paths.contains(&route.path) || is_noindex(route.robots.as_deref()) {
                continue;
            }
            if let Some(canon) = &route.canonical_url {
                let canon_path = normalize_route_path(canon, &graph.base_url);
                if canon_path != route.path {
                    findings.push(create_finding(
                        "sitemap_url_not_canonical",
                        Severity::P1,
                        DetectionMethod::Deterministic,
                        &format!("sitemap-noncanon::{}", route.id),
                        format!("Sitemap lists {} but its canonical is {canon_path}", route.path),
                        format!(
                            "{} is in sitemap XML but declares <link rel=\"canonical\" href=\"{canon}\">, so Google will treat it as a duplicate and skip it.",
                            route.path
                        ),
                        vec![Evidence {
                            route: Some(route.path.clone()),
                            selector: Some("link[rel='canonical']".to_string()),
                            excerpt: None,
                            observed_value: Some(serde_json::json!(canon)),
                            source_type: Some(route.source_type),
                            source_location: route.source_location.clone(),
                            observation_id: None,
                        }],
                        vec![route.path.clone()],
                        vec![],
                        vec![route.template_id.clone()],
                        Some(format!("List the canonical URL {canon_path} in the sitemap instead of {}.", route.path)),
                        "beetle:structural",
                    ));
                }
            }
        }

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

        // 7b. robots.txt RFC 9309 (Allow/Disallow + wildcards) blocking sitemap URLs (both static & live!)
        if let Some(rules) = robots_rules {
            if !rules.is_empty() {
                let src_type = if static_root.is_some() {
                    SourceType::Build
                } else {
                    SourceType::Live
                };
                for sm_path in &sitemap_paths {
                    if let Some(disallow_pat) = rules.blocked_by(sm_path) {
                        findings.push(create_finding(
                            "robots_blocks_sitemap_url",
                            Severity::P1,
                            DetectionMethod::Deterministic,
                            &format!("robots::{sm_path}"),
                            format!("robots.txt blocks sitemap URL {sm_path} (Disallow: {disallow_pat})"),
                            format!("Route {sm_path} is submitted in sitemap XML but blocked by robots.txt rule \"Disallow: {disallow_pat}\"."),
                            vec![Evidence {
                                route: Some(sm_path.clone()),
                                selector: Some("robots.txt".to_string()),
                                excerpt: Some(format!("Disallow: {disallow_pat}")),
                                observed_value: Some(serde_json::json!(disallow_pat)),
                                source_type: Some(src_type),
                                source_location: None,
                                observation_id: None,
                            }],
                            vec![sm_path.clone()],
                            vec![],
                            vec![],
                            Some("Remove the blocked URL from sitemap XML or add a more specific Allow rule in robots.txt.".to_string()),
                            "beetle:structural",
                        ));
                    }
                }
            }
        }
    }

        // 7c. /llms.txt conformance & cross-artifact link/noindex parity
        if let Some(llms) = llms_txt {
            if !llms.has_h1_title {
                findings.push(create_finding(
                    "llms_txt_malformed",
                    Severity::P2,
                    DetectionMethod::Deterministic,
                    "llms.txt::missing-h1",
                    "/llms.txt is missing a top-level `# Title` heading".to_string(),
                    "Per the llms.txt specification, /llms.txt must begin with a Markdown H1 (`# Site Name`) heading.".to_string(),
                    vec![Evidence {
                        route: Some("/llms.txt".to_string()),
                        selector: Some("llms.txt".to_string()),
                        excerpt: None,
                        observed_value: Some(serde_json::json!(false)),
                        source_type: Some(llms.source_type),
                        source_location: None,
                        observation_id: None,
                    }],
                    vec!["/llms.txt".to_string()],
                    vec![],
                    vec![],
                    Some("Add a top-level `# <Project Name>` heading at the start of /llms.txt.".to_string()),
                    "beetle:structural",
                ));
            }
            let route_by_path: BTreeMap<&str, &crate::ir::RouteNode> = graph
                .routes
                .values()
                .map(|r| (r.path.as_str(), r))
                .collect();
            for lp in &llms.linked_paths {
                if let Some(route) = route_by_path.get(lp.as_str()) {
                    if let Some(code) = route.status_code {
                        if code >= 400 {
                            findings.push(create_finding(
                                "llms_txt_broken_link",
                                Severity::P1,
                                DetectionMethod::Deterministic,
                                &format!("llms.txt::broken::{lp}"),
                                format!("/llms.txt links to broken route {lp} (HTTP {code})"),
                                format!("AI-discovery manifest /llms.txt links to {lp}, which returned HTTP {code}."),
                                vec![Evidence {
                                    route: Some("/llms.txt".to_string()),
                                    selector: Some("llms.txt".to_string()),
                                    excerpt: Some(lp.clone()),
                                    observed_value: Some(serde_json::json!(code)),
                                    source_type: Some(llms.source_type),
                                    source_location: None,
                                    observation_id: None,
                                }],
                                vec!["/llms.txt".to_string(), lp.clone()],
                                vec![],
                                vec![],
                                Some("Fix the target route or remove the broken URL from /llms.txt.".to_string()),
                                "beetle:structural",
                            ));
                        }
                    }
                    if is_noindex(route.robots.as_deref()) {
                        findings.push(create_finding(
                            "llms_txt_noindex_link",
                            Severity::P1,
                            DetectionMethod::Deterministic,
                            &format!("llms.txt::noindex::{lp}"),
                            format!("/llms.txt links to noindex route {lp}"),
                            format!("AI-discovery manifest /llms.txt advertises {lp}, which emits robots=\"{}\".", route.robots.as_deref().unwrap_or("")),
                            vec![Evidence {
                                route: Some("/llms.txt".to_string()),
                                selector: Some("llms.txt".to_string()),
                                excerpt: Some(lp.clone()),
                                observed_value: Some(serde_json::json!(route.robots)),
                                source_type: Some(llms.source_type),
                                source_location: None,
                                observation_id: None,
                            }],
                            vec!["/llms.txt".to_string(), lp.clone()],
                            vec![],
                            vec![],
                            Some("Remove noindex routes from /llms.txt or allow indexing on the target page.".to_string()),
                            "beetle:structural",
                        ));
                    }
                } else if let Some(root) = static_root {
                    if !static_target_exists(root, lp) {
                        findings.push(create_finding(
                            "llms_txt_broken_link",
                            Severity::P1,
                            DetectionMethod::Deterministic,
                            &format!("llms.txt::broken::{lp}"),
                            format!("/llms.txt links to missing route/file {lp}"),
                            format!("AI-discovery manifest /llms.txt links to {lp}, which does not exist in the build directory."),
                            vec![Evidence {
                                route: Some("/llms.txt".to_string()),
                                selector: Some("llms.txt".to_string()),
                                excerpt: Some(lp.clone()),
                                observed_value: Some(serde_json::json!(lp)),
                                source_type: Some(llms.source_type),
                                source_location: None,
                                observation_id: None,
                            }],
                            vec!["/llms.txt".to_string()],
                            vec![],
                            vec![],
                            Some("Restore the missing route/file or remove the dead link from /llms.txt.".to_string()),
                            "beetle:structural",
                        ));
                    }
                }
            }
        }

    // 8. Orphan routes & click-depth (>3 clicks from "/")
    if graph.routes.len() >= 3 && graph.routes.values().any(|r| r.path == "/") {
        let mut adj: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for r in graph.routes.values() {
            let targets: Vec<String> = r
                .outgoing_links
                .iter()
                .map(|href| normalize_route_path(href, &graph.base_url))
                .collect();
            adj.insert(r.path.clone(), targets);
        }
        let mut depths: BTreeMap<String, usize> = BTreeMap::new();
        let mut q = VecDeque::new();
        depths.insert("/".to_string(), 0);
        q.push_back("/".to_string());
        while let Some(cur) = q.pop_front() {
            let d = depths[&cur];
            if let Some(neighbors) = adj.get(&cur) {
                for nxt in neighbors {
                    if known_paths.contains(nxt) && !depths.contains_key(nxt) {
                        depths.insert(nxt.clone(), d + 1);
                        q.push_back(nxt.clone());
                    }
                }
            }
        }

        for route in graph.routes.values() {
            if route.path == "/" || is_noindex(route.robots.as_deref()) {
                continue;
            }
            match depths.get(&route.path) {
                None if route.incoming_links.is_empty() => {
                    findings.push(create_finding(
                        "orphan_route",
                        Severity::P2,
                        DetectionMethod::Deterministic,
                        &format!("{}::orphan", route.id),
                        format!("Orphan route with zero incoming internal links: {}", route.path),
                        format!("Indexable route {} is unreachable from / and has no incoming internal links.", route.path),
                        vec![Evidence {
                            route: Some(route.path.clone()),
                            selector: None,
                            excerpt: None,
                            observed_value: Some(serde_json::json!(0)),
                            source_type: Some(route.source_type),
                            source_location: route.source_location.clone(),
                            observation_id: None,
                        }],
                        vec![route.path.clone()],
                        vec![],
                        vec![route.template_id.clone()],
                        Some("Link to this route from a relevant hub, nav menu, or related-pages section so crawlers and users can discover it.".to_string()),
                        "beetle:structural",
                    ));
                }
                Some(&d) if d > 3 => {
                    findings.push(create_finding(
                        "excessive_click_depth",
                        Severity::P3,
                        DetectionMethod::Deterministic,
                        &format!("{}::depth", route.id),
                        format!("Deep click depth ({d} clicks from /) on {}", route.path),
                        format!("Route {} requires {d} internal link hops from the homepage (recommended <= 3).", route.path),
                        vec![Evidence {
                            route: Some(route.path.clone()),
                            selector: None,
                            excerpt: None,
                            observed_value: Some(serde_json::json!(d)),
                            source_type: Some(route.source_type),
                            source_location: route.source_location.clone(),
                            observation_id: None,
                        }],
                        vec![route.path.clone()],
                        vec![],
                        vec![route.template_id.clone()],
                        Some("Add hub links or breadcrumbs to bring key pages within 3 clicks of the homepage.".to_string()),
                        "beetle:structural",
                    ));
                }
                _ => {}
            }
        }
    }

    // 9. GSC Indexing Guards:
    //    a) internal_link_points_to_non_canonical (prevents "Alternate page with proper canonical tag" crawl waste)
    //    b) internal_link_points_to_noindex (prevents "Excluded by 'noindex' tag" crawl waste)
    //    c) duplicate_content_competing_canonical (prevents "Duplicate, Google chose different canonical than user")
    let resolve_canon = |route_url: &str, canon: &str| -> Option<url::Url> {
        url::Url::parse(canon)
            .ok()
            .or_else(|| url::Url::parse(route_url).ok().and_then(|u| u.join(canon).ok()))
    };
    let mut hash_groups: BTreeMap<String, Vec<&crate::ir::RouteNode>> = BTreeMap::new();
    for route in graph.routes.values() {
        let noindex = is_noindex(route.robots.as_deref());

        // 9a. Internal links pointing to a route whose <link rel="canonical"> points elsewhere
        if !noindex && !route.incoming_links.is_empty() {
            if let Some(canon) = &route.canonical_url {
                if let Some(parsed) = resolve_canon(&route.url, canon) {
                    let canon_path = parsed.path().to_string();
                    let canon_norm = if canon_path.len() > 1 {
                        canon_path.trim_end_matches('/').to_string()
                    } else {
                        canon_path.clone()
                    };
                    let route_norm = if route.path.len() > 1 {
                        route.path.trim_end_matches('/').to_string()
                    } else {
                        route.path.clone()
                    };
                    if canon_norm != route_norm {
                        findings.push(create_finding(
                            "internal_link_points_to_non_canonical",
                            Severity::P2,
                            DetectionMethod::Deterministic,
                            &format!("{}::non_canon_inlink", route.id),
                            format!("Internal links point to non-canonical route {}", route.path),
                            format!(
                                "{} internal page(s) link to {}, whose canonical URL is \"{}\". Update internal links to point directly to the canonical URL.",
                                route.incoming_links.len(),
                                route.path,
                                canon
                            ),
                            vec![Evidence {
                                route: Some(route.path.clone()),
                                selector: Some("link[rel='canonical']".to_string()),
                                excerpt: Some(canon.clone()),
                                observed_value: Some(serde_json::json!({
                                    "incoming_from": route.incoming_links.iter().take(5).collect::<Vec<_>>(),
                                    "canonical_url": canon
                                })),
                                source_type: Some(route.source_type),
                                source_location: route.source_location.clone(),
                                observation_id: None,
                            }],
                            vec![route.path.clone()],
                            vec![],
                            vec![route.template_id.clone()],
                            Some(format!("Update internal <a href> links from {} to canonical path {}.", route.path, canon_path)),
                            "beetle:structural",
                        ));
                    }
                }
            }
        }

        // 9b. Internal links pointing to a noindex page (excluding auth/admin paths)
        let is_auth_admin = route.path.starts_with("/admin")
            || route.path.starts_with("/login")
            || route.path.starts_with("/auth");
        if noindex && !is_auth_admin && !route.incoming_links.is_empty() {
            findings.push(create_finding(
                "internal_link_points_to_noindex",
                Severity::P2,
                DetectionMethod::Deterministic,
                &format!("{}::noindex_inlink", route.id),
                format!("Internal links point to noindex route {}", route.path),
                format!(
                    "{} internal page(s) link to noindex route {} — wastes crawl budget and triggers GSC 'Excluded by noindex' alerts.",
                    route.incoming_links.len(),
                    route.path
                ),
                vec![Evidence {
                    route: Some(route.path.clone()),
                    selector: Some("meta[name='robots']".to_string()),
                    excerpt: route.robots.clone(),
                    observed_value: Some(serde_json::json!(route.incoming_links.iter().take(5).collect::<Vec<_>>())),
                    source_type: Some(route.source_type),
                    source_location: route.source_location.clone(),
                    observation_id: None,
                }],
                vec![route.path.clone()],
                vec![],
                vec![route.template_id.clone()],
                Some("Remove internal links to empty/noindex routes, or make the destination indexable with real content.".to_string()),
                "beetle:structural",
            ));
        }

        // 9c. Collect indexable self-canonical routes by body_hash (excludes <head>/<link rel="canonical">)
        let dup_hash = if !route.body_hash.is_empty() {
            &route.body_hash
        } else {
            &route.content_hash
        };
        if !noindex && route.word_count >= 40 && !dup_hash.is_empty() {
            let is_self_or_missing_canon = match &route.canonical_url {
                None => true,
                Some(c) => resolve_canon(&route.url, c)
                    .map(|u| u.path().trim_end_matches('/') == route.path.trim_end_matches('/'))
                    .unwrap_or(true),
            };
            if is_self_or_missing_canon {
                hash_groups.entry(dup_hash.clone()).or_default().push(route);
            }
        }
    }

    for (chash, group) in hash_groups {
        if group.len() > 1 {
            let paths: Vec<String> = group.iter().map(|r| r.path.clone()).collect();
            let first = group[0];
            findings.push(create_finding(
                "duplicate_content_competing_canonical",
                Severity::P1,
                DetectionMethod::Deterministic,
                &format!("dup_content::{chash}"),
                format!("{} indexable routes have identical content with competing canonicals", group.len()),
                format!(
                    "Routes {} share identical content hash ({}) while each claiming self-canonical — triggers GSC 'Duplicate, Google chose different canonical than user'.",
                    paths.join(", "),
                    &chash[..chash.len().min(12)]
                ),
                vec![Evidence {
                    route: Some(first.path.clone()),
                    selector: Some("link[rel='canonical']".to_string()),
                    excerpt: first.title.clone(),
                    observed_value: Some(serde_json::json!(paths)),
                    source_type: Some(first.source_type),
                    source_location: first.source_location.clone(),
                    observation_id: None,
                }],
                paths,
                vec![],
                vec![first.template_id.clone()],
                Some("Consolidate duplicate slugs via 301 redirect or point alternates to one canonical URL.".to_string()),
                "beetle:structural",
            ));
        }
    }

    if let Some(root) = static_root {
        let mut oversized_svgs: Vec<(u64, String)> = Vec::new();
        let mut oversized_rasters: Vec<(u64, String)> = Vec::new();
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            if let Ok(entries) = std::fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                        if matches!(name, ".git" | "node_modules" | "target" | ".next" | ".nuxt") {
                            continue;
                        }
                        stack.push(path);
                    } else if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                        let ext_l = ext.to_ascii_lowercase();
                        if let Ok(meta) = entry.metadata() {
                            if ext_l == "svg" && meta.len() > 512 * 1024 {
                                if let Ok(rel) = path.strip_prefix(root) {
                                    oversized_svgs.push((
                                        meta.len(),
                                        format!("/{}", rel.to_string_lossy().replace('\\', "/")),
                                    ));
                                }
                            } else if matches!(ext_l.as_str(), "png" | "jpg" | "jpeg")
                                && meta.len() > 300 * 1024
                            {
                                if let Ok(rel) = path.strip_prefix(root) {
                                    oversized_rasters.push((
                                        meta.len(),
                                        format!("/{}", rel.to_string_lossy().replace('\\', "/")),
                                    ));
                                }
                            }
                        }
                    }
                }
            }
        }
        oversized_svgs.sort_by_key(|a| std::cmp::Reverse(a.0));
        for (size_bytes, rel_path) in oversized_svgs.into_iter().take(25) {
            let kb = size_bytes / 1024;
            findings.push(create_finding(
                "oversized_static_svg",
                Severity::P2,
                DetectionMethod::Deterministic,
                &format!("oversized_svg::{rel_path}"),
                format!("Oversized static SVG ({kb} KB): {rel_path}"),
                format!(
                    "Static SVG asset {rel_path} is {kb} KB (>512 KB threshold), likely containing embedded raster data or unoptimized paths."
                ),
                vec![Evidence {
                    route: Some(rel_path.clone()),
                    selector: None,
                    excerpt: Some(format!("{kb} KB")),
                    observed_value: Some(serde_json::json!(size_bytes)),
                    source_type: Some(SourceType::Build),
                    source_location: None,
                    observation_id: None,
                }],
                vec![rel_path],
                vec![],
                vec![],
                Some("Optimize with SVGO or convert embedded-raster SVGs to compressed WebP/PNG.".to_string()),
                "beetle:structural",
            ));
        }

        oversized_rasters.sort_by_key(|a| std::cmp::Reverse(a.0));
        for (size_bytes, rel_path) in oversized_rasters.into_iter().take(25) {
            let kb = size_bytes / 1024;
            findings.push(create_finding(
                "oversized_raster_image",
                Severity::P2,
                DetectionMethod::Deterministic,
                &format!("oversized_raster::{rel_path}"),
                format!("Oversized static image ({kb} KB): {rel_path}"),
                format!(
                    "Static raster image {rel_path} is {kb} KB (>300 KB threshold), inflating mobile 4G download time and LCP."
                ),
                vec![Evidence {
                    route: Some(rel_path.clone()),
                    selector: None,
                    excerpt: Some(format!("{kb} KB")),
                    observed_value: Some(serde_json::json!(size_bytes)),
                    source_type: Some(SourceType::Build),
                    source_location: None,
                    observation_id: None,
                }],
                vec![rel_path],
                vec![],
                vec![],
                Some("Resize to display dimensions and re-encode as WebP/AVIF or compressed JPEG (q=72-80).".to_string()),
                "beetle:structural",
            ));
        }

        // Detect tiny (<= 4 KB) local stylesheets loaded as render-blocking across >= 5 routes
        let mut css_routes: BTreeMap<&str, usize> = BTreeMap::new();
        for route in graph.routes.values() {
            for asset in &route.local_assets {
                if asset.ends_with(".css") {
                    *css_routes.entry(asset.as_str()).or_insert(0) += 1;
                }
            }
        }
        for (css_path, count) in css_routes {
            if count >= 5 {
                let fp = root.join(css_path.trim_start_matches('/'));
                if let Ok(meta) = std::fs::metadata(&fp) {
                    if meta.len() > 0 && meta.len() <= 4096 {
                        findings.push(create_finding(
                            "small_blocking_stylesheet",
                            Severity::P2,
                            DetectionMethod::Deterministic,
                            &format!("small_css::{css_path}"),
                            format!(
                                "Tiny stylesheet {css_path} ({} B) loaded externally on {count} routes",
                                meta.len()
                            ),
                            format!(
                                "Stylesheet {css_path} is only {} bytes yet incurs a full render-blocking 4G round-trip (~400-500ms) on {count} routes.",
                                meta.len()
                            ),
                            vec![Evidence {
                                route: Some(css_path.to_string()),
                                selector: Some("link[rel=\"stylesheet\"]".to_string()),
                                excerpt: Some(format!("{} bytes", meta.len())),
                                observed_value: Some(serde_json::json!({ "bytes": meta.len(), "routes": count })),
                                source_type: Some(SourceType::Build),
                                source_location: None,
                                observation_id: None,
                            }],
                            vec![css_path.to_string()],
                            vec![],
                            vec![],
                            Some("Inline tiny (<4 KB) critical CSS directly in <style> or defer it with media=\"print\" onload=\"this.media='all'\".".to_string()),
                            "beetle:structural",
                        ));
                    }
                }
            }
        }

        // Hosting trailing-slash redirect vs <link rel="canonical"> parity check (wrangler.jsonc / wrangler.json / vercel.json)
        if let Some(proj_dir) = root.parent() {
            let mut expect_trailing_slash: Option<(bool, String)> = None;
            for cfg_name in ["wrangler.jsonc", "wrangler.json"] {
                let p = proj_dir.join(cfg_name);
                if let Ok(raw) = std::fs::read_to_string(&p) {
                    if raw.contains("\"assets\"") {
                        if raw.contains("\"drop-trailing-slash\"") {
                            expect_trailing_slash = Some((false, format!("{cfg_name} (html_handling=drop-trailing-slash)")));
                        } else if !raw.contains("\"none\"") {
                            expect_trailing_slash = Some((true, format!("{cfg_name} (default auto-trailing-slash)")));
                        }
                    }
                    break;
                }
            }
            if expect_trailing_slash.is_none() {
                let vp = proj_dir.join("vercel.json");
                if let Ok(raw) = std::fs::read_to_string(&vp) {
                    if raw.contains("\"trailingSlash\": true") || raw.contains("\"trailingSlash\":true") {
                        expect_trailing_slash = Some((true, "vercel.json (trailingSlash=true)".to_string()));
                    } else if raw.contains("\"trailingSlash\": false") || raw.contains("\"trailingSlash\":false") {
                        expect_trailing_slash = Some((false, "vercel.json (trailingSlash=false)".to_string()));
                    }
                }
            }

            if let Some((want_slash, cfg_desc)) = expect_trailing_slash {
                let mut mismatched: Vec<String> = Vec::new();
                for r in graph.routes.values() {
                    if r.path == "/" || r.robots.as_deref().map(|s| s.to_lowercase().contains("noindex")).unwrap_or(false) {
                        continue;
                    }
                    if let Some(canon) = r.canonical_url.as_deref() {
                        let canon_path = canon.split("://").nth(1).and_then(|s| s.find('/').map(|i| &s[i..])).unwrap_or(canon);
                        let clean = canon_path.split('?').next().unwrap_or(canon_path);
                        if clean == "/" || clean.is_empty() {
                            continue;
                        }
                        let has_slash = clean.ends_with('/');
                        if has_slash != want_slash {
                            mismatched.push(r.path.clone());
                        }
                    }
                }
                if mismatched.len() >= 3 {
                    let sample = mismatched.iter().take(5).cloned().collect::<Vec<_>>();
                    let fix_hint = if want_slash {
                        "Set \"html_handling\": \"drop-trailing-slash\" in wrangler.jsonc (or add trailing slashes to all <link rel=\"canonical\"> tags and sitemaps) so served URLs match canonicals with 0 redirects."
                    } else {
                        "Remove trailing slashes from <link rel=\"canonical\"> tags so they match the drop-trailing-slash hosting configuration."
                    };
                    findings.push(create_finding(
                        "redirect_canonical_loop",
                        Severity::P0,
                        DetectionMethod::Deterministic,
                        "hosting_trailing_slash_canonical_loop",
                        format!(
                            "Trailing-slash redirect vs. canonical conflict on {} routes ({})",
                            mismatched.len(), cfg_desc
                        ),
                        format!(
                            "Hosting config {} serves URLs {} trailing slashes, while {} indexable routes declare <link rel=\"canonical\"> {} trailing slashes—creating a site-wide 301/canonical loop that causes Search Console exclusions.",
                            cfg_desc,
                            if want_slash { "WITH" } else { "WITHOUT" },
                            mismatched.len(),
                            if want_slash { "WITHOUT" } else { "WITH" }
                        ),
                        vec![Evidence {
                            route: sample.first().cloned(),
                            selector: Some("link[rel=\"canonical\"]".to_string()),
                            excerpt: Some(format!("{} mismatched routes, e.g. {}", mismatched.len(), sample.join(", "))),
                            observed_value: Some(serde_json::json!({ "hosting_config": cfg_desc, "mismatched_routes": mismatched.len() })),
                            source_type: Some(SourceType::Build),
                            source_location: None,
                            observation_id: None,
                        }],
                        sample,
                        vec![],
                        vec![],
                        Some(fix_hint.to_string()),
                        "beetle:structural",
                    ));
                }
            }
        }
    }

    findings
}
