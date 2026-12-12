use crate::config::BeetleConfig;
use crate::ingest::PagePayload;
use crate::ir::{
    stable_hash, EntityNode, FactNode, GraphContribution, ObservationNode, RouteNode, TemplateNode,
    TextFlags,
};
use chrono::Utc;
use once_cell::sync::Lazy;
use regex::Regex;
use scraper::{Html, Selector};
use std::collections::BTreeSet;

static SEL_TITLE: Lazy<Selector> = Lazy::new(|| Selector::parse("title").unwrap());
static SEL_META_DESC: Lazy<Selector> =
    Lazy::new(|| Selector::parse("meta[name=\"description\"]").unwrap());
static SEL_META_ROBOTS: Lazy<Selector> =
    Lazy::new(|| Selector::parse("meta[name=\"robots\"]").unwrap());
static SEL_CANONICAL: Lazy<Selector> =
    Lazy::new(|| Selector::parse("link[rel=\"canonical\"]").unwrap());
static SEL_STYLESHEET: Lazy<Selector> =
    Lazy::new(|| Selector::parse("link[rel=\"stylesheet\"]").unwrap());
static SEL_STYLE: Lazy<Selector> = Lazy::new(|| Selector::parse("style").unwrap());
static SEL_H1: Lazy<Selector> = Lazy::new(|| Selector::parse("h1").unwrap());
static SEL_HEADINGS: Lazy<Selector> =
    Lazy::new(|| Selector::parse("h1, h2, h3, h4, h5, h6").unwrap());
static SEL_A: Lazy<Selector> = Lazy::new(|| Selector::parse("a[href]").unwrap());
static SEL_NAV_A: Lazy<Selector> =
    Lazy::new(|| Selector::parse("header nav a[href], nav a[href]").unwrap());
static SEL_FOOTER_A: Lazy<Selector> = Lazy::new(|| Selector::parse("footer a[href]").unwrap());
static SEL_HEADER: Lazy<Selector> = Lazy::new(|| Selector::parse("header").unwrap());
static SEL_NAV: Lazy<Selector> = Lazy::new(|| Selector::parse("nav").unwrap());
static SEL_MAIN: Lazy<Selector> = Lazy::new(|| Selector::parse("main, [role=\"main\"]").unwrap());
static SEL_IMG: Lazy<Selector> = Lazy::new(|| Selector::parse("img").unwrap());
static SEL_JSONLD: Lazy<Selector> =
    Lazy::new(|| Selector::parse("script[type=\"application/ld+json\"]").unwrap());
static SEL_BODY: Lazy<Selector> = Lazy::new(|| Selector::parse("body").unwrap());
static SEL_ID: Lazy<Selector> = Lazy::new(|| Selector::parse("[id]").unwrap());
static SEL_LABEL_FOR: Lazy<Selector> = Lazy::new(|| Selector::parse("label[for]").unwrap());
static SEL_FORM_CTRL: Lazy<Selector> =
    Lazy::new(|| Selector::parse("input, select, textarea").unwrap());
static SEL_ARIA_BTN: Lazy<Selector> =
    Lazy::new(|| Selector::parse("button[aria-label], a[aria-label]").unwrap());

static RE_TAG_STRIP: Lazy<Regex> = Lazy::new(|| Regex::new(r"<[^>]+>").unwrap());
static RE_SCRIPT_STYLE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?is)<(?:script|style|noscript)[^>]*>.*?</(?:script|style|noscript)>").unwrap());
static RE_WS: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s+").unwrap());
static RE_EMPTY_COUNT: Lazy<Regex> =
    Lazy::new(|| Regex::new(r">\s+(?:players|items|results|products)\s*<").unwrap());
