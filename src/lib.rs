pub mod baseline;
pub mod checks;
pub mod comparability;
pub mod config;
pub mod extract;
pub mod ingest;
pub mod ir;
pub mod plugins;
pub mod reporters;

use baseline::{
    apply_baseline_diff, evaluate_gate, load_baseline, sort_findings_deterministically, GateReport,
};
use chrono::Utc;
use config::BeetleConfig;
use extract::extract_page;
use ingest::{discover_static_html, fetch_safe_live_page, read_static_page};
use ir::{Finding, GraphContribution, SiteGraph, IR_VERSION};
use plugins::{ingest_librecrawl_json, run_external_plugin};
use rayon::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Instant;

pub struct RunResult {
    pub report: GateReport,
    pub graph: SiteGraph,
}

pub fn run_beetle(mode: &str, config: &BeetleConfig, live_urls: &[String]) -> Result<RunResult, String> {
    let start = Instant::now();
    let mut graph = SiteGraph::new(&config.base_url);
    let mut sitemap_urls = BTreeSet::new();
    let mut static_root_buf = None;

    if mode == "live" && !live_urls.is_empty() {
        for u in live_urls {
            match fetch_safe_live_page(u, &config.base_url, config.allow_localhost) {
                Ok(page) => {
                    let c = extract_page(&page, config);
                    graph.apply_contributions(vec![c]);
                }
                Err(err) => {
                    let path_part = url::Url::parse(u)
                        .map(|p| p.path().to_string())
                        .unwrap_or_else(|_| u.clone());
                    let synth = ingest::PagePayload {
                        route_id: format!("route:{path_part}"),
                        url: u.clone(),
                        path: path_part,
                        html: format!("<html><head><title>Fetch Error</title></head><body>{err}</body></html>"),
                        content_hash: "fetch-error".to_string(),
                        source_type: ir::SourceType::Live,
                        status_code: Some(599),
                        redirect_chain: Vec::new(),
                        source_location: None,
                    };
                    let c = extract_page(&synth, config);
                    graph.apply_contributions(vec![c]);
                }
            }
        }
    } else if let Some(dir_str) = &config.dir {
        let root = Path::new(dir_str);
        static_root_buf = Some(root.to_path_buf());
        let (files, sm_urls) = discover_static_html(root, config.max_pages);
        sitemap_urls = sm_urls;

        // Parallel streaming extraction via Rayon — each thread parses 1 HTML doc, extracts IR, drops DOM!
        let contributions: Vec<GraphContribution> = files
            .par_iter()
            .filter_map(|file| {
                let page = read_static_page(root, file, &config.base_url)?;
                Some(extract_page(&page, config))
            })
            .collect();

        graph.apply_contributions(contributions);
    }

    // Run universal stdin/stdout external domain plugins (Python / Node / Go / Bash)
    let mut plugin_findings: Vec<Finding> = Vec::new();
    for cmd in &config.plugins {
        match run_external_plugin(cmd, config.dir.as_deref(), &config.base_url) {
            Ok(out) => {
                if !out.contributions.is_empty() {
                    graph.apply_contributions(out.contributions);
                }
                plugin_findings.extend(out.findings);
            }
            Err(err) => {
                eprintln!("[beetle plugin warning] {err}");
            }
        }
    }

    // Optional LibreCrawl JSON ingestion
    if let Some(lc_path) = &config.librecrawl_json_path {
        if let Ok(lc_findings) = ingest_librecrawl_json(Path::new(lc_path)) {
            plugin_findings.extend(lc_findings);
        }
    }

    graph.finalize_links();

    // Run all native Rust checkers
    let mut raw_findings = checks::run_all_checks(
        &graph,
        config,
        &sitemap_urls,
        static_root_buf.as_deref(),
    );
    raw_findings.extend(plugin_findings);

    // Deduplicate by stable fingerprint
    let mut dedup: BTreeMap<String, Finding> = BTreeMap::new();
    for f in raw_findings {
        dedup.entry(f.fingerprint.clone()).or_insert(f);
    }
    let unique: Vec<Finding> = dedup.into_values().collect();

    let base_path = config.baseline_path.as_deref().map(Path::new);
    let baseline = load_baseline(base_path)?;
    let mut diffed = apply_baseline_diff(unique, baseline.as_ref());
    sort_findings_deterministically(&mut diffed);

    let (passed, failure_reasons, counts_by_severity, counts_by_status) =
        evaluate_gate(&diffed, &config.gate, baseline.is_some());

    let report = GateReport {
        ir_version: IR_VERSION.to_string(),
        base_url: config.base_url.clone(),
        mode: mode.to_string(),
        timestamp: Utc::now().to_rfc3339(),
        duration_ms: start.elapsed().as_millis(),
        routes_scanned: graph.routes.len(),
        templates_detected: graph.templates.len(),
        entities_indexed: graph.entities.len(),
        facts_indexed: graph.facts.len(),
        observations_indexed: graph.observations.len(),
        passed,
        failure_reasons,
        counts_by_severity,
        counts_by_status,
        findings: diffed,
    };

    Ok(RunResult { report, graph })
}
