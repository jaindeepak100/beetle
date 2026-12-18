use crate::config::{BeetleConfig, DeclarativeFactRule};
use crate::ingest::PagePayload;
use crate::ir::{
    normalize_route_path, stable_hash, EntityNode, FactNode, GraphContribution, ObservationNode,
    RouteNode, TemplateNode, TextFlags,
};
use chrono::Utc;
use once_cell::sync::Lazy;
use regex::Regex;
use scraper::{Html, Selector};
use std::collections::{BTreeMap, BTreeSet};

static SEL_TITLE: Lazy<Selector> = Lazy::new(|| Selector::parse("title").unwrap());
static SEL_META_DESC: Lazy<Selector> =
    Lazy::new(|| Selector::parse("meta[name=\"description\"]").unwrap());
static SEL_META_ROBOTS: Lazy<Selector> =
    Lazy::new(|| Selector::parse("meta[name=\"robots\"]").unwrap());
static SEL_OG_TITLE: Lazy<Selector> =
    Lazy::new(|| Selector::parse("meta[property=\"og:title\"]").unwrap());
static SEL_OG_IMAGE: Lazy<Selector> =
    Lazy::new(|| Selector::parse("meta[property=\"og:image\"]").unwrap());
static SEL_CANONICAL: Lazy<Selector> =
    Lazy::new(|| Selector::parse("link[rel=\"canonical\"]").unwrap());
static SEL_STYLESHEET: Lazy<Selector> = Lazy::new(|| {
    Selector::parse("link[rel=\"stylesheet\"], link[rel=\"preload\"][as=\"style\"]").unwrap()
});
static SEL_SCRIPT_SRC: Lazy<Selector> = Lazy::new(|| Selector::parse("script[src]").unwrap());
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
static SEL_SKELETON: Lazy<Selector> =
    Lazy::new(|| Selector::parse("body > header, body > nav, body > main, body > footer, main > section, main > article, main > aside, main > table, main > form").unwrap());

static SEL_TABLE: Lazy<Selector> = Lazy::new(|| Selector::parse("table").unwrap());
static SEL_THEAD_TH: Lazy<Selector> = Lazy::new(|| Selector::parse("thead th").unwrap());
static SEL_TBODY: Lazy<Selector> = Lazy::new(|| Selector::parse("tbody").unwrap());
static SEL_TR: Lazy<Selector> = Lazy::new(|| Selector::parse("tr").unwrap());
static SEL_TD: Lazy<Selector> = Lazy::new(|| Selector::parse("td").unwrap());
static RE_TAG_STRIP: Lazy<Regex> = Lazy::new(|| Regex::new(r"<[^>]+>").unwrap());
static RE_SCRIPT_STYLE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?is)<(?:script|style|noscript)[^>]*>.*?</(?:script|style|noscript)>").unwrap()
});
static RE_WS: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s+").unwrap());
static RE_EMPTY_COUNT: Lazy<Regex> =
    Lazy::new(|| Regex::new(r">\s+(?:items|results|products|entries|records)\s*<").unwrap());
static RE_MUSTACHE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\{\{\s*[a-zA-Z0-9_.]+\s*\}\}").unwrap());
static RE_NAN: Lazy<Regex> = Lazy::new(|| Regex::new(r">\s*NaN\s*<").unwrap());
static RE_UNDEF: Lazy<Regex> = Lazy::new(|| Regex::new(r">\s*undefined\s*<").unwrap());
static RE_NULL: Lazy<Regex> = Lazy::new(|| Regex::new(r">\s*null\s*<").unwrap());
static RE_BROKEN_STYLE: Lazy<Regex> = Lazy::new(|| Regex::new(r#"style=\\""#).unwrap());
static RE_BROKEN_ORDINAL: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"\b\d*(?:11st|12nd|13rd|[04-9](?:st|nd|rd)|[02-9](?:1th|2th|3th))\b").unwrap()
});
static RE_CURRENCY_SIGN: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?:₹|\$|€|£)-\d+(?:\.\d+)?").unwrap());
static RE_GRAMMAR: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\b1\s+(?:items|products|results|reviews|entries|posts|records|pages|files|errors|warnings|users|events)\b").unwrap()
});
static RE_PLACEHOLDER_COPY: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\b(?:lorem\s+ipsum|dolor\s+sit\s+amet|todo:|fixme:|coming\s+soon|your-domain\.com|your-email@example\.com|hello@example\.com|john\s+doe)\b").unwrap()
});
static RE_ZERO_CURRENCY: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?:[\$€£₹])\s*0\.00(?:\s*(?:M|K|B|bn|mn)\b)?").unwrap()
});
static RE_TOFU_ICON: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"class="[^"]*icon[^"]*"[^>]*>\s*([✦⌁⚖⚑⌂⇄▣◈❖⌘⌥⇧])\s*<"#).unwrap()
});
static RE_HEX_COLOR: Lazy<Regex> = Lazy::new(|| Regex::new(r"#[0-9a-fA-F]{6}\b").unwrap());
static RE_FLOAT: Lazy<Regex> = Lazy::new(|| Regex::new(r"\b\d+\.\d{1,2}\b").unwrap());
static RE_NUM: Lazy<Regex> = Lazy::new(|| Regex::new(r"-?\d+(?:\.\d+)?").unwrap());

