use crate::config::{BeetleConfig, InvariantRule};
use crate::ir::{create_finding, has_noindex, is_zero_like_value, DetectionMethod, Evidence, Finding, SiteGraph};
use serde_json::Value;

fn route_matches_prefix(path: &str, prefix: Option<&str>) -> bool {
    match prefix {
        Some(p) if !p.is_empty() => path.starts_with(p),
        _ => true,
    }
}

fn json_ld_has_type(blocks: &[Value], wanted: &str) -> bool {
    fn node_matches(v: &Value, wanted: &str) -> bool {
        if let Some(obj) = v.as_object() {
            if let Some(t) = obj.get("@type") {
                match t {
                    Value::String(s) if s.eq_ignore_ascii_case(wanted) => return true,
                    Value::Array(arr)
                        if arr
                            .iter()
                            .any(|x| x.as_str().map(|s| s.eq_ignore_ascii_case(wanted)).unwrap_or(false)) =>
                    {
                        return true;
                    }
                    _ => {}
                }
            }
            if let Some(graph) = obj.get("@graph").and_then(|g| g.as_array()) {
                if graph.iter().any(|item| node_matches(item, wanted)) {
                    return true;
                }
            }
        } else if let Some(arr) = v.as_array() {
            return arr.iter().any(|item| node_matches(item, wanted));
        }
        false
    }
    blocks.iter().any(|b| node_matches(b, wanted))
}

