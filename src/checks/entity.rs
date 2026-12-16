use crate::comparability::{compare_facts_with_config, ComparabilityOutcome};
use crate::config::BeetleConfig;
use crate::ir::{
    create_finding, DetectionMethod, Evidence, FactNode, Finding, Severity, SiteGraph,
};
use std::collections::{BTreeMap, BTreeSet};

fn fact_evidence(fact: &FactNode, graph: &SiteGraph) -> Vec<Evidence> {
    fact.observation_ids
        .iter()
        .take(3)
        .map(|oid| {
            let obs = graph.observations.get(oid);
            let val_str = match &fact.unit {
                Some(u) => serde_json::json!(format!("{} {u}", fact.value)),
                None => fact.value.clone(),
            };
            Evidence {
                route: obs
                    .and_then(|o| o.route_id.as_deref())
                    .map(|r| r.trim_start_matches("route:").to_string()),
                selector: obs.and_then(|o| o.selector.clone()),
                excerpt: obs.and_then(|o| o.excerpt.clone()),
                observed_value: Some(val_str),
                source_type: obs.map(|o| o.source_type),
                source_location: obs.and_then(|o| o.source_location.clone()),
                observation_id: Some(oid.clone()),
            }
        })
        .collect()
}

pub fn check(graph: &SiteGraph, config: &BeetleConfig) -> Vec<Finding> {
    let mut findings = Vec::new();

    // 1. Cross-route comparable fact contradictions (using Fact Comparability Engine)
    for entity in graph.entities.values() {
        let facts = graph.get_facts_by_entity(&entity.id);
        let mut by_pred: BTreeMap<&str, Vec<&FactNode>> = BTreeMap::new();
        for f in facts {
            by_pred.entry(f.predicate.as_str()).or_default().push(f);
        }

        for (predicate, group) in by_pred {
            if group.len() < 2 {
                continue;
            }
            let mut reported = BTreeSet::new();
            for i in 0..group.len() {
                for j in (i + 1)..group.len() {
                    let a = group[i];
                    let b = group[j];
                    let res = compare_facts_with_config(
                        a,
                        b,
                        config.numeric_tolerance,
                        config.relative_tolerance_pct,
                        &config.unit_conversions,
                    );
                    if res.outcome != ComparabilityOutcome::Contradiction {
                        continue;
                    }
                    let mut pair = [a.id.as_str(), b.id.as_str()];
                    pair.sort();
                    let pair_key = format!("{}::{}", pair[0], pair[1]);
                    if !reported.insert(pair_key) {
                        continue;
                    }

                    let mut ev = fact_evidence(a, graph);
                    ev.extend(fact_evidence(b, graph));
                    let routes: Vec<String> = ev.iter().filter_map(|e| e.route.clone()).collect();
                    let unit_a = a.unit.as_deref().map(|u| format!(" {u}")).unwrap_or_default();
                    let unit_b = b.unit.as_deref().map(|u| format!(" {u}")).unwrap_or_default();

                    let sa = a.value.to_string();
                    let sb = b.value.to_string();
                    let (v1, v2) = if sa <= sb { (sa, sb) } else { (sb, sa) };
                    findings.push(create_finding(
                        "cross_route_fact_contradiction",
                        Severity::P0,
                        DetectionMethod::Deterministic,
                        &format!("{}::{}::{:?}::{v1}::{v2}", entity.id, predicate, a.scope),
                        format!(
                            "Conflicting {predicate} for {}: {}{} vs {}{}",
                            entity.id, a.value, unit_a, b.value, unit_b
                        ),
                        format!(
                            "{}. Both observations share compatible entity, predicate, scope, and validity.",
                            res.reason
                        ),
                        ev,
                        routes,
                        vec![entity.id.clone()],
                        vec![],
                        Some("Unify all routes and JSON artifacts onto a single versioned data snapshot.".to_string()),
                        "beetle:entity-numerical",
                    ));
                }
            }
        }
    }

    // 2. Broken entity relationship references
    for rel in graph.relationships.values() {
        if !graph.entities.contains_key(&rel.target_entity_id) {
            let routes: Vec<String> = rel
                .observation_ids
                .iter()
                .filter_map(|oid| {
                    graph
                        .observations
                        .get(oid)
                        .and_then(|o| o.route_id.as_deref())
                        .map(|r| r.trim_start_matches("route:").to_string())
                })
                .collect();
            findings.push(create_finding(
                "missing_entity_reference",
                Severity::P1,
                DetectionMethod::Deterministic,
                &format!("{}::{}::{}", rel.source_entity_id, rel.predicate, rel.target_entity_id),
                format!(
                    "Missing referenced entity {} from {}",
                    rel.target_entity_id, rel.source_entity_id
                ),
                format!(
                    "Relationship ({} --{}--> {}) points to an entity not present in SiteGraph.",
                    rel.source_entity_id, rel.predicate, rel.target_entity_id
                ),
                vec![Evidence {
                    route: routes.first().cloned(),
                    selector: None,
                    excerpt: None,
                    observed_value: Some(serde_json::json!(rel.target_entity_id)),
                    source_type: None,
                    source_location: None,
                    observation_id: None,
                }],
                routes,
                vec![rel.source_entity_id.clone(), rel.target_entity_id.clone()],
                vec![],
                Some("Ensure referenced entity exists or fix the entity identifier.".to_string()),
                "beetle:entity-numerical",
            ));
        }
    }

    // 3. Sibling-card / template-wide statistical entropy leak
    for tmpl in graph.templates.values() {
        let routes = graph.get_routes_by_template(&tmpl.id);
        if routes.len() < 8 {
            continue;
        }
        let mut float_counts: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for r in &routes {
            let unique: BTreeSet<String> = r
                .numeric_tokens
                .iter()
                .filter(|&&n| n.fract().abs() > 1e-6 && !(2000.0..=2035.0).contains(&n))
                .map(|n| format!("{n:.1}"))
                .collect();
            for key in unique {
                float_counts.entry(key).or_default().push(r.path.clone());
            }
        }
        // Skip collection / category-filter templates where shared top entities legitimately appear across slices
        let is_collection_tmpl = ["auctions/", "lists/", "tags/", "categories/", "collections/"]
            .iter()
            .any(|seg| tmpl.id.contains(seg));
        if is_collection_tmpl {
            continue;
        }
        for (val_str, paths) in float_counts {
            let ratio = paths.len() as f64 / routes.len() as f64;
            if paths.len() >= 5 && ratio >= 0.35 {
                let mut f = create_finding(
                    "sibling_fallback_stat_leak",
                    Severity::P2,
                    DetectionMethod::Heuristic,
                    &format!("{}::float:{val_str}", tmpl.id),
                    format!(
                        "Repeated non-integer value {val_str} across {}/{} routes in {}",
                        paths.len(),
                        routes.len(),
                        tmpl.id
                    ),
                    format!(
                        "The exact decimal value {val_str} appears on {:.0}% of pages using template {}, indicating a likely fallback/default stat leak.",
                        ratio * 100.0,
                        tmpl.id
                    ),
                    paths
                        .iter()
                        .take(5)
                        .map(|p| Evidence {
                            route: Some(p.clone()),
                            selector: None,
                            excerpt: None,
                            observed_value: Some(serde_json::json!(val_str)),
                            source_type: None,
                            source_location: None,
                            observation_id: None,
                        })
                        .collect(),
                    paths,
                    vec![],
                    vec![tmpl.id.clone()],
                    Some("Verify whether a hardcoded fallback number is leaking into rendered cards/pages.".to_string()),
                    "beetle:entity-numerical",
                );
                f.confidence = Some((ratio.min(0.95) * 100.0).round() / 100.0);
                findings.push(f);
            }
        }
    }

    findings
}
