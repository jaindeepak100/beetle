pub mod baseline;
pub mod checks;
pub mod comparability;
pub mod config;
pub mod diff;
pub mod extract;
pub mod ingest;
pub mod ir;
pub mod mcp;
pub mod plugins;
pub mod reporters;
pub mod rules;
pub mod visual;

/// Single source of truth for Beetle's version across CLI, MCP, and SARIF reports.
pub const BEETLE_VERSION: &str = env!("CARGO_PKG_VERSION");

use baseline::{
    apply_baseline_diff_with_policy, count_findings_by_method, evaluate_gate, is_non_suppressible,
    load_baseline, sort_findings_deterministically, GateReport,
};
use chrono::Utc;
use config::BeetleConfig;
use extract::{compile_declarative_rules, extract_page_compiled};
use ingest::{
    discover_static_html, fetch_remote_llms_txt, fetch_remote_robots_rules,
    fetch_remote_sitemap_urls, fetch_safe_live_page_pooled, ingest_json_feed, parse_llms_txt,
    read_static_page, LiveClientPool, LlmsTxtDoc, PagePayload, PersistentRenderer, RobotsRules,
};
use ir::{Finding, GraphContribution, SiteGraph, IR_VERSION};
use plugins::{ingest_librecrawl_json, run_external_plugin};
use rayon::prelude::*;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::Path;
use std::time::Instant;

pub struct RunResult {
    pub report: GateReport,
    pub graph: SiteGraph,
}

#[derive(Debug, Clone, Default)]
pub struct LiveOptions {
    pub crawl: bool,
    pub max_depth: usize,
    pub screenshots_dir: Option<std::path::PathBuf>,
    /// Skip built-in native Rust CDP visual audit only when the caller overrides it with `--visual-cmd`.
    pub skip_native_visual: bool,
}

/// Derive a clean origin URL (`scheme://host[:port]`) from a seed URL when `--base-url` wasn't overridden.
pub fn derive_origin_from_url(raw: &str) -> Option<String> {
    let u = url::Url::parse(raw).ok()?;
    let host = u.host_str()?;
    match u.port() {
        Some(p) => Some(format!("{}://{host}:{p}", u.scheme())),
        None => Some(format!("{}://{host}", u.scheme())),
    }
}

pub fn run_beetle(mode: &str, config: &BeetleConfig, live_urls: &[String]) -> Result<RunResult, String> {
    run_beetle_with_live(mode, config, live_urls, &LiveOptions::default())
}