fn check_one(graph: &SiteGraph, inv: &InvariantRule) -> Vec<Finding> {
    let mut out = Vec::new();
    let kind = inv.kind.trim().to_ascii_lowercase();

    match kind.as_str() {
        "min_routes" => {
            let min = inv.min.unwrap_or(1);
            let matching = graph
                .routes
                .values()
                .filter(|r| route_matches_prefix(&r.path, inv.route_prefix.as_deref()))
                .count();
            if matching < min {
                let scope = inv.route_prefix.as_deref().unwrap_or("*");
                out.push(create_finding(
                    "invariant_min_routes",
                    inv.severity,
                    DetectionMethod::Deterministic,
                    &format!("inv::{}::min_routes::{scope}", inv.name),
                    format!(
                        "Invariant `{}` failed: found {matching} route(s) matching `{scope}`, expected at least {min}",
                        inv.name
                    ),
                    format!(
                        "Site-level property invariant `{}` requires at least {min} route(s) matching `{scope}`, but only {matching} were built/crawled.",
                        inv.name
                    ),
                    vec![Evidence {
                        route: None,
                        selector: None,
                        excerpt: Some(format!("matched={matching}, required_min={min}")),
                        observed_value: Some(serde_json::json!({
                            "invariant": inv.name,
                            "route_prefix": scope,
                            "observed": matching,
                            "min": min
                        })),
                        source_type: None,
                        source_location: None,
                        observation_id: None,
                    }],
                    Vec::new(),
                    Vec::new(),
                    Vec::new(),
                    Some(format!(
                        "Investigate why fewer than {min} routes were generated under `{scope}` (e.g. broken data fetch, empty CMS response, or broken static generation)."
                    )),
                    "beetle:invariants",
                ));
            }
        }
        "max_routes" => {
            let max = inv.max.unwrap_or(usize::MAX);
            let matching = graph
                .routes
                .values()
                .filter(|r| route_matches_prefix(&r.path, inv.route_prefix.as_deref()))
                .count();
            if matching > max {
                let scope = inv.route_prefix.as_deref().unwrap_or("*");
                out.push(create_finding(
                    "invariant_max_routes",
                    inv.severity,
                    DetectionMethod::Deterministic,
                    &format!("inv::{}::max_routes::{scope}", inv.name),
                    format!(
                        "Invariant `{}` failed: found {matching} route(s) matching `{scope}`, expected at most {max}",
                        inv.name
                    ),
                    format!(
                        "Site-level property invariant `{}` caps routes matching `{scope}` at {max}, but {matching} were found (possible crawl trap or route explosion).",
                        inv.name
                    ),
                    vec![Evidence {
                        route: None,
                        selector: None,
                        excerpt: Some(format!("matched={matching}, required_max={max}")),
                        observed_value: Some(serde_json::json!({
                            "invariant": inv.name,
                            "route_prefix": scope,
                            "observed": matching,
                            "max": max
                        })),
                        source_type: None,
                        source_location: None,
                        observation_id: None,
                    }],
                    Vec::new(),
                    Vec::new(),
                    Vec::new(),
                    Some(format!(
                        "Check for unintended route explosion, duplicate pagination, or faceted URL traps under `{scope}`."
                    )),
                    "beetle:invariants",
                ));
            }
        }
        "require_route" => {
            if let Some(target_route) = inv.route.as_deref() {
                let mut norm = target_route.trim().to_string();
                if norm.len() > 1 && norm.ends_with('/') {
                    norm.pop();
                }
                let exists = graph.routes.values().any(|r| r.path == norm);
                if !exists {
                    out.push(create_finding(
                        "invariant_require_route",
                        inv.severity,
                        DetectionMethod::Deterministic,
                        &format!("inv::{}::require_route::{norm}", inv.name),
                        format!(
                            "Invariant `{}` failed: required route `{norm}` is missing",
                            inv.name
                        ),
                        format!(
                            "Critical route `{norm}` declared in `[[invariants]]` (`{}`) does not exist in the built SiteGraph.",
                            inv.name
                        ),
                        vec![Evidence {
                            route: Some(norm.clone()),
                            selector: None,
                            excerpt: None,
                            observed_value: Some(serde_json::json!({
                                "invariant": inv.name,
                                "required_route": norm
                            })),
                            source_type: None,
                            source_location: None,
                            observation_id: None,
                        }],
                        vec![norm.clone()],
                        Vec::new(),
                        Vec::new(),
                        Some(format!("Ensure `{norm}` is generated and included in your build output.")),
                        "beetle:invariants",
                    ));
                }
            }
        }
        "forbid_zero_values" => {
            for fact in graph.facts.values() {
                if let Some(et) = inv.entity_type.as_deref() {
                    let ent_matches = graph
                        .entities
                        .get(&fact.entity_id)
                        .map(|e| e.entity_type.eq_ignore_ascii_case(et))
                        .unwrap_or_else(|| fact.entity_id.starts_with(&format!("{et}:")));
                    if !ent_matches {
                        continue;
                    }
                }
                if let Some(pred) = inv.predicate.as_deref() {
                    if !fact.predicate.eq_ignore_ascii_case(pred) {
                        continue;
                    }
                }
                if is_zero_like_value(&fact.value) {
                    let mut routes = Vec::new();
                    for oid in &fact.observation_ids {
                        if let Some(obs) = graph.observations.get(oid) {
                            if let Some(rid) = &obs.route_id {
                                if let Some(r) = graph.routes.get(rid) {
                                    routes.push(r.path.clone());
                                }
                            }
                        }
                    }
                    out.push(create_finding(
                        "invariant_forbid_zero_value",
                        inv.severity,
                        DetectionMethod::Deterministic,
                        &format!("inv::{}::zero::{}::{}", inv.name, fact.entity_id, fact.predicate),
                        format!(
                            "Invariant `{}` failed: `{}.{}` has forbidden zero/empty value `{}`",
                            inv.name, fact.entity_id, fact.predicate, fact.value
                        ),
                        format!(
                            "Site invariant `{}` forbids zero or empty values for `{}.{}`.",
                            inv.name, fact.entity_id, fact.predicate
                        ),
                        vec![Evidence {
                            route: routes.first().cloned(),
                            selector: None,
                            excerpt: Some(format!("{}={}", fact.predicate, fact.value)),
                            observed_value: Some(fact.value.clone()),
                            source_type: None,
                            source_location: None,
                            observation_id: fact.observation_ids.first().cloned(),
                        }],
                        routes,
                        vec![fact.entity_id.clone()],
                        Vec::new(),
                        Some(format!(
                            "Fix the data source or fallback rendering so `{}.{}` never renders as zero/empty.",
                            fact.entity_id, fact.predicate
                        )),
                        "beetle:invariants",
                    ));
                }
            }
        }
        "require_schema" => {
            if let Some(schema_type) = inv.schema_type.as_deref() {
                for r in graph.routes.values() {
                    if !route_matches_prefix(&r.path, inv.route_prefix.as_deref()) {
                        continue;
                    }
                    if !json_ld_has_type(&r.json_ld_blocks, schema_type) {
                        out.push(create_finding(
                            "invariant_require_schema",
                            inv.severity,
                            DetectionMethod::Deterministic,
                            &format!("inv::{}::schema::{}::{}", inv.name, schema_type, r.path),
                            format!(
                                "Invariant `{}` failed: route `{}` is missing `{schema_type}` JSON-LD",
                                inv.name, r.path
                            ),
                            format!(
                                "Site invariant `{}` requires `{schema_type}` Schema.org JSON-LD on every route matching `{}`.",
                                inv.name,
                                inv.route_prefix.as_deref().unwrap_or("*")
                            ),
                            vec![Evidence {
                                route: Some(r.path.clone()),
                                selector: Some("script[type=\"application/ld+json\"]".to_string()),
                                excerpt: None,
                                observed_value: Some(serde_json::json!({
                                    "required_schema": schema_type,
                                    "blocks_found": r.json_ld_blocks.len()
                                })),
                                source_type: Some(r.source_type),
                                source_location: r.source_location.clone(),
                                observation_id: None,
                            }],
                            vec![r.path.clone()],
                            Vec::new(),
                            vec![r.template_id.clone()],
                            Some(format!(
                                "Emit a valid `@type: \"{schema_type}\"` JSON-LD block in template `{}`.",
                                r.template_id
                            )),
                            "beetle:invariants",
                        ));
                    }
                }
            }
        }
        "forbid_noindex_on" => {
            for r in graph.routes.values() {
                let matches = if let Some(exact) = inv.route.as_deref() {
                    r.path == exact
                } else {
                    route_matches_prefix(&r.path, inv.route_prefix.as_deref())
                };
                if !matches {
                    continue;
                }
                let is_noindex = has_noindex(r.robots.as_deref());
                if is_noindex {
                    out.push(create_finding(
                        "invariant_forbid_noindex",
                        inv.severity,
                        DetectionMethod::Deterministic,
                        &format!("inv::{}::noindex::{}", inv.name, r.path),
                        format!(
                            "Invariant `{}` failed: route `{}` has forbidden `noindex` directive",
                            inv.name, r.path
                        ),
                        format!(
                            "Site invariant `{}` forbids `noindex` on `{}`, but meta robots is `{}`.",
                            inv.name,
                            r.path,
                            r.robots.as_deref().unwrap_or("noindex")
                        ),
                        vec![Evidence {
                            route: Some(r.path.clone()),
                            selector: Some("meta[name=\"robots\"]".to_string()),
                            excerpt: r.robots.clone(),
                            observed_value: Some(serde_json::json!({ "robots": r.robots })),
                            source_type: Some(r.source_type),
                            source_location: r.source_location.clone(),
                            observation_id: None,
                        }],
                        vec![r.path.clone()],
                        Vec::new(),
                        vec![r.template_id.clone()],
                        Some(format!("Remove `noindex` from `{}`.", r.path)),
                        "beetle:invariants",
                    ));
                }
            }
        }
        "min_entities" => {
            let min = inv.min.unwrap_or(1);
            let matching = graph
                .entities
                .values()
                .filter(|e| {
                    inv.entity_type
                        .as_deref()
                        .map(|et| e.entity_type.eq_ignore_ascii_case(et))
                        .unwrap_or(true)
                })
                .count();
            if matching < min {
                let scope = inv.entity_type.as_deref().unwrap_or("*");
                out.push(create_finding(
                    "invariant_min_entities",
                    inv.severity,
                    DetectionMethod::Deterministic,
                    &format!("inv::{}::min_entities::{scope}", inv.name),
                    format!(
                        "Invariant `{}` failed: indexed {matching} `{scope}` entity(ies), expected at least {min}",
                        inv.name
                    ),
                    format!(
                        "Site invariant `{}` requires at least {min} indexed `{scope}` entity(ies), but only {matching} were found.",
                        inv.name
                    ),
                    vec![Evidence {
                        route: None,
                        selector: None,
                        excerpt: Some(format!("entities={matching}, required_min={min}")),
                        observed_value: Some(serde_json::json!({
                            "entity_type": scope,
                            "observed": matching,
                            "min": min
                        })),
                        source_type: None,
                        source_location: None,
                        observation_id: None,
                    }],
                    Vec::new(),
                    Vec::new(),
                    Vec::new(),
                    Some(format!(
                        "Ensure at least {min} `{scope}` entities are emitted via JSON-LD, declarative_facts, or json_feeds."
                    )),
                    "beetle:invariants",
                ));
            }
        }
        unknown => {
            out.push(create_finding(
                "invariant_violation",
                crate::ir::Severity::P2,
                DetectionMethod::Deterministic,
                &format!("inv::unknown_kind::{}::{unknown}", inv.name),
                format!("Unknown invariant kind `{unknown}` in `{}`", inv.name),
                format!(
                    "beetle.toml invariant `{}` specifies unsupported kind `{unknown}`. Supported kinds: min_routes, max_routes, require_route, forbid_route_pattern, require_entity, require_schema, min_entities.",
                    inv.name
                ),
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Some("Fix the `kind` typo in `beetle.toml` `[[invariants]]`.".to_string()),
                "beetle:invariants",
            ));
        }
    }

    out
}

pub fn check(graph: &SiteGraph, config: &BeetleConfig) -> Vec<Finding> {
    let mut all = Vec::new();
    for inv in &config.invariants {
        all.extend(check_one(graph, inv));
    }
    all
}
