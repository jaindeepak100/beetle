use crate::ir::{create_finding, DetectionMethod, Evidence, Finding, Severity, SiteGraph};
use serde_json::Value;
use std::collections::BTreeMap;

fn has_non_empty(obj: &serde_json::Map<String, Value>, key: &str) -> bool {
    match obj.get(key) {
        None | Some(Value::Null) => false,
        Some(Value::String(s)) => !s.trim().is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(m)) => !m.is_empty(),
        _ => true,
    }
}

fn schema_types(obj: &serde_json::Map<String, Value>) -> Vec<String> {
    match obj.get("@type") {
        Some(Value::String(s)) => vec![s.clone()],
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|v| v.as_str().map(|s| s.to_string()))
            .collect(),
        _ => Vec::new(),
    }
}

pub fn check(graph: &SiteGraph) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut unnamed_entities: BTreeMap<String, (String, String, Vec<String>)> = BTreeMap::new();

    for route in graph.routes.values() {
        for err in &route.json_ld_errors {
            findings.push(create_finding(
                "invalid_json_ld",
                Severity::P0,
                DetectionMethod::Deterministic,
                &format!("{}::jsonld-parse", route.id),
                format!("Invalid JSON-LD syntax on {}", route.path),
                format!("Failed to parse <script type=\"application/ld+json\">: {err}"),
                vec![Evidence {
                    route: Some(route.path.clone()),
                    selector: Some("script[type='application/ld+json']".to_string()),
                    excerpt: Some(err.clone()),
                    observed_value: None,
                    source_type: Some(route.source_type),
                    source_location: route.source_location.clone(),
                    observation_id: None,
                }],
                vec![route.path.clone()],
                vec![],
                vec![route.template_id.clone()],
                Some("Fix JSON syntax inside the JSON-LD script block.".to_string()),
                "beetle:gsc-schema",
            ));
        }

        for (idx, block) in route.json_ld_blocks.iter().enumerate() {
            let Some(obj) = block.as_object() else { continue };
            for stype in schema_types(obj) {
                if matches!(stype.as_str(), "Organization" | "WebSite" | "WebApplication") {
                    if let Some(name) = obj.get("name").and_then(|v| v.as_str()) {
                        let clean = name.trim();
                        if !clean.is_empty() && !has_non_empty(obj, "@id") {
                            let key = format!("{stype}::{}", clean.to_lowercase());
                            let entry = unnamed_entities
                                .entry(key)
                                .or_insert_with(|| (stype.clone(), clean.to_string(), Vec::new()));
                            if !entry.2.contains(&route.path) {
                                entry.2.push(route.path.clone());
                            }
                        }
                    }
                }

                let mut missing_crit: Vec<&str> = Vec::new();
                let mut missing_warn: Vec<&str> = Vec::new();

                match stype.as_str() {
                    "Event" | "SportsEvent" => {
                        for k in ["name", "startDate", "location"] {
                            if !has_non_empty(obj, k) {
                                missing_crit.push(k);
                            }
                        }
                        for k in ["endDate", "eventStatus", "image", "performer"] {
                            if !has_non_empty(obj, k) {
                                missing_warn.push(k);
                            }
                        }
                    }
                    "Dataset" => {
                        if !has_non_empty(obj, "name") {
                            missing_crit.push("name");
                        }
                        let desc_len = obj
                            .get("description")
                            .and_then(|v| v.as_str())
                            .map(|s| s.trim().len())
                            .unwrap_or(0);
                        if desc_len < 50 {
                            missing_crit.push("description (>=50 chars)");
                        }
                        for k in ["url", "creator", "license"] {
                            if !has_non_empty(obj, k) {
                                missing_warn.push(k);
                            }
                        }
                    }
                    "Article" | "NewsArticle" | "BlogPosting" => {
                        for k in ["headline", "author", "datePublished"] {
                            if !has_non_empty(obj, k) {
                                missing_crit.push(k);
                            }
                        }
                        for k in ["dateModified", "image", "publisher"] {
                            if !has_non_empty(obj, k) {
                                missing_warn.push(k);
                            }
                        }
                    }
                    "Product" => {
                        if !has_non_empty(obj, "name") {
                            missing_crit.push("name");
                        }
                        if !has_non_empty(obj, "offers")
                            && !has_non_empty(obj, "review")
                            && !has_non_empty(obj, "aggregateRating")
                        {
                            missing_crit.push("offers|review|aggregateRating");
                        }
                        for k in ["image", "description"] {
                            if !has_non_empty(obj, k) {
                                missing_warn.push(k);
                            }
                        }
                    }
                    "VideoObject" => {
                        for k in ["name", "description", "thumbnailUrl", "uploadDate"] {
                            if !has_non_empty(obj, k) {
                                missing_crit.push(k);
                            }
                        }
                    }
                    "BreadcrumbList" => {
                        if !has_non_empty(obj, "itemListElement") {
                            missing_crit.push("itemListElement");
                        }
                    }
                    "FAQPage" => {
                        if !has_non_empty(obj, "mainEntity") {
                            missing_crit.push("mainEntity");
                        }
                    }
                    "Recipe" => {
                        for k in ["name", "image"] {
                            if !has_non_empty(obj, k) {
                                missing_crit.push(k);
                            }
                        }
                    }
                    _ => {}
                }

                if !missing_crit.is_empty() {
                    findings.push(create_finding(
                        "gsc_rich_result_critical",
                        Severity::P0,
                        DetectionMethod::Deterministic,
                        &format!("{}::{stype}::{idx}", route.id),
                        format!(
                            "GSC critical {stype} fields missing on {}: {}",
                            route.path,
                            missing_crit.join(", ")
                        ),
                        format!(
                            "Google Search Console will reject this {stype} rich result due to missing required properties: {}.",
                            missing_crit.join(", ")
                        ),
                        vec![Evidence {
                            route: Some(route.path.clone()),
                            selector: Some("script[type='application/ld+json']".to_string()),
                            excerpt: None,
                            observed_value: Some(serde_json::json!(missing_crit)),
                            source_type: Some(route.source_type),
                            source_location: route.source_location.clone(),
                            observation_id: None,
                        }],
                        vec![route.path.clone()],
                        vec![],
                        vec![route.template_id.clone()],
                        Some(format!(
                            "Add required {stype} properties ({}) to the JSON-LD block.",
                            missing_crit.join(", ")
                        )),
                        "beetle:gsc-schema",
                    ));
                }

                if !missing_warn.is_empty() {
                    findings.push(create_finding(
                        "gsc_rich_result_warning",
                        Severity::P3,
                        DetectionMethod::Deterministic,
                        &format!("{}::{stype}::warn::{idx}", route.id),
                        format!(
                            "GSC recommended {stype} fields missing on {}: {}",
                            route.path,
                            missing_warn.join(", ")
                        ),
                        format!(
                            "Google Search Console flags non-critical warnings for missing {stype} properties: {}.",
                            missing_warn.join(", ")
                        ),
                        vec![Evidence {
                            route: Some(route.path.clone()),
                            selector: Some("script[type='application/ld+json']".to_string()),
                            excerpt: None,
                            observed_value: Some(serde_json::json!(missing_warn)),
                            source_type: Some(route.source_type),
                            source_location: route.source_location.clone(),
                            observation_id: None,
                        }],
                        vec![route.path.clone()],
                        vec![],
                        vec![route.template_id.clone()],
                        Some(format!(
                            "Populate {} in the {stype} JSON-LD block.",
                            missing_warn.join(", ")
                        )),
                        "beetle:gsc-schema",
                    ));
                }
            }
        }
    }

    for (stype, name, routes) in unnamed_entities.into_values() {
        if routes.len() >= 2 {
            findings.push(create_finding(
                "schema_missing_entity_id",
                Severity::P2,
                DetectionMethod::Deterministic,
                &format!("schema-id::{stype}::{}", name.to_lowercase()),
                format!("{stype} \"{name}\" declared on {} pages with no stable @id", routes.len()),
                format!(
                    "JSON-LD {stype} \"{name}\" appears across {} routes without an @id URI, so search engines cannot merge them into one canonical Knowledge Graph entity.",
                    routes.len()
                ),
                routes
                    .iter()
                    .take(5)
                    .map(|r| Evidence {
                        route: Some(r.clone()),
                        selector: Some("script[type='application/ld+json']".to_string()),
                        excerpt: None,
                        observed_value: Some(serde_json::json!(format!("{stype}:{name}"))),
                        source_type: None,
                        source_location: None,
                        observation_id: None,
                    })
                    .collect(),
                routes,
                vec![],
                vec![],
                Some(format!(
                    "Add a stable \"@id\" (e.g. \"{}/#{}\") to every {stype} JSON-LD declaration.",
                    graph.base_url,
                    stype.to_lowercase()
                )),
                "beetle:gsc-schema",
            ));
        }
    }

    findings
}