static RE_MUSTACHE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\{\{\s*[a-zA-Z0-9_.]+\s*\}\}").unwrap());
static RE_NAN: Lazy<Regex> = Lazy::new(|| Regex::new(r">\s*NaN\s*<").unwrap());
static RE_UNDEF: Lazy<Regex> = Lazy::new(|| Regex::new(r">\s*undefined\s*<").unwrap());
static RE_NULL: Lazy<Regex> = Lazy::new(|| Regex::new(r">\s*null\s*<").unwrap());
static RE_BROKEN_STYLE: Lazy<Regex> = Lazy::new(|| Regex::new(r#"style=\\""#).unwrap());
static RE_BROKEN_ORDINAL: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\b\d*(?:11st|12nd|13rd|[04-9](?:st|nd|rd)|[02-9](?:1th|2th|3th))\b").unwrap());
static RE_CURRENCY_SIGN: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?:₹|\$|€|£)-\d+(?:\.\d+)?").unwrap());
static RE_GRAMMAR: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)\b1\s+(?:matches|wickets|items|products|results|reviews)\b").unwrap());
static RE_HEX_COLOR: Lazy<Regex> = Lazy::new(|| Regex::new(r"#[0-9a-fA-F]{6}\b").unwrap());
static RE_FLOAT: Lazy<Regex> = Lazy::new(|| Regex::new(r"\b\d+\.\d\b").unwrap());
static RE_NUM: Lazy<Regex> = Lazy::new(|| Regex::new(r"-?\d+(?:\.\d+)?").unwrap());

fn detect_template_id(path: &str) -> String {
    let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    if segs.is_empty() {
        "tmpl:home".to_string()
    } else if segs.len() == 1 {
        format!("tmpl:{}", segs[0])
    } else {
        format!("tmpl:{}/:slug", segs[0])
    }
}