/// Precompiled declarative fact extraction rule (compiled once before Rayon `par_iter`).
pub struct CompiledDeclarativeRule {
    pub rule: DeclarativeFactRule,
    pub path_regex: Option<Regex>,
    pub entity_selector: Option<Selector>,
    pub value_selector: Option<Selector>,
}

pub fn compile_declarative_rules(config: &BeetleConfig) -> Vec<CompiledDeclarativeRule> {
    config
        .declarative_facts
        .iter()
        .map(|rule| CompiledDeclarativeRule {
            path_regex: rule
                .entity_from_path
                .as_deref()
                .and_then(|p| Regex::new(p).ok()),
            entity_selector: rule
                .entity_selector
                .as_deref()
                .and_then(|s| Selector::parse(s).ok()),
            value_selector: Selector::parse(&rule.value_selector).ok(),
            rule: rule.clone(),
        })
        .collect()
}

/// True URL-pattern + DOM structural skeleton template clustering.
/// Preserves multi-level route depth (e.g. `/docs/api/:slug` vs `/docs/:slug`)
/// and records a deterministic DOM landmark skeleton hash.
fn detect_template(path: &str, doc: &Html) -> (String, String) {
    let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let url_pattern = match segs.len() {
        0 => "tmpl:home".to_string(),
        1 => format!("tmpl:{}", segs[0]),
        2 => format!("tmpl:{}/:slug", segs[0]),
        3 => format!("tmpl:{}/{}/:slug", segs[0], segs[1]),
        _ => format!("tmpl:{}/{}/:depth{}", segs[0], segs[1], segs.len()),
    };

    let skeleton_tags: Vec<&str> = doc
        .select(&SEL_SKELETON)
        .take(24)
        .map(|el| el.value().name())
        .collect();
    let skeleton_raw = if skeleton_tags.is_empty() {
        "minimal".to_string()
    } else {
        skeleton_tags.join(">")
    };
    let structural_signature = format!("{}#{}", url_pattern, &stable_hash(&skeleton_raw)[..8]);
    (url_pattern, structural_signature)
}

fn slugify(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_dash = false;
    for ch in input.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    out.trim_end_matches('-').to_string()
}

