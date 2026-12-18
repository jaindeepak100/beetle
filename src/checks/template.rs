use crate::ir::{create_finding, DetectionMethod, Evidence, Finding, Severity, SiteGraph};
use std::collections::{BTreeMap, BTreeSet};

fn is_noindex(robots: Option<&str>) -> bool {
    robots
        .map(|r| r.to_lowercase().contains("noindex"))
        .unwrap_or(false)
}

pub fn check(graph: &SiteGraph) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut nav_freq: BTreeMap<&str, usize> = BTreeMap::new();
    let mut css_freq: BTreeMap<&str, usize> = BTreeMap::new();
    let mut versioned_freq: BTreeMap<&str, BTreeMap<&str, usize>> = BTreeMap::new();
    let mut total_with_footer = 0usize;
    let mut total_with_theme = 0usize;
    let mut homepage_has_theme = false;
    let mut total_indexable = 0usize;
    let mut header_sig_freq: BTreeMap<&str, usize> = BTreeMap::new();
    let mut footer_sig_freq: BTreeMap<&str, usize> = BTreeMap::new();
    let mut homepage_header_sig: Option<&str> = None;
    let mut homepage_footer_sig: Option<&str> = None;

    for r in graph.routes.values() {
        if !r.nav_signature.is_empty() {
            *nav_freq.entry(r.nav_signature.as_str()).or_insert(0) += 1;
        }
        if !r.footer_signature.is_empty() {
            total_with_footer += 1;
        }
        if !is_noindex(r.robots.as_deref()) {
            total_indexable += 1;
            if let Some(hs) = r.text_flags.header_class_sig.as_deref() {
                *header_sig_freq.entry(hs).or_insert(0) += 1;
                if r.path == "/" {
                    homepage_header_sig = Some(hs);
                }
            }
            if let Some(fs) = r.text_flags.footer_class_sig.as_deref() {
                *footer_sig_freq.entry(fs).or_insert(0) += 1;
                if r.path == "/" {
                    homepage_footer_sig = Some(fs);
                }
            }
            if r.text_flags.has_theme_toggle {
                total_with_theme += 1;
                if r.path == "/" {
                    homepage_has_theme = true;
                }
            }
            for asset in &r.local_assets {
                if asset.ends_with(".css") {
                    *css_freq.entry(asset.as_str()).or_insert(0) += 1;
                }
            }
            for va in &r.versioned_assets {
                if let Some((base, q)) = va.split_once('?') {
                    *versioned_freq
                        .entry(base)
                        .or_default()
                        .entry(q)
                        .or_insert(0) += 1;
                }
            }
        }
    }

    let expect_theme_toggle = total_indexable >= 5
        && (homepage_has_theme || (total_with_theme as f64 / total_indexable as f64) >= 0.40);
    let canonical_header_sig = if total_indexable >= 5 && header_sig_freq.len() > 1 {
        homepage_header_sig.or_else(|| {
            header_sig_freq
                .iter()
                .max_by_key(|(_, c)| *c)
                .map(|(k, _)| *k)
        })
    } else {
        None
    };
    let canonical_footer_sig = if total_indexable >= 5 && footer_sig_freq.len() > 1 {
        homepage_footer_sig.or_else(|| {
            footer_sig_freq
                .iter()
                .max_by_key(|(_, c)| *c)
                .map(|(k, _)| *k)
        })
    } else {
        None
    };

    // For shared versioned assets (used on >= 5 indexable routes with >= 2 versions), pick target version
    // (highest numeric v=N if all queries are v=<u32>, otherwise most frequent query string).
    let mut canonical_asset_version: BTreeMap<&str, (&str, usize)> = BTreeMap::new();
    for (base, qmap) in &versioned_freq {
        let total_uses: usize = qmap.values().sum();
        if total_uses >= 5 && qmap.len() >= 2 {
            let parsed_nums: Option<Vec<(&str, u64, usize)>> = qmap
                .iter()
                .map(|(&q, &cnt)| {
                    q.strip_prefix("v=")
                        .and_then(|s| s.parse::<u64>().ok())
                        .map(|n| (q, n, cnt))
                })
                .collect();
            let chosen = if let Some(nums) = parsed_nums {
                nums.into_iter()
                    .max_by_key(|&(_, n, _)| n)
                    .map(|(q, _, cnt)| (q, cnt))
            } else {
                qmap.iter()
                    .max_by_key(|(_, &cnt)| cnt)
                    .map(|(&q, &cnt)| (q, cnt))
            };
            if let Some(best) = chosen {
                canonical_asset_version.insert(*base, best);
            }
        }
    }

    let (dom_css, dom_css_cnt) = css_freq
        .iter()
        .max_by_key(|(_, &c)| c)
        .map(|(&s, &c)| (s, c))
        .unwrap_or(("", 0));
    let check_shared_css = total_indexable >= 5
        && !dom_css.is_empty()
        && (dom_css_cnt as f64 / total_indexable as f64) >= 0.70;

    let total_routes = graph.routes.len();
    let expect_footer = total_routes >= 5 && (total_with_footer as f64 / total_routes as f64) >= 0.7;

    let (dom_nav, dom_nav_cnt) = nav_freq
        .iter()
        .max_by_key(|(_, &c)| c)
        .map(|(&s, &c)| (s, c))
        .unwrap_or(("", 0));
    let dom_nav_links: BTreeSet<&str> = dom_nav.split('|').filter(|s| !s.is_empty()).collect();
    let check_nav_div = total_routes >= 5
        && dom_nav_links.len() >= 3
        && (dom_nav_cnt as f64 / total_routes as f64) >= 0.5;

    let mut all_site_colors = BTreeSet::new();

    for r in graph.routes.values() {
        let f = &r.text_flags;
        let noindex = is_noindex(r.robots.as_deref());

        if f.has_soft_404_signal {
            findings.push(create_finding(
                "homepage_soft_404",
                Severity::P0,
                DetectionMethod::Deterministic,
                &r.id,
                format!("Homepage soft-404 detected on {}", r.path),
                format!("Route {} rendered the homepage title/H1 instead of its dedicated view.", r.path),
                vec![Evidence {
                    route: Some(r.path.clone()),
                    selector: Some("h1".to_string()),
                    excerpt: None,
                    observed_value: Some(serde_json::json!(r.h1s.first().or(r.title.as_ref()))),
                    source_type: Some(r.source_type),
                    source_location: r.source_location.clone(),
                    observation_id: None,
                }],
                vec![r.path.clone()],
                vec![],
                vec![r.template_id.clone()],
                Some("Return a true 404 or 301 redirect instead of silently serving the homepage.".to_string()),
                "beetle:template",
            ));
        }

        if f.unstyled_chrome {
            findings.push(create_finding(
                "unstyled_shared_chrome",
                Severity::P0,
                DetectionMethod::Deterministic,
                &r.id,
                format!("Unstyled shared navigation chrome on {}", r.path),
                format!("Route {} renders <header>/<nav> without any matching stylesheet or nav CSS rules.", r.path),
                vec![Evidence {
                    route: Some(r.path.clone()),
                    selector: Some("header".to_string()),
                    excerpt: None,
                    observed_value: None,
                    source_type: Some(r.source_type),
                    source_location: r.source_location.clone(),
                    observation_id: None,
                }],
                vec![r.path.clone()],
                vec![],
                vec![r.template_id.clone()],
                Some("Include the shared layout stylesheet in this route's template.".to_string()),
                "beetle:template",
            ));
        }

        if expect_footer && r.footer_signature.is_empty() && !noindex {
            findings.push(create_finding(
                "missing_shared_footer",
                Severity::P2,
                DetectionMethod::Deterministic,
                &r.id,
                format!("Missing shared <footer> links on {}", r.path),
                format!("Most routes render a shared footer, but {} has no <footer> links.", r.path),
                vec![Evidence {
                    route: Some(r.path.clone()),
                    selector: Some("footer".to_string()),
                    excerpt: None,
                    observed_value: None,
                    source_type: Some(r.source_type),
                    source_location: r.source_location.clone(),
                    observation_id: None,
                }],
                vec![r.path.clone()],
                vec![],
                vec![r.template_id.clone()],
                Some("Render the shared footer component consistently across all indexable routes.".to_string()),
                "beetle:template",
            ));
        }

        if !f.unicode_tofu_icons.is_empty() {
            findings.push(create_finding(
                "unicode_tofu_icon_risk",
                Severity::P2,
                DetectionMethod::Deterministic,
                &format!("tofu_icon::{}", r.id),
                format!(
                    "Rare Unicode icon glyph(s) on {} may render as tofu boxes: {}",
                    r.path,
                    f.unicode_tofu_icons.join(" ")
                ),
                format!(
                    "Route {} uses raw Unicode symbols ({}) inside icon containers, which frequently render as empty tofu rectangles on Android/Linux/Windows.",
                    r.path,
                    f.unicode_tofu_icons.join(", ")
                ),
                vec![Evidence {
                    route: Some(r.path.clone()),
                    selector: Some("[class*='icon']".to_string()),
                    excerpt: Some(f.unicode_tofu_icons.join(" ")),
                    observed_value: Some(serde_json::json!(f.unicode_tofu_icons)),
                    source_type: Some(r.source_type),
                    source_location: r.source_location.clone(),
                    observation_id: None,
                }],
                vec![r.path.clone()],
                vec![],
                vec![r.template_id.clone()],
                Some("Replace raw Unicode icon glyphs with inline <svg> icons so rendering is crisp across all OS fonts.".to_string()),
                "beetle:template",
            ));
        }

        if !f.zero_currency_leaks.is_empty() {
            findings.push(create_finding(
                "zero_currency_placeholder_leak",
                Severity::P1,
                DetectionMethod::Deterministic,
                &format!("zero_currency::{}", r.id),
                format!(
                    "Zero-currency placeholder leaked on {}: {}",
                    r.path,
                    f.zero_currency_leaks.join(", ")
                ),
                format!(
                    "Route {} renders zero-valued currency placeholder(s) ({}) in visible text, indicating missing pricing or valuation data.",
                    r.path,
                    f.zero_currency_leaks.join(", ")
                ),
                vec![Evidence {
                    route: Some(r.path.clone()),
                    selector: Some("body".to_string()),
                    excerpt: Some(f.zero_currency_leaks.join(", ")),
                    observed_value: Some(serde_json::json!(f.zero_currency_leaks)),
                    source_type: Some(r.source_type),
                    source_location: r.source_location.clone(),
                    observation_id: None,
                }],
                vec![r.path.clone()],
                vec![],
                vec![r.template_id.clone()],
                Some("Suppress zero-valued currency strings when a price or valuation is unavailable (render an explicit status label or dash instead).".to_string()),
                "beetle:template",
            ));
        }

        if check_shared_css && !noindex && !r.local_assets.iter().any(|a| a == dom_css) {
            findings.push(create_finding(
                "shared_stylesheet_drift",
                Severity::P1,
                DetectionMethod::Deterministic,
                &format!("shared_css::{}", r.id),
                format!(
                    "Route {} omits shared stylesheet {}",
                    r.path, dom_css
                ),
                format!(
                    "{} of {} indexable routes load shared stylesheet {}, but {} does not include it.",
                    dom_css_cnt, total_indexable, dom_css, r.path
                ),
                vec![Evidence {
                    route: Some(r.path.clone()),
                    selector: Some("link[rel=\"stylesheet\"]".to_string()),
                    excerpt: Some(dom_css.to_string()),
                    observed_value: Some(serde_json::json!(r.local_assets)),
                    source_type: Some(r.source_type),
                    source_location: r.source_location.clone(),
                    observation_id: None,
                }],
                vec![r.path.clone()],
                vec![],
                vec![r.template_id.clone()],
                Some(format!("Load the site's shared stylesheet ({}) in this route's layout instead of hand-coding isolated styles.", dom_css)),
                "beetle:template",
            ));
        }

        if expect_theme_toggle && !noindex && !r.text_flags.has_theme_toggle {
            findings.push(create_finding(
                "theme_toggle_parity",
                Severity::P2,
                DetectionMethod::Deterministic,
                &format!("theme_parity::{}", r.id),
                format!("Route {} omits the site's dark/light theme toggle", r.path),
                format!(
                    "The site ships a theme toggle on {} of {} indexable routes, but {} omits it, breaking dark/light mode continuity.",
                    total_with_theme, total_indexable, r.path
                ),
                vec![Evidence {
                    route: Some(r.path.clone()),
                    selector: Some("[data-theme]".to_string()),
                    excerpt: None,
                    observed_value: Some(serde_json::json!(false)),
                    source_type: Some(r.source_type),
                    source_location: r.source_location.clone(),
                    observation_id: None,
                }],
                vec![r.path.clone()],
                vec![],
                vec![r.template_id.clone()],
                Some("Include the shared theme toggle control and data-theme script in this route's layout.".to_string()),
                "beetle:template",
            ));
        }

        if let (Some(exp_hdr), Some(got_hdr)) = (canonical_header_sig, r.text_flags.header_class_sig.as_deref()) {
            if !noindex && got_hdr != exp_hdr {
                findings.push(create_finding(
                    "header_implementation_drift",
                    Severity::P1,
                    DetectionMethod::Deterministic,
                    &format!("header_drift::{}::{}", r.template_id, got_hdr),
                    format!("Route {} uses divergent <header class=\"{}\"> (expected \"{}\")", r.path, got_hdr, exp_hdr),
                    format!(
                        "Homepage/site uses <header class=\"{}\">, but {} renders a separate <header class=\"{}\"> implementation, causing navigation and mobile-height inconsistency.",
                        exp_hdr, r.path, got_hdr
                    ),
                    vec![Evidence {
                        route: Some(r.path.clone()),
                        selector: Some("header".to_string()),
                        excerpt: Some(format!("got={}, expected={}", got_hdr, exp_hdr)),
                        observed_value: Some(serde_json::json!({"header": got_hdr, "expected": exp_hdr})),
                        source_type: Some(r.source_type),
                        source_location: r.source_location.clone(),
                        observation_id: None,
                    }],
                    vec![r.path.clone()],
                    vec![],
                    vec![r.template_id.clone()],
                    Some(format!("Replace <header class=\"{}\"> with the site's shared <header class=\"{}\"> component.", got_hdr, exp_hdr)),
                    "beetle:template",
                ));
            }
        }

        if let (Some(exp_ft), Some(got_ft)) = (canonical_footer_sig, r.text_flags.footer_class_sig.as_deref()) {
            if !noindex && got_ft != exp_ft {
                findings.push(create_finding(
                    "footer_implementation_drift",
                    Severity::P2,
                    DetectionMethod::Deterministic,
                    &format!("footer_drift::{}::{}", r.template_id, got_ft),
                    format!("Route {} uses divergent <footer class=\"{}\"> (expected \"{}\")", r.path, got_ft, exp_ft),
                    format!(
                        "Homepage/site uses <footer class=\"{}\">, but {} renders a separate <footer class=\"{}\"> layout.",
                        exp_ft, r.path, got_ft
                    ),
                    vec![Evidence {
                        route: Some(r.path.clone()),
                        selector: Some("footer".to_string()),
                        excerpt: Some(format!("got={}, expected={}", got_ft, exp_ft)),
                        observed_value: Some(serde_json::json!({"footer": got_ft, "expected": exp_ft})),
                        source_type: Some(r.source_type),
                        source_location: r.source_location.clone(),
                        observation_id: None,
                    }],
                    vec![r.path.clone()],
                    vec![],
                    vec![r.template_id.clone()],
                    Some(format!("Replace <footer class=\"{}\"> with the site's shared <footer class=\"{}\"> component.", got_ft, exp_ft)),
                    "beetle:template",
                ));
            }
        }

        if !noindex {
            for va in &r.versioned_assets {
                if let Some((base, q)) = va.split_once('?') {
                    if let Some(&(expected_q, _)) = canonical_asset_version.get(base) {
                        if q != expected_q {
                            findings.push(create_finding(
                                "asset_version_drift",
                                Severity::P2,
                                DetectionMethod::Deterministic,
                                &format!("asset_ver::{}::{}", r.id, base),
                                format!(
                                    "Stale asset version {}?{} on {} (latest is ?{})",
                                    base, q, r.path, expected_q
                                ),
                                format!(
                                    "Route {} loads {}?{}, while other routes load {}?{}, causing cached styling/script drift.",
                                    r.path, base, q, base, expected_q
                                ),
                                vec![Evidence {
                                    route: Some(r.path.clone()),
                                    selector: Some("link, script".to_string()),
                                    excerpt: Some(va.clone()),
                                    observed_value: Some(serde_json::json!({
                                        "observed": va,
                                        "expected": format!("{base}?{expected_q}")
                                    })),
                                    source_type: Some(r.source_type),
                                    source_location: r.source_location.clone(),
                                    observation_id: None,
                                }],
                                vec![r.path.clone()],
                                vec![],
                                vec![r.template_id.clone()],
                                Some(format!("Update {base}?{q} to {base}?{expected_q} in this route's template.")),
                                "beetle:template",
                            ));
                        }
                    }
                }
            }
        }

        if !f.placeholder_hrefs.is_empty() {
            findings.push(create_finding(
                "placeholder_href_leak",
                Severity::P1,
                DetectionMethod::Deterministic,
                &format!("placeholder_href::{}", r.id),
                format!(
                    "Stubbed/placeholder link(s) on {}: {}",
                    r.path,
                    f.placeholder_hrefs.join(", ")
                ),
                format!(
                    "Route {} contains unfinished placeholder links ({}) such as href=\"#\", empty href, javascript:void(0), or hardcoded localhost URLs.",
                    r.path,
                    f.placeholder_hrefs.join(", ")
                ),
                vec![Evidence {
                    route: Some(r.path.clone()),
                    selector: Some("a[href]".to_string()),
                    excerpt: Some(f.placeholder_hrefs.join(", ")),
                    observed_value: Some(serde_json::json!(f.placeholder_hrefs)),
                    source_type: Some(r.source_type),
                    source_location: r.source_location.clone(),
                    observation_id: None,
                }],
                vec![r.path.clone()],
                vec![],
                vec![r.template_id.clone()],
                Some("Wire each stubbed link to a real destination route or replace non-navigation actions with a <button type=\"button\">.".to_string()),
                "beetle:template",
            ));
        }

        if !f.placeholder_content.is_empty() {
            findings.push(create_finding(
                "placeholder_content_leak",
                Severity::P1,
                DetectionMethod::Heuristic,
                &format!("placeholder_copy::{}", r.id),
                format!(
                    "Placeholder copy leaked on {}: {}",
                    r.path,
                    f.placeholder_content.join(", ")
                ),
                format!(
                    "Route {} renders unfinished placeholder text ({}) in visible copy.",
                    r.path,
                    f.placeholder_content.join(", ")
                ),
                vec![Evidence {
                    route: Some(r.path.clone()),
                    selector: Some("body".to_string()),
                    excerpt: Some(f.placeholder_content.join(", ")),
                    observed_value: Some(serde_json::json!(f.placeholder_content)),
                    source_type: Some(r.source_type),
                    source_location: r.source_location.clone(),
                    observation_id: None,
                }],
                vec![r.path.clone()],
                vec![],
                vec![r.template_id.clone()],
                Some("Replace Lorem ipsum, TODO/FIXME markers, and dummy contact details with real production copy.".to_string()),
                "beetle:template",
            ));
        }

        if !f.template_leaks.is_empty() {
            findings.push(create_finding(
                "template_artifact_leak",
                Severity::P0,
                DetectionMethod::Deterministic,
                &format!("{}::{}", r.id, f.template_leaks.join(",")),
                format!("Template leak ({}) on {}", f.template_leaks.join(", "), r.path),
                format!("Rendered HTML on {} contains unresolved template artifacts: {}.", r.path, f.template_leaks.join(", ")),
                vec![Evidence {
                    route: Some(r.path.clone()),
                    selector: None,
                    excerpt: None,
                    observed_value: Some(serde_json::json!(f.template_leaks)),
                    source_type: Some(r.source_type),
                    source_location: r.source_location.clone(),
                    observation_id: None,
                }],
                vec![r.path.clone()],
                vec![],
                vec![r.template_id.clone()],
                Some("Fix template interpolation and guard null/empty values before rendering.".to_string()),
                "beetle:template",
            ));
        }

        // Thin-content / low-text-ratio heuristic: heavy DOM shell with almost zero visible copy
        let is_ok_status = r.status_code.map(|c| c == 200).unwrap_or(true);
        if is_ok_status && !noindex && r.redirect_chain.is_empty() && r.word_count < 25 && r.dom_node_count >= 15 {
            findings.push(create_finding(
                "thin_content_page",
                Severity::P2,
                DetectionMethod::Heuristic,
                &r.id,
                format!("Thin / sparse rendered content on {} ({} words across {} DOM nodes)", r.path, r.word_count, r.dom_node_count),
                format!(
                    "Route {} renders {} DOM elements but only {} visible words, indicating an incomplete template, failed data fetch, or unhydrated CSR shell.",
                    r.path, r.dom_node_count, r.word_count
                ),
                vec![Evidence {
                    route: Some(r.path.clone()),
                    selector: Some("main".to_string()),
                    excerpt: None,
                    observed_value: Some(serde_json::json!({
                        "wordCount": r.word_count,
                        "domNodeCount": r.dom_node_count
                    })),
                    source_type: Some(r.source_type),
                    source_location: r.source_location.clone(),
                    observation_id: None,
                }],
                vec![r.path.clone()],
                vec![],
                vec![r.template_id.clone()],
                Some("Verify SSR/SSG data loading and ensure the route renders meaningful primary content (or mark utility routes noindex).".to_string()),
                "beetle:template",
            ));
        }

        if !f.ssr_empty_states.is_empty() && !noindex {
            findings.push(create_finding(
                "ssr_empty_state_leak",
                Severity::P1,
                DetectionMethod::Deterministic,
                &format!("{}::empty-state", r.id),
                format!("SSR empty state ({}) on {}", f.ssr_empty_states.join(", "), r.path),
                format!("Indexable route {} renders empty/error placeholder text in static HTML.", r.path),
                vec![Evidence {
                    route: Some(r.path.clone()),
                    selector: None,
                    excerpt: None,
                    observed_value: Some(serde_json::json!(f.ssr_empty_states)),
                    source_type: Some(r.source_type),
                    source_location: r.source_location.clone(),
                    observation_id: None,
                }],
                vec![r.path.clone()],
                vec![],
                vec![r.template_id.clone()],
                Some("Hide empty sections or serve cached SSR data instead of empty placeholders.".to_string()),
                "beetle:template",
            ));
        }

        if !f.currency_sign_bugs.is_empty() {
            findings.push(create_finding(
                "currency_sign_typo",
                Severity::P2,
                DetectionMethod::Deterministic,
                &format!("{}::currency", r.id),
                format!("Malformed negative currency ({}) on {}", f.currency_sign_bugs.join(", "), r.path),
                format!("Negative sign appears after currency symbol on {}.", r.path),
                vec![Evidence {
                    route: Some(r.path.clone()),
                    selector: None,
                    excerpt: None,
                    observed_value: Some(serde_json::json!(f.currency_sign_bugs)),
                    source_type: Some(r.source_type),
                    source_location: r.source_location.clone(),
                    observation_id: None,
                }],
                vec![r.path.clone()],
                vec![],
                vec![r.template_id.clone()],
                Some("Format negative currency as -₹X.XX / -$X.XX.".to_string()),
                "beetle:template",
            ));
        }

        if !f.broken_ordinals.is_empty() {
            findings.push(create_finding(
                "broken_english_ordinal",
                Severity::P2,
                DetectionMethod::Deterministic,
                &format!("{}::ordinal", r.id),
                format!("Broken English ordinal ({}) on {}", f.broken_ordinals.join(", "), r.path),
                format!("Invalid ordinal suffix detected on {}.", r.path),
                vec![Evidence {
                    route: Some(r.path.clone()),
                    selector: None,
                    excerpt: None,
                    observed_value: Some(serde_json::json!(f.broken_ordinals)),
                    source_type: Some(r.source_type),
                    source_location: r.source_location.clone(),
                    observation_id: None,
                }],
                vec![r.path.clone()],
                vec![],
                vec![r.template_id.clone()],
                Some("Use a proper English ordinal formatter (1st, 2nd, 3rd, 11th, 12th, 13th).".to_string()),
                "beetle:template",
            ));
        }

        if !f.grammar_bugs.is_empty() {
            findings.push(create_finding(
                "grammar_plural_bug",
                Severity::P3,
                DetectionMethod::Deterministic,
                &format!("{}::grammar", r.id),
                format!("Singular/plural mismatch ({}) on {}", f.grammar_bugs.join(", "), r.path),
                format!("Plural noun used with count 1 on {}.", r.path),
                vec![Evidence {
                    route: Some(r.path.clone()),
                    selector: None,
                    excerpt: None,
                    observed_value: Some(serde_json::json!(f.grammar_bugs)),
                    source_type: Some(r.source_type),
                    source_location: r.source_location.clone(),
                    observation_id: None,
                }],
                vec![r.path.clone()],
                vec![],
                vec![r.template_id.clone()],
                Some("Use singular nouns when count === 1.".to_string()),
                "beetle:template",
            ));
        }

        if check_nav_div && !r.nav_signature.is_empty() && !noindex {
            let page_links: BTreeSet<&str> = r.nav_signature.split('|').filter(|s| !s.is_empty()).collect();
            let missing: Vec<&str> = dom_nav_links.difference(&page_links).copied().collect();
            if missing.len() >= 2 {
                findings.push(create_finding(
                    "nav_set_divergence",
                    Severity::P2,
                    DetectionMethod::Deterministic,
                    &format!("{}::nav-div", r.id),
                    format!("Navigation diverges from sitewide header on {} (missing {})", r.path, missing.join(", ")),
                    format!("Route {} is missing {} primary navigation links present across the rest of the site.", r.path, missing.len()),
                    vec![Evidence {
                        route: Some(r.path.clone()),
                        selector: Some("nav".to_string()),
                        excerpt: None,
                        observed_value: Some(serde_json::json!(missing)),
                        source_type: Some(r.source_type),
                        source_location: r.source_location.clone(),
                        observation_id: None,
                    }],
                    vec![r.path.clone()],
                    vec![],
                    vec![r.template_id.clone()],
                    Some("Render the shared sitewide navigation component on this route.".to_string()),
                    "beetle:template",
                ));
            }
        }

        if !f.has_main_landmark && !noindex {
            findings.push(create_finding(
                "missing_main_landmark",
                Severity::P2,
                DetectionMethod::Deterministic,
                &format!("{}::no-main", r.id),
                format!("Missing <main> landmark on {}", r.path),
                format!("Page {} has no <main> or role=\"main\" landmark.", r.path),
                vec![Evidence {
                    route: Some(r.path.clone()),
                    selector: Some("body".to_string()),
                    excerpt: None,
                    observed_value: None,
                    source_type: Some(r.source_type),
                    source_location: r.source_location.clone(),
                    observation_id: None,
                }],
                vec![r.path.clone()],
                vec![],
                vec![r.template_id.clone()],
                Some("Wrap primary page content inside a semantic <main> element.".to_string()),
                "beetle:template",
            ));
        }

        if !f.skipped_heading_levels.is_empty() {
            findings.push(create_finding(
                "skipped_heading_levels",
                Severity::P3,
                DetectionMethod::Deterministic,
                &format!("{}::heading-skip", r.id),
                format!("Skipped heading level ({}) on {}", f.skipped_heading_levels.join(", "), r.path),
                format!("Heading hierarchy jumps levels on {}.", r.path),
                vec![Evidence {
                    route: Some(r.path.clone()),
                    selector: None,
                    excerpt: None,
                    observed_value: Some(serde_json::json!(f.skipped_heading_levels)),
                    source_type: Some(r.source_type),
                    source_location: r.source_location.clone(),
                    observation_id: None,
                }],
                vec![r.path.clone()],
                vec![],
                vec![r.template_id.clone()],
                Some("Use sequential heading levels (h1 -> h2 -> h3) without skipping.".to_string()),
                "beetle:template",
            ));
        }

        if f.unlabeled_form_controls > 0 {
            findings.push(create_finding(
                "unlabeled_form_control",
                Severity::P2,
                DetectionMethod::Deterministic,
                &format!("{}::form-labels", r.id),
                format!("{} form input/select control(s) missing accessible label on {}", f.unlabeled_form_controls, r.path),
                format!("Route {} contains {} form control(s) without <label> or aria-label.", r.path, f.unlabeled_form_controls),
                vec![Evidence {
                    route: Some(r.path.clone()),
                    selector: Some("input, select, textarea".to_string()),
                    excerpt: None,
                    observed_value: Some(serde_json::json!(f.unlabeled_form_controls)),
                    source_type: Some(r.source_type),
                    source_location: r.source_location.clone(),
                    observation_id: None,
                }],
                vec![r.path.clone()],
                vec![],
                vec![r.template_id.clone()],
                Some("Associate a <label for='...'> or add aria-label to every interactive input/select.".to_string()),
                "beetle:template",
            ));
        }

        if !f.label_name_mismatches.is_empty() {
            findings.push(create_finding(
                "label_content_name_mismatch",
                Severity::P2,
                DetectionMethod::Deterministic,
                &format!("{}::label-name", r.id),
                format!("Visible button/link text mismatches aria-label on {}", r.path),
                format!("Accessible name does not contain visible label: {}.", f.label_name_mismatches.join("; ")),
                vec![Evidence {
                    route: Some(r.path.clone()),
                    selector: Some("button[aria-label], a[aria-label]".to_string()),
                    excerpt: None,
                    observed_value: Some(serde_json::json!(f.label_name_mismatches)),
                    source_type: Some(r.source_type),
                    source_location: r.source_location.clone(),
                    observation_id: None,
                }],
                vec![r.path.clone()],
                vec![],
                vec![r.template_id.clone()],
                Some("Remove redundant aria-label or ensure it includes the visible button/link text.".to_string()),
                "beetle:template",
            ));
        }

        if f.empty_ssr_tables > 0 && !noindex {
            findings.push(create_finding(
                "empty_ssr_table",
                Severity::P1,
                DetectionMethod::Deterministic,
                &format!("{}::empty-ssr-table", r.id),
                format!("{} empty SSR <tbody> table(s) on {}", f.empty_ssr_tables, r.path),
                format!("Route {} renders {} table(s) with column headers (<thead>) but empty <tbody> in raw HTML, hiding core data from search/LLM crawlers.", r.path, f.empty_ssr_tables),
                vec![Evidence {
                    route: Some(r.path.clone()),
                    selector: Some("table > tbody:empty".to_string()),
                    excerpt: None,
                    observed_value: Some(serde_json::json!(f.empty_ssr_tables)),
                    source_type: Some(r.source_type),
                    source_location: r.source_location.clone(),
                    observation_id: None,
                }],
                vec![r.path.clone()],
                vec![],
                vec![r.template_id.clone()],
                Some("Server-side render initial table rows inside <tbody> so crawlers and no-JS users see real data.".to_string()),
                "beetle:template",
            ));
        }

        if !f.duplicate_table_rows.is_empty() {
            findings.push(create_finding(
                "duplicate_table_rows",
                Severity::P2,
                DetectionMethod::Deterministic,
                &format!("{}::dup-table-rows", r.id),
                format!("Matching values after the first column ({}) on {}", f.duplicate_table_rows.join(", "), r.path),
                format!("Table on {} has matching cells after the first column for {}. Different identifiers may represent distinct records.", r.path, f.duplicate_table_rows.join(", ")),
                vec![Evidence {
                    route: Some(r.path.clone()),
                    selector: Some("table > tbody > tr".to_string()),
                    excerpt: None,
                    observed_value: Some(serde_json::json!(f.duplicate_table_rows)),
                    source_type: Some(r.source_type),
                    source_location: r.source_location.clone(),
                    observation_id: None,
                }],
                vec![r.path.clone()],
                vec![],
                vec![r.template_id.clone()],
                Some("Compare source identifiers and aggregation keys before merging or removing rows.".to_string()),
                "beetle:template",
            ));
        }

        if !f.duplicate_word_phrases.is_empty() {
            findings.push(create_finding(
                "duplicate_word_phrase",
                Severity::P2,
                DetectionMethod::Deterministic,
                &format!("{}::dup-phrase", r.id),
                format!("Repeated word/phrase typo ({}) on {}", f.duplicate_word_phrases.join(", "), r.path),
                format!("Visible copy on {} contains repeated adjacent words/phrases: {}.", r.path, f.duplicate_word_phrases.join(", ")),
                vec![Evidence {
                    route: Some(r.path.clone()),
                    selector: None,
                    excerpt: Some(f.duplicate_word_phrases.join(", ")),
                    observed_value: Some(serde_json::json!(f.duplicate_word_phrases)),
                    source_type: Some(r.source_type),
                    source_location: r.source_location.clone(),
                    observation_id: None,
                }],
                vec![r.path.clone()],
                vec![],
                vec![r.template_id.clone()],
                Some("Deduplicate template string concatenation so words/phrases do not repeat.".to_string()),
                "beetle:template",
            ));
        }

        for c in &f.inline_hex_colors {
            all_site_colors.insert(c.clone());
        }
    }

    if all_site_colors.len() > 40 {
        findings.push(create_finding(
            "color_token_sprawl",
            Severity::P3,
            DetectionMethod::Heuristic,
            "sitewide::color-sprawl",
            format!("Design-token color sprawl: {} distinct hex colors across inline styles", all_site_colors.len()),
            format!("{} unique hex colors appear across site templates (> 40 threshold), indicating inconsistent styling tokens.", all_site_colors.len()),
            vec![Evidence {
                route: Some("/".to_string()),
                selector: Some("style".to_string()),
                excerpt: None,
                observed_value: Some(serde_json::json!(all_site_colors.iter().take(15).collect::<Vec<_>>())),
                source_type: None,
                source_location: None,
                observation_id: None,
            }],
            vec!["/".to_string()],
            vec![],
            vec![],
            Some("Consolidate page colors onto shared CSS custom properties (--brand, --bg, --surface, --ink, --muted).".to_string()),
            "beetle:template",
        ));
    }

    findings
}