/// Streaming single-page DOM extractor:
/// Parses one HTML document, extracts all structural, SEO, GSC, a11y, link, and declarative facts,
/// and immediately drops the DOM when returning `GraphContribution`.
pub fn extract_page(page: &PagePayload, config: &BeetleConfig) -> GraphContribution {
    let doc = Html::parse_document(&page.html);
    let base_parsed = url::Url::parse(&config.base_url).ok();
    let page_parsed = url::Url::parse(&page.url).ok();

    let title = doc
        .select(&SEL_TITLE)
        .next()
        .map(|el| RE_WS.replace_all(&el.text().collect::<String>(), " ").trim().to_string())
        .filter(|s| !s.is_empty());

    let description = doc
        .select(&SEL_META_DESC)
        .next()
        .and_then(|el| el.value().attr("content"))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let robots = doc
        .select(&SEL_META_ROBOTS)
        .next()
        .and_then(|el| el.value().attr("content"))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let canonical_url = doc
        .select(&SEL_CANONICAL)
        .next()
        .and_then(|el| el.value().attr("href"))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let h1s: Vec<String> = doc
        .select(&SEL_H1)
        .map(|el| RE_WS.replace_all(&el.text().collect::<String>(), " ").trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    // Outgoing internal links (keeping hash fragments for anchor checks)
    let mut outgoing_links = BTreeSet::new();
    for el in doc.select(&SEL_A) {
        if let Some(href) = el.value().attr("href") {
            let h = href.trim();
            if h.is_empty()
                || h.starts_with('#')
                || h.starts_with("mailto:")
                || h.starts_with("tel:")
                || h.starts_with("javascript:")
            {
                continue;
            }
            if let (Some(base_u), Some(page_u)) = (&base_parsed, &page_parsed) {
                if let Ok(resolved) = page_u.join(h) {
                    if resolved.origin() == base_u.origin() {
                        let mut p = resolved.path().to_string();
                        if let Some(q) = resolved.query() {
                            p.push('?');
                            p.push_str(q);
                        }
                        outgoing_links.insert(p);
                    }
                }
            }
        }
    }

    // Duplicate HTML IDs & anchor IDs
    let mut seen_ids = BTreeSet::new();
    let mut dup_ids = BTreeSet::new();
    for el in doc.select(&SEL_ID) {
        if let Some(id_val) = el.value().attr("id") {
            let clean = id_val.trim();
            if !clean.is_empty() && !seen_ids.insert(clean.to_string()) {
                dup_ids.insert(clean.to_string());
            }
        }
    }

    // Chrome signatures
    let nav_sig: Vec<String> = doc
        .select(&SEL_NAV_A)
        .take(12)
        .filter_map(|el| el.value().attr("href").map(|s| s.trim().to_string()))
        .filter(|s| !s.is_empty())
        .collect();
    let footer_sig: Vec<String> = doc
        .select(&SEL_FOOTER_A)
        .take(20)
        .filter_map(|el| el.value().attr("href").map(|s| s.trim().to_string()))
        .filter(|s| !s.is_empty())
        .collect();

    // Unstyled shared chrome check (matches TS v0.1.3 upgraded logic!)
    let header_el = doc.select(&SEL_HEADER).next();
    let has_header = header_el.is_some() || doc.select(&SEL_NAV).next().is_some();
    let has_ext_css = doc.select(&SEL_STYLESHEET).next().is_some();
    let inline_css: String = doc
        .select(&SEL_STYLE)
        .map(|el| el.text().collect::<String>())
        .collect();

    let mut unstyled_chrome = false;
    if has_header && !has_ext_css {
        if inline_css.len() <= 200 {
            unstyled_chrome = true;
        } else if let Some(h) = header_el {
            let classes: Vec<&str> = h
                .value()
                .attr("class")
                .unwrap_or("")
                .split_whitespace()
                .collect();
            if !classes.is_empty()
                && !classes
                    .iter()
                    .any(|c| inline_css.contains(&format!(".{c}")))
            {
                unstyled_chrome = true;
            }
        }
    }

    // JSON-LD extraction
    let mut json_ld_blocks = Vec::new();
    let mut json_ld_errors = Vec::new();
    for el in doc.select(&SEL_JSONLD) {
        let raw = el.text().collect::<String>();
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        match serde_json::from_str::<serde_json::Value>(trimmed) {
            Ok(val) => {
                if let Some(arr) = val.as_array() {
                    json_ld_blocks.extend(arr.iter().cloned());
                } else if let Some(graph) = val.get("@graph").and_then(|g| g.as_array()) {
                    json_ld_blocks.extend(graph.iter().cloned());
                } else {
                    json_ld_blocks.push(val);
                }
            }
            Err(e) => json_ld_errors.push(e.to_string()),
        }
    }

    // Images
    let mut image_count = 0usize;
    let mut missing_image_alt_count = 0usize;
    for img in doc.select(&SEL_IMG) {
        image_count += 1;
        let alt = img.value().attr("alt").unwrap_or("").trim();
        if alt.is_empty() {
            missing_image_alt_count += 1;
        }
    }

    // Visible text preserving spacing across adjacent block tags
    let body_html = doc
        .select(&SEL_BODY)
        .next()
        .map(|b| b.inner_html())
        .unwrap_or_else(|| page.html.clone());
    let no_scripts = RE_SCRIPT_STYLE.replace_all(&body_html, " ");
    let stripped = RE_TAG_STRIP.replace_all(&no_scripts, " ");
    let visible_text = RE_WS.replace_all(&stripped, " ").trim().to_string();
    let word_count = visible_text.split_whitespace().count();

    // Template leaks
    let mut template_leaks = Vec::new();
    if RE_EMPTY_COUNT.is_match(&page.html) {
        template_leaks.push("empty-count-cell".to_string());
    }
    if RE_MUSTACHE.is_match(&page.html) {
        template_leaks.push("uncompiled-mustache".to_string());
    }
    if RE_NAN.is_match(&page.html) {
        template_leaks.push("raw-nan-token".to_string());
    }
    if RE_UNDEF.is_match(&page.html) {
        template_leaks.push("raw-undefined-token".to_string());
    }
    if RE_NULL.is_match(&page.html) {
        template_leaks.push("raw-null-token".to_string());
    }
    if RE_BROKEN_STYLE.is_match(&page.html) {
        template_leaks.push("broken-style-attr".to_string());
    }

    // SSR empty states
    let mut ssr_empty_states = Vec::new();
    let vis_lower = visible_text.to_lowercase();
    if vis_lower.contains("no matching posts") {
        ssr_empty_states.push("no-matching-posts".to_string());
    }
    if vis_lower.contains("no records found") {
        ssr_empty_states.push("no-records-found".to_string());
    }
    if vis_lower.contains("request failed") {
        ssr_empty_states.push("request-failed".to_string());
    }

    let broken_ordinals: Vec<String> = RE_BROKEN_ORDINAL
        .find_iter(&visible_text)
        .map(|m| m.as_str().to_string())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .take(5)
        .collect();

    let currency_sign_bugs: Vec<String> = RE_CURRENCY_SIGN
        .find_iter(&visible_text)
        .map(|m| m.as_str().to_string())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .take(5)
        .collect();

    let grammar_bugs: Vec<String> = RE_GRAMMAR
        .find_iter(&visible_text)
        .map(|m| m.as_str().to_string())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .take(5)
        .collect();

    // Accessibility & semantic signals
    let has_main_landmark = doc.select(&SEL_MAIN).next().is_some();

    let mut skipped_heading_levels = BTreeSet::new();
    let mut prev_h = 0u8;
    for h in doc.select(&SEL_HEADINGS) {
        let lvl = h.value().name().as_bytes().get(1).copied().unwrap_or(b'1') - b'0';
        if prev_h > 0 && lvl > prev_h + 1 {
            skipped_heading_levels.insert(format!("h{prev_h}->h{lvl}"));
        }
        prev_h = lvl;
    }

    let label_for_ids: BTreeSet<String> = doc
        .select(&SEL_LABEL_FOR)
        .filter_map(|el| el.value().attr("for").map(|s| s.trim().to_string()))
        .filter(|s| !s.is_empty())
        .collect();

    let mut unlabeled_form_controls = 0usize;
    for ctrl in doc.select(&SEL_FORM_CTRL) {
        let t = ctrl.value().attr("type").unwrap_or("").to_lowercase();
        if matches!(t.as_str(), "hidden" | "submit" | "button" | "reset") {
            continue;
        }
        let has_aria = ctrl
            .value()
            .attr("aria-label")
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false)
            || ctrl
                .value()
                .attr("aria-labelledby")
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false);
        let linked = ctrl
            .value()
            .attr("id")
            .map(|id| label_for_ids.contains(id.trim()))
            .unwrap_or(false);
        let wrapped = ctrl.ancestors().any(|a| {
            a.value()
                .as_element()
                .map(|e| e.name() == "label")
                .unwrap_or(false)
        });
        if !has_aria && !linked && !wrapped {
            unlabeled_form_controls += 1;
        }
    }

    let mut label_name_mismatches = BTreeSet::new();
    for el in doc.select(&SEL_ARIA_BTN) {
        let aria = el
            .value()
            .attr("aria-label")
            .unwrap_or("")
            .trim()
            .to_lowercase();
        let raw_vis: String = el
            .text()
            .collect::<String>()
            .chars()
            .filter(|c| c.is_alphanumeric() || c.is_whitespace())
            .collect();
        let vis = RE_WS.replace_all(&raw_vis, " ").trim().to_lowercase();
        if vis.len() >= 2 && aria.len() >= 2 && !aria.contains(&vis) {
            label_name_mismatches.insert(format!("\"{vis}\" vs aria-label=\"{aria}\""));
        }
    }

    let inline_hex_colors: Vec<String> = RE_HEX_COLOR
        .find_iter(&inline_css)
        .map(|m| m.as_str().to_lowercase())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .take(60)
        .collect();

    let numeric_tokens: Vec<f64> = RE_FLOAT
        .find_iter(&visible_text)
        .filter_map(|m| m.as_str().parse::<f64>().ok())
        .filter(|&n| n > 10.0 && n < 500.0)
        .take(40)
        .collect();

    let has_soft_404_signal = page.path != "/"
        && config
            .homepage_soft_404_title
            .as_deref()
            .map(|ht| h1s.iter().any(|h| h == ht) || title.as_deref() == Some(ht))
            .unwrap_or(false);

    let tmpl_id = detect_template_id(&page.path);
    let now = Utc::now().to_rfc3339();
    let base_obs_id = format!("obs:{}", stable_hash(&format!("{}:{}:base", page.route_id, page.content_hash)));

    let mut contrib = GraphContribution {
        observations: vec![ObservationNode {
            id: base_obs_id,
            route_id: Some(page.route_id.clone()),
            source_type: page.source_type,
            observed_at: now.clone(),
            selector: None,
            content_hash: page.content_hash.clone(),
            excerpt: None,
            provenance: "beetle:base-html".to_string(),
            source_location: page.source_location.clone(),
        }],
        templates: vec![TemplateNode {
            id: tmpl_id.clone(),
            detection_method: "url+structural".to_string(),
            structural_signature: tmpl_id.clone(),
            route_ids: vec![page.route_id.clone()],
            confidence: 0.9,
        }],
        routes: vec![RouteNode {
            id: page.route_id.clone(),
            url: page.url.clone(),
            path: page.path.clone(),
            canonical_url,
            title,
            description,
            robots,
            h1s,
            template_id: tmpl_id,
            status_code: page.status_code,
            redirect_chain: page.redirect_chain.clone(),
            outgoing_links: outgoing_links.into_iter().collect(),
            incoming_links: Vec::new(),
            anchor_ids: seen_ids.into_iter().collect(),
            nav_signature: nav_sig.join("|"),
            footer_signature: footer_sig.join("|"),
            word_count,
            dom_node_count: doc.tree.nodes().count(),
            image_count,
            missing_image_alt_count,
            json_ld_blocks,
            json_ld_errors,
            content_hash: page.content_hash.clone(),
            source_type: page.source_type,
            source_location: page.source_location.clone(),
            numeric_tokens,
            text_flags: TextFlags {
                has_soft_404_signal,
                template_leaks,
                ssr_empty_states,
                broken_ordinals,
                currency_sign_bugs,
                grammar_bugs,
                unstyled_chrome,
                has_main_landmark,
                skipped_heading_levels: skipped_heading_levels.into_iter().take(5).collect(),
                unlabeled_form_controls,
                label_name_mismatches: label_name_mismatches.into_iter().take(5).collect(),
                inline_hex_colors,
                duplicate_html_ids: dup_ids.into_iter().take(10).collect(),
            },
        }],
        ..Default::default()
    };

    // Declarative zero-code fact extraction from beetle.toml!
    for rule in &config.declarative_facts {
        let entity_slug = if let Some(pat) = &rule.entity_from_path {
            Regex::new(pat)
                .ok()
                .and_then(|re| re.captures(&page.path))
                .and_then(|c| c.get(1))
                .map(|m| m.as_str().to_string())
        } else if let Some(esel) = &rule.entity_selector {
            Selector::parse(esel).ok().and_then(|sel| {
                doc.select(&sel).next().map(|el| {
                    el.text()
                        .collect::<String>()
                        .trim()
                        .to_lowercase()
                        .replace(' ', "-")
                })
            })
        } else {
            None
        };

        let Some(slug) = entity_slug else { continue };
        let Ok(val_sel) = Selector::parse(&rule.value_selector) else {
            continue;
        };
        let Some(val_el) = doc.select(&val_sel).next() else {
            continue;
        };
        let raw_val = val_el.text().collect::<String>().trim().to_string();
        if raw_val.is_empty() {
            continue;
        }

        let parsed_val = if matches!(rule.datatype.as_str(), "number" | "currency" | "percentage") {
            let cleaned = raw_val.replace(',', "");
            let Some(m) = RE_NUM.find(&cleaned) else {
                continue;
            };
            let Ok(num) = m.as_str().parse::<f64>() else {
                continue;
            };
            serde_json::json!(num)
        } else {
            serde_json::Value::String(raw_val.clone())
        };

        let entity_id = format!("{}:{slug}", rule.entity_type);
        let obs_id = format!(
            "obs:{}",
            stable_hash(&format!("{}:{}:{}:{}", page.route_id, entity_id, rule.predicate, raw_val))
        );

        contrib.observations.push(ObservationNode {
            id: obs_id.clone(),
            route_id: Some(page.route_id.clone()),
            source_type: page.source_type,
            observed_at: now.clone(),
            selector: Some(rule.value_selector.clone()),
            content_hash: page.content_hash.clone(),
            excerpt: Some(raw_val),
            provenance: "beetle:declarative-fact".to_string(),
            source_location: page.source_location.clone(),
        });
        contrib.entities.push(EntityNode {
            id: entity_id.clone(),
            entity_type: rule.entity_type.clone(),
            names: vec![slug],
            fact_ids: Vec::new(),
            relationship_ids: Vec::new(),
        });
        contrib.facts.push(FactNode {
            id: String::new(),
            entity_id,
            predicate: rule.predicate.clone(),
            value: parsed_val,
            datatype: rule.datatype.clone(),
            unit: rule.unit.clone(),
            scope: rule.scope.clone(),
            valid_from: None,
            valid_until: None,
            observation_ids: vec![obs_id],
        });
    }

    contrib
}