fn json_str(val: &serde_json::Value, key: &str) -> Option<String> {
    val.get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn json_num(val: &serde_json::Value, key: &str) -> Option<f64> {
    let v = val.get(key)?;
    if let Some(n) = v.as_f64() {
        return Some(n);
    }
    if let Some(s) = v.as_str() {
        let cleaned = s.replace(',', "");
        return cleaned.trim().parse::<f64>().ok();
    }
    None
}

fn json_types(block: &serde_json::Value) -> Vec<String> {
    match block.get("@type") {
        Some(serde_json::Value::String(s)) => vec![s.clone()],
        Some(serde_json::Value::Array(arr)) => arr
            .iter()
            .filter_map(|v| v.as_str().map(|s| s.to_string()))
            .collect(),
        _ => Vec::new(),
    }
}

fn normalize_schema_id(raw: &str) -> String {
    if let Ok(u) = url::Url::parse(raw) {
        let mut combined = u.path().trim_matches('/').to_string();
        if let Some(frag) = u.fragment() {
            if !frag.is_empty() {
                if !combined.is_empty() {
                    combined.push('-');
                }
                combined.push_str(frag);
            }
        }
        if !combined.is_empty() {
            return slugify(&combined);
        }
    }
    slugify(raw)
}

fn extract_area_served(val: &serde_json::Value) -> Option<String> {
    let area = val.get("areaServed")?;
    if let Some(s) = area.as_str() {
        let trimmed = s.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    if let Some(name) = json_str(area, "name") {
        return Some(name);
    }
    if let Some(arr) = area.as_array() {
        if let Some(first) = arr.first() {
            return first
                .as_str()
                .map(|s| s.trim().to_string())
                .or_else(|| json_str(first, "name"));
        }
    }
    None
}

/// Zero-config SiteGraph auto-hydration from standard Schema.org JSON-LD blocks.
/// Emits Entity, Fact, and Observation nodes automatically so Day-1 scans index entities and catch
/// cross-route contradictions without requiring manual `[[declarative_facts]]` selectors.
///
/// Identity precedence:
/// - Product: `gtin*` -> `sku` -> `@id` -> `slugify(name)`
/// - Other types: `@id` -> `slugify(name/headline)`
///
/// Scope & temporal extraction:
/// - `scope["lang"]` from `inLanguage` (or `<html lang>`)
/// - `scope["area"]` from `areaServed` / `offers.areaServed`
/// - `valid_until` from `offers.priceValidUntil`
fn hydrate_json_ld_facts(
    blocks: &[serde_json::Value],
    page: &PagePayload,
    now: &str,
    contrib: &mut GraphContribution,
) {
    let mut push_fact = |entity_type: &str,
                         slug: &str,
                         display_name: &str,
                         predicate: &str,
                         value: serde_json::Value,
                         datatype: &str,
                         unit: Option<String>,
                         scope: BTreeMap<String, String>,
                         valid_until: Option<String>| {
        if slug.is_empty() {
            return;
        }
        let entity_id = format!("{entity_type}:{slug}");
        let obs_id = format!(
            "obs:{}",
            stable_hash(&format!(
                "{}:{}:{}:{}",
                page.route_id, entity_id, predicate, value
            ))
        );
        contrib.observations.push(ObservationNode {
            id: obs_id.clone(),
            route_id: Some(page.route_id.clone()),
            source_type: page.source_type,
            observed_at: now.to_string(),
            selector: Some("script[type=\"application/ld+json\"]".to_string()),
            content_hash: page.content_hash.clone(),
            excerpt: Some(format!("{predicate}={value}")),
            provenance: "beetle:json-ld-auto".to_string(),
            source_location: page.source_location.clone(),
        });
        contrib.entities.push(EntityNode {
            id: entity_id.clone(),
            entity_type: entity_type.to_string(),
            names: if display_name.is_empty() {
                vec![slug.to_string()]
            } else {
                vec![display_name.to_string()]
            },
            fact_ids: Vec::new(),
            relationship_ids: Vec::new(),
        });
        contrib.facts.push(FactNode {
            id: String::new(),
            entity_id,
            predicate: predicate.to_string(),
            value,
            datatype: datatype.to_string(),
            unit,
            scope,
            valid_from: None,
            valid_until,
            observation_ids: vec![obs_id],
        });
    };

    for block in blocks {
        let types = json_types(block);
        if types.is_empty() {
            continue;
        }

        let mut base_scope = BTreeMap::new();
        if let Some(lang) = json_str(block, "inLanguage") {
            base_scope.insert("lang".to_string(), lang.to_ascii_lowercase());
        }
        if let Some(area) = extract_area_served(block) {
            base_scope.insert("area".to_string(), area.to_ascii_lowercase());
        }

        // Product (gtin* -> sku -> @id -> name; extracts ALL offers, priceValidUntil & areaServed)
        if types.iter().any(|t| t == "Product") {
            let name = json_str(block, "name").unwrap_or_default();
            let slug = json_str(block, "gtin")
                .or_else(|| json_str(block, "gtin13"))
                .or_else(|| json_str(block, "gtin14"))
                .or_else(|| json_str(block, "gtin12"))
                .or_else(|| json_str(block, "gtin8"))
                .or_else(|| json_str(block, "sku"))
                .map(|k| slugify(&k))
                .or_else(|| json_str(block, "@id").map(|id| normalize_schema_id(&id)))
                .unwrap_or_else(|| slugify(&name));

            if let Some(offers) = block.get("offers") {
                let offer_list: Vec<&serde_json::Value> = if let Some(arr) = offers.as_array() {
                    arr.iter().collect()
                } else {
                    vec![offers]
                };
                for first_offer in offer_list {
                    let mut offer_scope = base_scope.clone();
                    if let Some(area) = extract_area_served(first_offer) {
                        offer_scope.insert("area".to_string(), area.to_ascii_lowercase());
                    }
                    let valid_until = json_str(first_offer, "priceValidUntil");
                    if let Some(price) = json_num(first_offer, "price") {
                        let currency = json_str(first_offer, "priceCurrency");
                        push_fact(
                            "product",
                            &slug,
                            &name,
                            "price",
                            serde_json::json!(price),
                            "currency",
                            currency,
                            offer_scope.clone(),
                            valid_until.clone(),
                        );
                    }
                    if let Some(avail) = json_str(first_offer, "availability") {
                        let clean_avail = avail.rsplit('/').next().unwrap_or(&avail).to_string();
                        push_fact(
                            "product",
                            &slug,
                            &name,
                            "availability",
                            serde_json::Value::String(clean_avail),
                            "string",
                            None,
                            offer_scope,
                            valid_until,
                        );
                    }
                }
            }
            if let Some(rating) = block.get("aggregateRating") {
                if let Some(rv) = json_num(rating, "ratingValue") {
                    push_fact(
                        "product",
                        &slug,
                        &name,
                        "rating_value",
                        serde_json::json!(rv),
                        "number",
                        None,
                        base_scope.clone(),
                        None,
                    );
                }
                if let Some(rc) = json_num(rating, "reviewCount") {
                    push_fact(
                        "product",
                        &slug,
                        &name,
                        "review_count",
                        serde_json::json!(rc),
                        "number",
                        None,
                        base_scope.clone(),
                        None,
                    );
                }
            }
        }

        // Event / SportsEvent (@id -> name)
        if types.iter().any(|t| t == "Event" || t == "SportsEvent") {
            let name = json_str(block, "name").unwrap_or_default();
            let slug = json_str(block, "@id")
                .map(|id| normalize_schema_id(&id))
                .unwrap_or_else(|| slugify(&name));
            if let Some(start) = json_str(block, "startDate") {
                push_fact(
                    "event",
                    &slug,
                    &name,
                    "start_date",
                    serde_json::Value::String(start),
                    "string",
                    None,
                    base_scope.clone(),
                    None,
                );
            }
            if let Some(loc_name) = block
                .get("location")
                .and_then(|l| json_str(l, "name").or_else(|| l.as_str().map(|s| s.to_string())))
            {
                push_fact(
                    "event",
                    &slug,
                    &name,
                    "location",
                    serde_json::Value::String(loc_name),
                    "string",
                    None,
                    base_scope.clone(),
                    None,
                );
            }
        }

        // Organization (@id -> name)
        if types.iter().any(|t| t == "Organization") {
            let name = json_str(block, "name").unwrap_or_default();
            let slug = json_str(block, "@id")
                .map(|id| normalize_schema_id(&id))
                .unwrap_or_else(|| slugify(&name));
            if let Some(url_val) = json_str(block, "url") {
                push_fact(
                    "organization",
                    &slug,
                    &name,
                    "url",
                    serde_json::Value::String(url_val.trim_end_matches('/').to_string()),
                    "string",
                    None,
                    base_scope.clone(),
                    None,
                );
            }
        }

        // Article / NewsArticle / BlogPosting (@id -> headline/name)
        if types
            .iter()
            .any(|t| matches!(t.as_str(), "Article" | "NewsArticle" | "BlogPosting"))
        {
            let headline = json_str(block, "headline")
                .or_else(|| json_str(block, "name"))
                .unwrap_or_default();
            let slug = json_str(block, "@id")
                .map(|id| normalize_schema_id(&id))
                .unwrap_or_else(|| slugify(&headline));
            if let Some(dp) = json_str(block, "datePublished") {
                push_fact(
                    "article",
                    &slug,
                    &headline,
                    "date_published",
                    serde_json::Value::String(dp),
                    "string",
                    None,
                    base_scope.clone(),
                    None,
                );
            }
            if let Some(author_name) = block
                .get("author")
                .and_then(|a| json_str(a, "name").or_else(|| a.as_str().map(|s| s.to_string())))
            {
                push_fact(
                    "article",
                    &slug,
                    &headline,
                    "author",
                    serde_json::Value::String(author_name),
                    "string",
                    None,
                    base_scope.clone(),
                    None,
                );
            }
        }

        // Person (@id -> name)
        if types.iter().any(|t| t == "Person") {
            let name = json_str(block, "name").unwrap_or_default();
            let slug = json_str(block, "@id")
                .map(|id| normalize_schema_id(&id))
                .unwrap_or_else(|| slugify(&name));
            if let Some(role) = json_str(block, "jobTitle") {
                push_fact(
                    "person",
                    &slug,
                    &name,
                    "job_title",
                    serde_json::Value::String(role),
                    "string",
                    None,
                    base_scope.clone(),
                    None,
                );
            }
        }
    }
}

/// Convenience wrapper for single-page extraction (compiles rules on the fly).
pub fn extract_page(page: &PagePayload, config: &BeetleConfig) -> GraphContribution {
    let compiled = compile_declarative_rules(config);
    extract_page_compiled(page, config, &compiled)
}

/// Streaming single-page DOM extractor using precompiled declarative rules:
/// Parses one HTML document, extracts all structural, SEO, GSC, a11y, link, asset,
/// JSON-LD auto-hydrated facts, and declarative facts, then immediately drops the DOM.
pub fn extract_page_compiled(
    page: &PagePayload,
    config: &BeetleConfig,
    compiled_rules: &[CompiledDeclarativeRule],
) -> GraphContribution {
    let doc = Html::parse_document(&page.html);
    let base_parsed = url::Url::parse(&config.base_url).ok();
    let is_dir_index = page
        .source_location
        .as_ref()
        .and_then(|s| s.file.as_deref())
        .map(|f| f.ends_with("index.html"))
        .unwrap_or(false);
    let page_url_for_join = if is_dir_index && !page.url.ends_with('/') {
        format!("{}/", page.url)
    } else {
        page.url.clone()
    };
    let page_parsed = url::Url::parse(&page_url_for_join).ok();

    let title = doc
        .select(&SEL_TITLE)
        .next()
        .map(|el| {
            RE_WS
                .replace_all(&el.text().collect::<String>(), " ")
                .trim()
                .to_string()
        })
        .filter(|s| !s.is_empty());

    let description = doc
        .select(&SEL_META_DESC)
        .next()
        .and_then(|el| el.value().attr("content"))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let meta_robots = doc
        .select(&SEL_META_ROBOTS)
        .next()
        .and_then(|el| el.value().attr("content"))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let header_robots = page
        .response_headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("x-robots-tag"))
        .map(|(_, v)| v.trim().to_string())
        .filter(|s| !s.is_empty());
    let robots = match (meta_robots, header_robots) {
        (Some(m), Some(h)) => Some(format!("{m}, {h}")),
        (Some(m), None) => Some(m),
        (None, Some(h)) => Some(h),
        (None, None) => None,
    };

    let og_title = doc
        .select(&SEL_OG_TITLE)
        .next()
        .and_then(|el| el.value().attr("content"))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let og_image = doc
        .select(&SEL_OG_IMAGE)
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
        .map(|el| {
            RE_WS
                .replace_all(&el.text().collect::<String>(), " ")
                .trim()
                .to_string()
        })
        .filter(|s| !s.is_empty())
        .collect();

    // Outgoing internal links + #fragment anchors + LLM placeholder href breadcrumbs
    let mut outgoing_links = BTreeSet::new();
    let mut outgoing_anchors = BTreeSet::new();
    let mut outgoing_link_texts: Vec<(String, String)> = Vec::new();
    let mut seen_link_texts: BTreeSet<(String, String)> = BTreeSet::new();
    let mut placeholder_hrefs_set = BTreeSet::new();
    let base_is_local = config.base_url.contains("://localhost")
        || config.base_url.contains("://127.0.0.1");
    for el in doc.select(&SEL_A) {
        if let Some(href) = el.value().attr("href") {
            let h = href.trim();
            let h_lower = h.to_ascii_lowercase();
            let label = el.text().collect::<String>().trim().to_string();
            if h.is_empty()
                || h == "#"
                || h_lower.starts_with("javascript:void")
                || h_lower == "javascript:;"
                || (!base_is_local
                    && (h_lower.starts_with("http://localhost")
                        || h_lower.starts_with("https://localhost")
                        || h_lower.starts_with("http://127.0.0.1")))
            {
                let snippet = if label.is_empty() {
                    format!("href=\"{h}\"")
                } else {
                    let short_lbl: String = label.chars().take(28).collect();
                    format!("href=\"{h}\" ({short_lbl})")
                };
                placeholder_hrefs_set.insert(snippet);
            }
            if h.is_empty()
                || h.starts_with("mailto:")
                || h.starts_with("tel:")
                || h.starts_with("javascript:")
            {
                continue;
            }
            if let Some(frag) = h.strip_prefix('#') {
                if !frag.is_empty() {
                    outgoing_anchors.insert((page.path.clone(), frag.to_string()));
                }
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
                        let target_path =
                            normalize_route_path(resolved.path(), &config.base_url);
                        outgoing_links.insert(p);
                        let atxt: String = el
                            .text()
                            .collect::<Vec<_>>()
                            .join(" ")
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ");
                        if atxt.len() >= 15 && atxt.len() <= 240 {
                            let pair = (target_path.clone(), atxt);
                            if seen_link_texts.insert(pair.clone()) {
                                outgoing_link_texts.push(pair);
                            }
                        }
                        if let Some(frag) = resolved.fragment() {
                            if !frag.is_empty() {
                                outgoing_anchors.insert((target_path, frag.to_string()));
                            }
                        }
                    }
                }
            }
        }
    }

    // Local static asset paths (<img src>, <link rel="stylesheet" href>, <script src>)
    let mut local_assets = BTreeSet::new();
    let mut versioned_assets = BTreeSet::new();
    let mut record_local_asset = |raw: &str| {
        let trimmed = raw.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("data:")
            || trimmed.starts_with("blob:")
            || trimmed.starts_with("javascript:")
        {
            return;
        }
        if let (Some(base_u), Some(page_u)) = (&base_parsed, &page_parsed) {
            if let Ok(resolved) = page_u.join(trimmed) {
                if resolved.origin() == base_u.origin() {
                    let p = resolved.path().to_string();
                    if !p.is_empty() && p != "/" {
                        if let Some(q) = resolved.query() {
                            if !q.is_empty() {
                                versioned_assets.insert(format!("{p}?{q}"));
                            }
                        }
                        local_assets.insert(p);
                    }
                }
            }
        }
    };

    for el in doc.select(&SEL_STYLESHEET) {
        if let Some(href) = el.value().attr("href") {
            record_local_asset(href);
        }
    }
    for el in doc.select(&SEL_SCRIPT_SRC) {
        if let Some(src) = el.value().attr("src") {
            record_local_asset(src);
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

    // Unstyled shared chrome check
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
            let has_header_or_nav_rule =
                inline_css.contains("header") || inline_css.contains("nav");
            let has_class_rule = classes.iter().any(|c| {
                let escaped = c.replace(':', "\\:").replace('/', "\\/");
                inline_css.contains(&format!(".{c}")) || inline_css.contains(&format!(".{escaped}"))
            });
            if !classes.is_empty() && !has_header_or_nav_rule && !has_class_rule {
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
        if let Some(src) = img.value().attr("src") {
            record_local_asset(src);
        }
        let alt = img.value().attr("alt").unwrap_or("").trim();
        if alt.is_empty() {
            missing_image_alt_count += 1;
        }
    }
    if let Some(ref og) = og_image {
        record_local_asset(og);
    }

    // Empty SSR tables (<thead> with >=2 columns and empty <tbody>) & duplicate numeric rows
    let mut empty_ssr_tables = 0usize;
    let mut duplicate_table_rows = Vec::new();
    for tbl in doc.select(&SEL_TABLE) {
        let th_count = tbl.select(&SEL_THEAD_TH).count();
        if th_count < 2 {
            continue;
        }
        if let Some(tb) = tbl.select(&SEL_TBODY).next() {
            let rows: Vec<_> = tb.select(&SEL_TR).collect();
            if rows.is_empty() {
                empty_ssr_tables += 1;
            } else {
                let mut seen_sigs: BTreeMap<Vec<String>, String> = BTreeMap::new();
                for tr in rows {
                    let cells: Vec<String> = tr
                        .select(&SEL_TD)
                        .map(|td| RE_WS.replace_all(&td.text().collect::<String>(), " ").trim().to_string())
                        .collect();
                    if cells.len() >= 4 {
                        let label = cells[0].clone();
                        // Retain cell boundaries even when values contain delimiters.
                        let signature = &cells[1..];
                        let non_zero_nums = cells[1..]
                            .iter()
                            .filter(|c| c.chars().any(|ch| ch.is_ascii_digit() && ch != '0'))
                            .count();
                        if non_zero_nums >= 3 {
                            if let Some(prev_label) = seen_sigs.get(signature) {
                                if prev_label != &label && duplicate_table_rows.len() < 4 {
                                    duplicate_table_rows.push(format!("{prev_label} and {label}"));
                                }
                            } else {
                                seen_sigs.insert(signature.to_vec(), label);
                            }
                        }
                    }
                }
            }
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
    let body_hash = stable_hash(&visible_text);
    let word_count = visible_text.split_whitespace().count();

    // Adjacent repeated word / 2-word phrase typos inside prose blocks (avoids false positives across adjacent <td>/<span> cells)
    let mut duplicate_word_phrases_set = BTreeSet::new();
    static SEL_PROSE_DUP: std::sync::OnceLock<Selector> = std::sync::OnceLock::new();
    let sel_prose = SEL_PROSE_DUP.get_or_init(|| {
        Selector::parse("p, li, h1, h2, h3, h4, figcaption").expect("valid prose selector")
    });
    for el in doc.select(sel_prose) {
        let block_txt: String = el.text().collect::<Vec<_>>().join(" ");
        let words: Vec<&str> = block_txt.split_whitespace().collect();
        for i in 0..words.len() {
            let w1 = words[i].trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
            if w1.len() >= 3 && i + 1 < words.len() {
                let w2 = words[i + 1].trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
                if w1 == w2 && w1.chars().all(|c| c.is_alphabetic()) {
                    duplicate_word_phrases_set.insert(format!("{w1} {w2}"));
                }
            }
            if i + 3 < words.len() {
                let a = words[i].to_lowercase();
                let b = words[i + 1].to_lowercase();
                let c = words[i + 2].to_lowercase();
                let d = words[i + 3].to_lowercase();
                if a.len() >= 3
                    && b.len() >= 3
                    && a == c
                    && b == d
                    && a.chars().all(|ch| ch.is_alphabetic())
                    && b.chars().all(|ch| ch.is_alphabetic())
                {
                    duplicate_word_phrases_set.insert(format!("{a} {b} {c} {d}"));
                }
            }
        }
    }
    let duplicate_word_phrases: Vec<String> = duplicate_word_phrases_set.into_iter().take(5).collect();

    // Template leaks (scanned on script/style-stripped body HTML so RSC/SPA JSON payloads never false-positive!)
    let mut template_leaks = Vec::new();
    if RE_EMPTY_COUNT.is_match(&no_scripts) {
        template_leaks.push("empty-count-cell".to_string());
    }
    if RE_MUSTACHE.is_match(&no_scripts) {
        template_leaks.push("uncompiled-mustache".to_string());
    }
    if RE_NAN.is_match(&no_scripts) {
        template_leaks.push("raw-nan-token".to_string());
    }
    if RE_UNDEF.is_match(&no_scripts) {
        template_leaks.push("raw-undefined-token".to_string());
    }
    if RE_NULL.is_match(&no_scripts) {
        template_leaks.push("raw-null-token".to_string());
    }
    if RE_BROKEN_STYLE.is_match(&no_scripts) {
        template_leaks.push("broken-style-attr".to_string());
    }

    let placeholder_hrefs: Vec<String> = placeholder_hrefs_set.into_iter().take(8).collect();
    let placeholder_content: Vec<String> = RE_PLACEHOLDER_COPY
        .find_iter(&visible_text)
        .map(|m| m.as_str().to_string())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .take(5)
        .collect();
    let html_lower_theme = page.html.to_lowercase();
    let has_theme_toggle = html_lower_theme.contains("data-theme")
        || html_lower_theme.contains("theme-toggle")
        || html_lower_theme.contains("toggletheme")
        || html_lower_theme.contains("themetoggle");

    let extract_landmark_class = |tag: &str| -> Option<String> {
        let needle = format!("<{tag}");
        let start = html_lower_theme.find(&needle)?;
        let rest = &page.html[start..];
        let end = rest.find('>')?;
        let open_tag = &rest[..end];
        let open_low = open_tag.to_lowercase();
        if let Some(cpos) = open_low.find("class=") {
            let after = &open_tag[cpos + 6..];
            let quote = after.chars().next()?;
            if quote == '"' || quote == '\'' {
                let inner = &after[1..];
                if let Some(cend) = inner.find(quote) {
                    let cls = inner[..cend].split_whitespace().next().unwrap_or("").trim().to_lowercase();
                    if !cls.is_empty() {
                        return Some(cls);
                    }
                }
            }
        }
        Some(format!("<{tag}:bare>"))
    };
    let header_class_sig = extract_landmark_class("header");
    let footer_class_sig = extract_landmark_class("footer");
    let unicode_tofu_icons: Vec<String> = RE_TOFU_ICON
        .captures_iter(&page.html)
        .filter_map(|c| c.get(1).map(|m| m.as_str().to_string()))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .take(10)
        .collect();

    let zero_currency_leaks: Vec<String> = RE_ZERO_CURRENCY
        .find_iter(&visible_text)
        .map(|m| m.as_str().to_string())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .take(5)
        .collect();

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

    // Domain-agnostic decimal metric tokens for sibling-template entropy checks
    // (excludes 0.0 and calendar years 1900..=2100 without domain-specific upper/lower caps).
    let numeric_tokens: Vec<f64> = RE_FLOAT
        .find_iter(&visible_text)
        .filter_map(|m| m.as_str().parse::<f64>().ok())
        .filter(|&n| n.is_finite() && n.abs() > 0.0 && !(1900.0..=2100.0).contains(&n))
        .take(40)
        .collect();

    let has_soft_404_signal = page.path != "/"
        && config
            .homepage_soft_404_title
            .as_deref()
            .map(|ht| h1s.iter().any(|h| h == ht) || title.as_deref() == Some(ht))
            .unwrap_or(false);

    let (tmpl_id, structural_signature) = detect_template(&page.path, &doc);
    let now = Utc::now().to_rfc3339();
    let base_obs_id = format!(
        "obs:{}",
        stable_hash(&format!("{}:{}:base", page.route_id, page.content_hash))
    );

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
            detection_method: "url+dom-skeleton".to_string(),
            structural_signature,
            route_ids: vec![page.route_id.clone()],
            confidence: 0.92,
        }],
        routes: vec![RouteNode {
            id: page.route_id.clone(),
            url: page.url.clone(),
            path: page.path.clone(),
            canonical_url,
            title,
            description,
            robots,
            og_title,
            og_image,
            response_headers: page.response_headers.clone(),
            h1s,
            template_id: tmpl_id,
            status_code: page.status_code,
            redirect_chain: page.redirect_chain.clone(),
            outgoing_links: outgoing_links.into_iter().collect(),
            incoming_links: Vec::new(),
            anchor_ids: seen_ids.into_iter().collect(),
            outgoing_anchors: outgoing_anchors.into_iter().collect(),
            outgoing_link_texts,
            currency_numbers: {
                static PAGE_CURR_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
                let re = PAGE_CURR_RE.get_or_init(|| {
                    regex::Regex::new(r"(?:₹|\$|£|A\$)\s*(\d+(?:\.\d+)?)").expect("valid currency regex")
                });
                let mut nums = Vec::new();
                for cap in re.captures_iter(&visible_text) {
                    if let Ok(v) = cap[1].parse::<f64>() {
                        nums.push(v);
                    }
                }
                nums
            },
            local_assets: local_assets.into_iter().collect(),
            versioned_assets: versioned_assets.into_iter().collect(),
            nav_signature: nav_sig.join("|"),
            footer_signature: footer_sig.join("|"),
            word_count,
            dom_node_count: doc.tree.nodes().count(),
            image_count,
            missing_image_alt_count,
            json_ld_blocks: json_ld_blocks.clone(),
            json_ld_errors,
            content_hash: page.content_hash.clone(),
            body_hash,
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
                placeholder_hrefs,
                placeholder_content,
                empty_ssr_tables,
                duplicate_table_rows,
                duplicate_word_phrases,
                zero_currency_leaks,
                has_theme_toggle,
                unicode_tofu_icons,
                header_class_sig,
                footer_class_sig,
            },
        }],
        ..Default::default()
    };

    // Zero-config SiteGraph auto-hydration from JSON-LD
    if !json_ld_blocks.is_empty() {
        hydrate_json_ld_facts(&json_ld_blocks, page, &now, &mut contrib);
    }

    // Precompiled declarative zero-code fact extraction from beetle.toml
    for compiled in compiled_rules {
        let rule = &compiled.rule;
        let entity_slug = if let Some(re) = &compiled.path_regex {
            re.captures(&page.path)
                .and_then(|c| c.get(1))
                .map(|m| m.as_str().to_string())
        } else if let Some(sel) = &compiled.entity_selector {
            doc.select(sel).next().map(|el| {
                slugify(&el.text().collect::<String>())
            })
        } else {
            None
        };

        let Some(slug) = entity_slug else { continue };
        if slug.is_empty() {
            continue;
        }
        let Some(val_sel) = &compiled.value_selector else {
            continue;
        };
        let Some(val_el) = doc.select(val_sel).next() else {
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
            stable_hash(&format!(
                "{}:{}:{}:{}",
                page.route_id, entity_id, rule.predicate, raw_val
            ))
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
