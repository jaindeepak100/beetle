use crate::baseline::{
    count_findings_by_method, evaluate_gate, sort_findings_deterministically, GateReport,
};
use crate::comparability::{compare_facts_with_config, ComparabilityOutcome};
use crate::config::BeetleConfig;
use crate::ir::{
    canonical_path_key, create_finding, has_noindex, is_zero_like_value, DetectionMethod, Evidence,
    FactNode, Finding, Severity, SiteGraph, IR_VERSION,
};
use crate::{derive_origin_from_url, run_beetle, run_beetle_with_live, LiveOptions};
use chrono::Utc;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::time::Instant;

#[derive(Debug, Clone, Serialize)]
pub struct DiffSummary {
    pub reference: String,
    pub candidate: String,
    pub routes_before: usize,
    pub routes_after: usize,
    pub added_routes: Vec<String>,
    pub dropped_routes: Vec<String>,
    pub entities_before: usize,
    pub entities_after: usize,
    pub dropped_entities: Vec<String>,
    pub mutated_facts: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiffRunResult {
    pub summary: DiffSummary,
    pub report: GateReport,
}

/// Load a SiteGraph from ANY supported differential target:
/// 1. `http://...` or `https://...` -> live SSRF-hardened crawl
/// 2. Existing JSON file -> deserialized `SiteGraph` snapshot (`beetle graph --out ...`)
/// 3. Existing directory -> fast parallel static build ingestion
pub fn load_target_graph(
    target: &str,
    base_config: &BeetleConfig,
    live_opts: &LiveOptions,
) -> Result<(String, SiteGraph), String> {
    let trimmed = target.trim();
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        let mut cfg = base_config.clone();
        if let Some(origin) = derive_origin_from_url(trimmed) {
            cfg.base_url = origin;
        }
        let is_local = trimmed.contains("://localhost")
            || trimmed.contains("://127.0.0.1")
            || trimmed.contains("://[::1]");
        if is_local && base_config.allow_localhost {
            cfg.allow_localhost = true;
        }
        let res = run_beetle_with_live("live", &cfg, &[trimmed.to_string()], live_opts)?;
        return Ok((format!("live:{trimmed}"), res.graph));
    }

    let path = Path::new(trimmed);
    if path.is_file() {
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("Failed to read SiteGraph snapshot {}: {e}", path.display()))?;
        let graph = SiteGraph::from_json_str(&raw)?;
        return Ok((format!("snapshot:{trimmed}"), graph));
    }

    if path.is_dir() {
        let mut cfg = base_config.clone();
        cfg.dir = Some(trimmed.to_string());
        let res = run_beetle("fast", &cfg, &[])?;
        return Ok((format!("dir:{trimmed}"), res.graph));
    }

    Err(format!(
        "Diff target `{trimmed}` is neither an http(s) URL, a SiteGraph .json file, nor an existing build directory."
    ))
}