pub fn run_beetle_with_live(
    mode: &str,
    config: &BeetleConfig,
    live_urls: &[String],
    live_opts: &LiveOptions,
) -> Result<RunResult, String> {
    let start = Instant::now();

    // Auto-derive effective base_url from seed URL in live mode if config still has default example.com
    let mut effective_config = config.clone();
    if mode == "live" && !live_urls.is_empty() && effective_config.base_url == "https://example.com" {
        if let Some(origin) = derive_origin_from_url(&live_urls[0]) {
            effective_config.base_url = origin;
        }
    }

    let mut graph = SiteGraph::new(&effective_config.base_url);
    let mut sitemap_urls = BTreeSet::new();
    let mut robots_rules: Option<RobotsRules> = None;
    let mut llms_txt: Option<LlmsTxtDoc> = None;
    let mut static_root_buf = None;

    // Precompile all declarative regexes & CSS selectors ONCE before parallel/live extraction
    let compiled_rules = compile_declarative_rules(&effective_config);

    if (mode == "live" || mode == "visual") && !live_urls.is_empty() {
        let pool = LiveClientPool::new();
        let seed_origin = url::Url::parse(&live_urls[0])
            .ok()
            .map(|u| u.origin())
            .or_else(|| url::Url::parse(&effective_config.base_url).ok().map(|u| u.origin()));

        // Fetch remote /robots.txt and /llms.txt (applies to both single-URL and --crawl live scans)
        robots_rules =
            fetch_remote_robots_rules(&pool, &live_urls[0], effective_config.allow_localhost);
        llms_txt = fetch_remote_llms_txt(
            &pool,
            &live_urls[0],
            &effective_config.base_url,
            effective_config.allow_localhost,
        );

        let mut queue: VecDeque<(String, usize)> = VecDeque::new();
        let mut queued: BTreeSet<String> = BTreeSet::new();
        for u in live_urls {
            if queued.insert(u.clone()) {
                queue.push_back((u.clone(), 0usize));
            }
        }
        let mut visited: BTreeSet<String> = BTreeSet::new();

        // When --crawl is enabled, also discover same-origin URLs from remote /sitemap.xml
        if live_opts.crawl {
            let remote_sm = fetch_remote_sitemap_urls(
                &pool,
                &live_urls[0],
                effective_config.allow_localhost,
                effective_config.max_pages,
            );
            for sm_u in &remote_sm {
                let same_origin = url::Url::parse(sm_u)
                    .ok()
                    .and_then(|u| seed_origin.as_ref().map(|o| u.origin() == *o))
                    .unwrap_or(false);
                if same_origin && queued.insert(sm_u.clone()) {
                    queue.push_back((sm_u.clone(), 1));
                }
            }
            sitemap_urls = remote_sm;
        }

        // Optional persistent SPA renderer spawned ONCE per crawl (reuses Chromium across all pages!)
        let mut persistent_renderer = match &effective_config.render_cmd {
            Some(cmd) => Some(PersistentRenderer::spawn(cmd)?),
            None => None,
        };

        let make_err_payload = |u: &str, err: String| -> PagePayload {
            let path_part = url::Url::parse(u)
                .map(|p| p.path().to_string())
                .unwrap_or_else(|_| u.to_string());
            PagePayload {
                route_id: format!("route:{path_part}"),
                url: u.to_string(),
                path: path_part,
                html: format!("<html><head><title>Fetch Error</title></head><body>{err}</body></html>"),
                content_hash: "fetch-error".to_string(),
                source_type: ir::SourceType::Live,
                status_code: Some(599),
                redirect_chain: Vec::new(),
                response_headers: BTreeMap::new(),
                source_location: None,
            }
        };

        while !queue.is_empty() && visited.len() < effective_config.max_pages {
            // Pull up to 8 unvisited URLs for bounded concurrent fetching
            let mut batch: Vec<(String, usize)> = Vec::new();
            while batch.len() < 8 && visited.len() + batch.len() < effective_config.max_pages {
                let Some((u, depth)) = queue.pop_front() else {
                    break;
                };
                if visited.insert(u.clone()) {
                    batch.push((u, depth));
                }
            }
            if batch.is_empty() {
                break;
            }

            let results: Vec<(usize, PagePayload, GraphContribution)> =
                if let Some(renderer) = persistent_renderer.as_mut() {
                    // Reuse one persistent browser worker across the batch
                    batch
                        .into_iter()
                        .map(|(u, depth)| {
                            let page = renderer
                                .render_page(
                                    &u,
                                    &effective_config.base_url,
                                    effective_config.allow_localhost,
                                )
                                .unwrap_or_else(|e| make_err_payload(&u, e));
                            let c = extract_page_compiled(&page, &effective_config, &compiled_rules);
                            (depth, page, c)
                        })
                        .collect()
                } else {
                    // Bounded parallel HTTP fetch using pooled keep-alive clients
                    batch
                        .into_par_iter()
                        .map(|(u, depth)| {
                            let page = fetch_safe_live_page_pooled(
                                &pool,
                                &u,
                                &effective_config.base_url,
                                effective_config.allow_localhost,
                            )
                            .unwrap_or_else(|e| make_err_payload(&u, e));
                            let c = extract_page_compiled(&page, &effective_config, &compiled_rules);
                            (depth, page, c)
                        })
                        .collect()
                };

            for (depth, page, c) in results {
                if live_opts.crawl && depth < live_opts.max_depth {
                    if let Some(route) = c.routes.first() {
                        if let Ok(page_u) = url::Url::parse(&page.url) {
                            for href in &route.outgoing_links {
                                if let Ok(mut resolved) = page_u.join(href) {
                                    resolved.set_fragment(None);
                                    let same_origin = seed_origin
                                        .as_ref()
                                        .map(|o| resolved.origin() == *o)
                                        .unwrap_or(true);
                                    if same_origin {
                                        let next_url = resolved.to_string();
                                        if !visited.contains(&next_url) && queued.insert(next_url.clone()) {
                                            queue.push_back((next_url, depth + 1));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                graph.apply_contributions(vec![c]);
            }
        }
    } else if let Some(dir_str) = &effective_config.dir {
        let root = Path::new(dir_str);
        static_root_buf = Some(root.to_path_buf());
        let (files, sm_urls) = discover_static_html(root, effective_config.max_pages);
        sitemap_urls = sm_urls;

        let robots_path = root.join("robots.txt");
        if robots_path.exists() {
            if let Ok(txt) = fs::read_to_string(&robots_path) {
                let parsed = RobotsRules::parse(&txt);
                if !parsed.is_empty() {
                    robots_rules = Some(parsed);
                }
            }
        }

        let llms_path = root.join("llms.txt");
        if llms_path.exists() {
            if let Ok(txt) = fs::read_to_string(&llms_path) {
                llms_txt = Some(parse_llms_txt(
                    &txt,
                    &effective_config.base_url,
                    ir::SourceType::Build,
                ));
            }
        }

        // Native static JSON data feeds ([[json_feeds]]) for HTML <-> JSON/API drift detection
        for feed_rule in &effective_config.json_feeds {
            match ingest_json_feed(root, feed_rule) {
                Ok(c) => graph.apply_contributions(vec![c]),
                Err(err) => eprintln!("[beetle json_feed warning] {err}"),
            }
        }

        // Parallel streaming extraction via Rayon — each thread parses 1 HTML doc, extracts IR, drops DOM!
        let contributions: Vec<GraphContribution> = files
            .par_iter()
            .filter_map(|file| {
                let page = read_static_page(root, file, &effective_config.base_url)?;
                Some(extract_page_compiled(&page, &effective_config, &compiled_rules))
            })
            .collect();

        graph.apply_contributions(contributions);
    }

    // Run universal stdin/stdout external domain plugins (Python / Node / Go / Bash)
    let mut plugin_findings: Vec<Finding> = Vec::new();
    let plugins_allowed = effective_config.allow_plugins
        || std::env::var("BEETLE_ALLOW_PLUGINS").ok().as_deref() == Some("1");
    if !effective_config.plugins.is_empty() && !plugins_allowed {
        eprintln!(
            "[beetle security] Skipping {} plugin(s) from beetle.toml (set BEETLE_ALLOW_PLUGINS=1 to trust and execute external plugins).",
            effective_config.plugins.len()
        );
    } else {
        for cmd in &effective_config.plugins {
            match run_external_plugin(cmd, effective_config.dir.as_deref(), &effective_config.base_url) {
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
    }

    // Native pure-Rust CDP visual & runtime audit when mode == "visual" (zero Node.js / Playwright!)
    // Cap default visual crawl to 25 routes so `beetle visual ./public` never hangs for hours on large sites.
    if mode == "visual" && !live_opts.skip_native_visual {
        let max_visual_routes = if effective_config.max_pages == 5000 {
            25
        } else {
            effective_config.max_pages.max(1)
        };
        match visual::run_native_visual_audit(
            static_root_buf.as_deref(),
            live_urls,
            max_visual_routes,
            live_opts.screenshots_dir.as_deref(),
            effective_config.allow_localhost,
        ) {
            Ok(vf) => plugin_findings.extend(vf),
            Err(err) => return Err(format!("Native visual audit failed: {err}")),
        }
    }

    // Optional LibreCrawl JSON ingestion
    if let Some(lc_path) = &effective_config.librecrawl_json_path {
        let lc_findings = ingest_librecrawl_json(Path::new(lc_path))?;
        plugin_findings.extend(lc_findings);
    }

    graph.finalize_links();

    // Run all native Rust checkers
    let mut raw_findings = checks::run_all_checks(
        &graph,
        &effective_config,
        &sitemap_urls,
        static_root_buf.as_deref(),
        robots_rules.as_ref(),
        llms_txt.as_ref(),
    );
    raw_findings.extend(plugin_findings);

    // Enforce canonical DetectionMethod from rules.rs for built-in rules (preserving custom plugin methods)
    for f in &mut raw_findings {
        let spec = rules::rule_spec(&f.rule_id);
        if spec.id != "general" {
            f.detection_method = spec.default_method;
        }
    }

    // Deduplicate by stable fingerprint
    let mut dedup: BTreeMap<String, Finding> = BTreeMap::new();
    for f in raw_findings {
        dedup.entry(f.fingerprint.clone()).or_insert(f);
    }
    let unique: Vec<Finding> = dedup.into_values().collect();

    let base_path = effective_config.baseline_path.as_deref().map(Path::new);
    let baseline = load_baseline(base_path)?;
    let (mut diffed, guard_reasons) =
        apply_baseline_diff_with_policy(unique, baseline.as_ref(), &effective_config.gate);
    if !effective_config.gate.ignore_rules.is_empty() {
        let ignored: BTreeSet<&str> = effective_config
            .gate
            .ignore_rules
            .iter()
            .map(|s| s.as_str())
            .collect();
        for f in &mut diffed {
            if ignored.contains(f.rule_id.as_str())
                && f.status != ir::FindingStatus::Resolved
                && !is_non_suppressible(&f.rule_id, &effective_config.gate)
            {
                f.status = ir::FindingStatus::Suppressed;
            }
        }
    }
    sort_findings_deterministically(&mut diffed);

    let (mut passed, mut failure_reasons, counts_by_severity, counts_by_status) =
        evaluate_gate(&diffed, &effective_config.gate, baseline.is_some());
    if !guard_reasons.is_empty() {
        passed = false;
        failure_reasons.extend(guard_reasons);
    }
    let counts_by_method = count_findings_by_method(&diffed);

    let report = GateReport {
        ir_version: IR_VERSION.to_string(),
        base_url: effective_config.base_url.clone(),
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
        counts_by_method,
        findings: diffed,
    };

    Ok(RunResult { report, graph })
}