/// Compare two SiteGraphs (`reference` oracle vs `candidate` build/site) and emit deterministic
/// structural, SEO, and factual regression findings.
pub fn diff_site_graphs(
    reference_label: &str,
    reference: &SiteGraph,
    candidate_label: &str,
    candidate: &SiteGraph,
    config: &BeetleConfig,
) -> DiffRunResult {
    let start = Instant::now();
    let mut findings: Vec<Finding> = Vec::new();

    // Index routes by normalized path so live URL vs static build comparisons match cleanly
    let ref_routes: BTreeMap<&str, &crate::ir::RouteNode> = reference
        .routes
        .values()
        .map(|r| (r.path.as_str(), r))
        .collect();
    let cand_routes: BTreeMap<&str, &crate::ir::RouteNode> = candidate
        .routes
        .values()
        .map(|r| (r.path.as_str(), r))
        .collect();

    let mut added_routes = Vec::new();
    let mut dropped_routes = Vec::new();

    for path in cand_routes.keys() {
        if !ref_routes.contains_key(path) {
            added_routes.push((*path).to_string());
        }
    }

    for (path, ref_r) in &ref_routes {
        match cand_routes.get(path) {
            None => {
                dropped_routes.push((*path).to_string());
                findings.push(create_finding(
                    "diff_dropped_route",
                    Severity::P0,
                    DetectionMethod::Deterministic,
                    &format!("dropped_route::{path}"),
                    format!("Route `{path}` existed in reference but is missing in candidate"),
                    format!(
                        "Differential oracle (`{reference_label}` -> `{candidate_label}`) detected that route `{path}` was dropped."
                    ),
                    vec![Evidence {
                        route: Some((*path).to_string()),
                        selector: None,
                        excerpt: ref_r.title.clone(),
                        observed_value: Some(serde_json::json!({
                            "reference": reference_label,
                            "candidate": candidate_label,
                            "template_id": ref_r.template_id
                        })),
                        source_type: Some(ref_r.source_type),
                        source_location: ref_r.source_location.clone(),
                        observation_id: None,
                    }],
                    vec![(*path).to_string()],
                    Vec::new(),
                    vec![ref_r.template_id.clone()],
                    Some(format!(
                        "Restore `{path}` or add an intentional HTTP 301 redirect if this URL was permanently moved."
                    )),
                    "beetle:diff",
                ));
            }
            Some(cand_r) => {
                // 1. Accidental noindex flip
                if !has_noindex(ref_r.robots.as_deref()) && has_noindex(cand_r.robots.as_deref()) {
                    findings.push(create_finding(
                        "diff_noindex_added",
                        Severity::P0,
                        DetectionMethod::Deterministic,
                        &format!("noindex_added::{path}"),
                        format!("Route `{path}` flipped from indexable to `noindex`"),
                        format!(
                            "Reference `{reference_label}` allowed indexing on `{path}`, but candidate `{candidate_label}` now emits robots `{}`.",
                            cand_r.robots.as_deref().unwrap_or("noindex")
                        ),
                        vec![Evidence {
                            route: Some((*path).to_string()),
                            selector: Some("meta[name=\"robots\"]".to_string()),
                            excerpt: cand_r.robots.clone(),
                            observed_value: Some(serde_json::json!({
                                "before": ref_r.robots,
                                "after": cand_r.robots
                            })),
                            source_type: Some(cand_r.source_type),
                            source_location: cand_r.source_location.clone(),
                            observation_id: None,
                        }],
                        vec![(*path).to_string()],
                        Vec::new(),
                        vec![cand_r.template_id.clone()],
                        Some(format!(
                            "Remove the accidental `noindex` directive on `{path}` before deploying."
                        )),
                        "beetle:diff",
                    ));
                }

                // 2. Canonical URL changed (origin-normalized)
                let ref_can = canonical_path_key(ref_r.canonical_url.as_deref(), &reference.base_url);
                let cand_can = canonical_path_key(cand_r.canonical_url.as_deref(), &candidate.base_url);
                if ref_can != cand_can {
                    findings.push(create_finding(
                        "diff_canonical_changed",
                        Severity::P1,
                        DetectionMethod::Deterministic,
                        &format!("canonical_changed::{path}"),
                        format!(
                            "Canonical URL changed on `{path}`: `{}` -> `{}`",
                            ref_can.as_deref().unwrap_or("(none)"),
                            cand_can.as_deref().unwrap_or("(none)")
                        ),
                        format!(
                            "Route `{path}` canonical target changed between `{reference_label}` and `{candidate_label}`."
                        ),
                        vec![Evidence {
                            route: Some((*path).to_string()),
                            selector: Some("link[rel=\"canonical\"]".to_string()),
                            excerpt: None,
                            observed_value: Some(serde_json::json!({
                                "before": ref_r.canonical_url,
                                "after": cand_r.canonical_url
                            })),
                            source_type: Some(cand_r.source_type),
                            source_location: cand_r.source_location.clone(),
                            observation_id: None,
                        }],
                        vec![(*path).to_string()],
                        Vec::new(),
                        vec![cand_r.template_id.clone()],
                        Some(format!(
                            "Verify the canonical tag on `{path}` is intentional and still points to the primary URL."
                        )),
                        "beetle:diff",
                    ));
                }

                // 3. Lost H1 or Title
                let lost_title = ref_r.title.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false)
                    && cand_r.title.as_deref().map(|s| s.trim().is_empty()).unwrap_or(true);
                let lost_h1 = !ref_r.h1s.is_empty() && cand_r.h1s.is_empty();
                if lost_title || lost_h1 {
                    let what = match (lost_title, lost_h1) {
                        (true, true) => "<title> and <h1>",
                        (true, false) => "<title>",
                        (false, true) => "<h1>",
                        _ => unreachable!(),
                    };
                    findings.push(create_finding(
                        "diff_heading_or_title_lost",
                        Severity::P1,
                        DetectionMethod::Deterministic,
                        &format!("lost_meta::{path}::{what}"),
                        format!("Route `{path}` lost its {what} compared to reference"),
                        format!(
                            "Reference `{reference_label}` had {what} on `{path}`, but candidate `{candidate_label}` is missing it."
                        ),
                        vec![Evidence {
                            route: Some((*path).to_string()),
                            selector: Some(if lost_h1 { "h1" } else { "title" }.to_string()),
                            excerpt: ref_r.title.clone().or_else(|| ref_r.h1s.first().cloned()),
                            observed_value: Some(serde_json::json!({
                                "before_title": ref_r.title,
                                "after_title": cand_r.title,
                                "before_h1s": ref_r.h1s,
                                "after_h1s": cand_r.h1s
                            })),
                            source_type: Some(cand_r.source_type),
                            source_location: cand_r.source_location.clone(),
                            observation_id: None,
                        }],
                        vec![(*path).to_string()],
                        Vec::new(),
                        vec![cand_r.template_id.clone()],
                        Some(format!("Restore the missing {what} on `{path}`.")),
                        "beetle:diff",
                    ));
                }

                // 4. Template / structural shift (compare DOM structural_signature, not URL-only template_id)
                let ref_sig = reference
                    .templates
                    .get(&ref_r.template_id)
                    .map(|t| t.structural_signature.as_str())
                    .unwrap_or("");
                let cand_sig = candidate
                    .templates
                    .get(&cand_r.template_id)
                    .map(|t| t.structural_signature.as_str())
                    .unwrap_or("");
                if (!ref_sig.is_empty() && !cand_sig.is_empty() && ref_sig != cand_sig)
                    || ref_r.template_id != cand_r.template_id
                {
                    findings.push(create_finding(
                        "diff_template_changed",
                        Severity::P2,
                        DetectionMethod::Heuristic,
                        &format!("template_changed::{path}"),
                        format!(
                            "Route `{path}` template structure changed (`{}` -> `{}`)",
                            if ref_sig.is_empty() { &ref_r.template_id } else { ref_sig },
                            if cand_sig.is_empty() { &cand_r.template_id } else { cand_sig }
                        ),
                        format!(
                            "Structural DOM template signature changed on `{path}` between `{reference_label}` and `{candidate_label}`."
                        ),
                        vec![Evidence {
                            route: Some((*path).to_string()),
                            selector: None,
                            excerpt: None,
                            observed_value: Some(serde_json::json!({
                                "before_template": ref_r.template_id,
                                "after_template": cand_r.template_id,
                                "before_signature": ref_sig,
                                "after_signature": cand_sig
                            })),
                            source_type: Some(cand_r.source_type),
                            source_location: cand_r.source_location.clone(),
                            observation_id: None,
                        }],
                        vec![(*path).to_string()],
                        Vec::new(),
                        vec![cand_r.template_id.clone()],
                        Some("Verify that the layout/template refactor on this route was intentional.".to_string()),
                        "beetle:diff",
                    ));
                }
            }
        }
    }

    // 5. Dropped Entities
    let mut dropped_entities = Vec::new();
    for (eid, ent) in &reference.entities {
        if !candidate.entities.contains_key(eid) {
            dropped_entities.push(eid.clone());
            findings.push(create_finding(
                "diff_entity_dropped",
                Severity::P1,
                DetectionMethod::Deterministic,
                &format!("dropped_entity::{eid}"),
                format!("Entity `{eid}` ({}) vanished in candidate", ent.entity_type),
                format!(
                    "Entity `{eid}` was indexed in `{reference_label}` but is absent from `{candidate_label}`."
                ),
                vec![Evidence {
                    route: None,
                    selector: None,
                    excerpt: ent.names.first().cloned(),
                    observed_value: Some(serde_json::json!({
                        "entity_id": eid,
                        "entity_type": ent.entity_type,
                        "names": ent.names
                    })),
                    source_type: None,
                    source_location: None,
                    observation_id: None,
                }],
                Vec::new(),
                vec![eid.clone()],
                Vec::new(),
                Some(format!(
                    "Check whether `{eid}` was accidentally removed from JSON-LD, declarative feeds, or rendered pages."
                )),
                "beetle:diff",
            ));
        }
    }

    // 6. Mutated Entity Facts (group by entity_id + predicate + scope)
    type FactKey = (String, String, BTreeMap<String, String>);
    fn index_facts(g: &SiteGraph) -> BTreeMap<FactKey, &FactNode> {
        let mut map = BTreeMap::new();
        for f in g.facts.values() {
            let key = (f.entity_id.clone(), f.predicate.clone(), f.scope.clone());
            map.entry(key).or_insert(f);
        }
        map
    }

    let ref_facts = index_facts(reference);
    let cand_facts = index_facts(candidate);
    let mut mutated_facts = 0usize;

    for (key, rf) in &ref_facts {
        let Some(cf) = cand_facts.get(key) else {
            continue;
        };
        let cmp = compare_facts_with_config(
            rf,
            cf,
            config.numeric_tolerance,
            config.relative_tolerance_pct,
            &config.unit_conversions,
        );
        if cmp.outcome == ComparabilityOutcome::Contradiction {
            mutated_facts += 1;
            let dropped_to_zero = !is_zero_like_value(&rf.value) && is_zero_like_value(&cf.value);
            let sev = if dropped_to_zero {
                Severity::P0
            } else {
                Severity::P1
            };
            let mut routes: BTreeSet<String> = BTreeSet::new();
            for oid in &cf.observation_ids {
                if let Some(obs) = candidate.observations.get(oid) {
                    if let Some(rid) = &obs.route_id {
                        if let Some(r) = candidate.routes.get(rid) {
                            routes.insert(r.path.clone());
                        }
                    }
                }
            }
            let (eid, pred, scope_map) = key;
            let scope_suffix = if scope_map.is_empty() {
                String::new()
            } else {
                format!("::{}", serde_json::to_string(scope_map).unwrap_or_default())
            };
            findings.push(create_finding(
                "diff_fact_value_mutated",
                sev,
                DetectionMethod::Deterministic,
                &format!("mutated_fact::{eid}::{pred}{scope_suffix}"),
                format!(
                    "Fact `{eid}.{pred}` mutated: `{}` -> `{}`{}",
                    rf.value,
                    cf.value,
                    if dropped_to_zero { " (dropped to zero!)" } else { "" }
                ),
                format!(
                    "Differential oracle detected `{eid}.{pred}` changed from {} ({:?}) in `{reference_label}` to {} ({:?}) in `{candidate_label}`.",
                    rf.value, rf.unit, cf.value, cf.unit
                ),
                vec![Evidence {
                    route: routes.iter().next().cloned(),
                    selector: None,
                    excerpt: Some(format!("{} -> {}", rf.value, cf.value)),
                    observed_value: Some(serde_json::json!({
                        "before": rf.value,
                        "before_unit": rf.unit,
                        "after": cf.value,
                        "after_unit": cf.unit
                    })),
                    source_type: None,
                    source_location: None,
                    observation_id: cf.observation_ids.first().cloned(),
                }],
                routes.into_iter().collect(),
                vec![eid.clone()],
                Vec::new(),
                Some(format!(
                    "Verify whether `{eid}.{pred}` changing from {} to {} is an intentional data update or a broken pipeline/fallback.",
                    rf.value, cf.value
                )),
                "beetle:diff",
            ));
        }
    }

    sort_findings_deterministically(&mut findings);
    let (passed, failure_reasons, counts_by_severity, counts_by_status) =
        evaluate_gate(&findings, &config.gate, false);

    let counts_by_method = count_findings_by_method(&findings);

    let report = GateReport {
        ir_version: IR_VERSION.to_string(),
        base_url: format!("{reference_label} -> {candidate_label}"),
        mode: "diff".to_string(),
        timestamp: Utc::now().to_rfc3339(),
        duration_ms: start.elapsed().as_millis(),
        routes_scanned: candidate.routes.len(),
        templates_detected: candidate.templates.len(),
        entities_indexed: candidate.entities.len(),
        facts_indexed: candidate.facts.len(),
        observations_indexed: candidate.observations.len(),
        passed,
        failure_reasons,
        counts_by_severity,
        counts_by_status,
        counts_by_method,
        findings,
    };

    DiffRunResult {
        summary: DiffSummary {
            reference: reference_label.to_string(),
            candidate: candidate_label.to_string(),
            routes_before: reference.routes.len(),
            routes_after: candidate.routes.len(),
            added_routes,
            dropped_routes,
            entities_before: reference.entities.len(),
            entities_after: candidate.entities.len(),
            dropped_entities,
            mutated_facts,
        },
        report,
    }
}

/// High-level entrypoint: resolve both targets (snapshot / dir / live URL) and diff them.
pub fn run_beetle_diff(
    reference_target: &str,
    candidate_target: &str,
    config: &BeetleConfig,
    live_opts: &LiveOptions,
) -> Result<DiffRunResult, String> {
    let (ref_label, ref_graph) = load_target_graph(reference_target, config, live_opts)?;
    let (cand_label, cand_graph) = load_target_graph(candidate_target, config, live_opts)?;
    Ok(diff_site_graphs(
        &ref_label,
        &ref_graph,
        &cand_label,
        &cand_graph,
        config,
    ))
}
