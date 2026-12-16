use beetle_site::baseline::{compute_baseline_growth, load_baseline, save_baseline};
use beetle_site::config::BeetleConfig;
use beetle_site::diff::run_beetle_diff;
use beetle_site::mcp::run_mcp_stdio;
use beetle_site::reporters::{
    format_agent_manifest_with_source_map, format_json, format_junit, format_llm, format_markdown,
    format_sarif,
};
use beetle_site::{run_beetle, run_beetle_with_live, LiveOptions};
use clap::{Parser, Subcommand};
use std::fs;
use std::path::{Path, PathBuf};
use std::process;

#[derive(Parser)]
#[command(name = "beetle", version = beetle_site::BEETLE_VERSION, about = "Open-source Website Integrity Engine (Rust)")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Create a starter beetle.toml configuration
    Init,
    /// Run fast parallel static SiteGraph, Comparability, GSC, link & HTML checks
    Fast {
        dir: Option<String>,
        #[arg(long)]
        config: Option<PathBuf>,
        #[arg(long)]
        base_url: Option<String>,
        #[arg(long)]
        baseline: Option<String>,
        #[arg(long)]
        max_pages: Option<usize>,
        #[arg(long)]
        mechanical_only: bool,
        #[arg(long)]
        json: bool,
        #[arg(long)]
        sarif: bool,
        #[arg(long)]
        junit: bool,
        #[arg(long)]
        agent: bool,
        /// Output format: markdown, json, sarif, junit, agent, or llm
        #[arg(long)]
        format: Option<String>,
    },
    /// Run SSRF-hardened live HTTP checks (+ optional LibreCrawl JSON ingest)
    Live {
        #[arg(long)]
        url: String,
        #[arg(long)]
        config: Option<PathBuf>,
        #[arg(long)]
        base_url: Option<String>,
        #[arg(long)]
        allow_localhost: bool,
        #[arg(long)]
        crawl: bool,
        #[arg(long, default_value_t = 2)]
        max_depth: usize,
        #[arg(long)]
        max_pages: Option<usize>,
        #[arg(long)]
        render_cmd: Option<String>,
        #[arg(long)]
        librecrawl_json: Option<String>,
        #[arg(long)]
        json: bool,
        #[arg(long)]
        sarif: bool,
        #[arg(long)]
        junit: bool,
        #[arg(long)]
        agent: bool,
        /// Output format: markdown, json, sarif, junit, agent, or llm
        #[arg(long)]
        format: Option<String>,
    },
    /// Measure Core Web Vitals (TTFB, FCP, LCP, CLS, Transfer KB, Speed Score) via native zero-dep Chrome CDP
    Perf {
        /// One or more URLs to measure (comma-separated or multiple args)
        #[arg(required = true)]
        urls: Vec<String>,
        /// Use desktop viewport (1280x800) instead of mobile (390x844)
        #[arg(long)]
        desktop: bool,
        /// Emulate Slow-4G network (1.6 Mbps, 150ms RTT) + 4x CPU throttling
        #[arg(long)]
        throttle_4g: bool,
        #[arg(long)]
        allow_localhost: bool,
        /// Output format: text or json
        #[arg(long, default_value = "text")]
        format: String,
    },
    /// Run native pure-Rust CDP visual & runtime checks (JS route discovery, live assets/fonts, dead buttons, computed CSS, CLS, multi-viewport responsive)
    Visual {
        dir: Option<String>,
        #[arg(long)]
        url: Option<String>,
        #[arg(long)]
        config: Option<PathBuf>,
        #[arg(long)]
        base_url: Option<String>,
        #[arg(long)]
        allow_localhost: bool,
        #[arg(long)]
        max_routes: Option<usize>,
        #[arg(long)]
        screenshots: Option<PathBuf>,
        #[arg(long)]
        visual_cmd: Option<String>,
        #[arg(long)]
        json: bool,
        #[arg(long)]
        sarif: bool,
        #[arg(long)]
        junit: bool,
        #[arg(long)]
        agent: bool,
        /// Output format: markdown, json, sarif, junit, agent, or llm
        #[arg(long)]
        format: Option<String>,
    },
    /// Run full configured integrity gate & exit non-zero on policy failure
    Gate {
        dir: Option<String>,
        #[arg(long)]
        config: Option<PathBuf>,
        #[arg(long)]
        base_url: Option<String>,
        #[arg(long)]
        baseline: Option<String>,
        #[arg(long)]
        max_pages: Option<usize>,
        #[arg(long)]
        mechanical_only: bool,
        #[arg(long)]
        json: bool,
        #[arg(long)]
        sarif: bool,
        #[arg(long)]
        junit: bool,
        #[arg(long)]
        agent: bool,
        /// Output format: markdown, json, sarif, junit, agent, or llm
        #[arg(long)]
        format: Option<String>,
    },
    /// Differential SiteGraph oracle: compare any two targets (sitegraph.json snapshot, build dir, or live URL)
    Diff {
        /// Reference oracle: saved sitegraph.json, previous build dir, or live prod URL
        reference: String,
        /// Candidate to verify: new build dir, saved sitegraph.json, or preview/staging URL
        candidate: String,
        #[arg(long)]
        config: Option<PathBuf>,
        #[arg(long)]
        allow_localhost: bool,
        #[arg(long, default_value_t = 2)]
        max_depth: usize,
        #[arg(long)]
        max_pages: Option<usize>,
        /// Exit non-zero if any differential regression finding is detected
        #[arg(long)]
        fail_on_diff: bool,
        #[arg(long)]
        json: bool,
        #[arg(long)]
        sarif: bool,
        #[arg(long)]
        junit: bool,
        #[arg(long)]
        agent: bool,
        /// Output format: markdown, json, sarif, junit, agent, or llm
        #[arg(long)]
        format: Option<String>,
    },
    /// Save or update beetle-baseline.json from current scan (with anti-cheating growth guard)
    Baseline {
        dir: Option<String>,
        #[arg(long)]
        config: Option<PathBuf>,
        #[arg(long)]
        base_url: Option<String>,
        #[arg(long)]
        baseline: Option<String>,
        #[arg(long)]
        max_pages: Option<usize>,
        /// Override gate.max_baseline_growth protection when intentionally re-baselining
        #[arg(long)]
        force: bool,
    },
    /// Inspect serialized SiteGraph IR, save a snapshot (--out), or inspect a single entity
    Graph {
        dir: Option<String>,
        #[arg(long)]
        config: Option<PathBuf>,
        #[arg(long)]
        entity: Option<String>,
        /// Write serialized SiteGraph JSON snapshot to a file (for `beetle diff <snapshot> ./dist`)
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Show full evidence, provenance, and remediation for one finding ID or rule
    Explain {
        finding_id: String,
        dir: Option<String>,
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// Run offline stdio MCP server (JSON-RPC 2.0) for Claude Code, Cursor, Windsurf, and coding agents
    Mcp,
}

fn load_and_override(
    config_path: Option<PathBuf>,
    dir: Option<String>,
    base_url: Option<String>,
    baseline: Option<String>,
    max_pages: Option<usize>,
) -> BeetleConfig {
    let mut cfg = match BeetleConfig::load(config_path.as_deref()) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Beetle config error: {e}");
            process::exit(1);
        }
    };
    if let Some(d) = dir {
        cfg.dir = Some(d);
    }
    if let Some(b) = base_url {
        cfg.base_url = b;
    }
    if let Some(bl) = baseline {
        cfg.baseline_path = Some(bl);
    }
    if let Some(m) = max_pages {
        cfg.max_pages = m;
    }
    cfg
}

fn emit_report(
    report: &beetle_site::baseline::GateReport,
    cfg: &BeetleConfig,
    json: bool,
    sarif: bool,
    junit: bool,
    agent: bool,
    format: Option<&str>,
) {
    match format.map(|s| s.to_ascii_lowercase()).as_deref() {
        Some("json") => print!("{}", format_json(report)),
        Some("sarif") => print!("{}", format_sarif(report)),
        Some("junit") => print!("{}", format_junit(report)),
        Some("agent") => print!("{}", format_agent_manifest_with_source_map(report, &cfg.source_map)),
        Some("llm") => print!("{}", format_llm(report, &cfg.source_map)),
        Some("markdown") | Some("md") => print!("{}", format_markdown(report)),
        _ => {
            if json {
                print!("{}", format_json(report));
            } else if sarif {
                print!("{}", format_sarif(report));
            } else if junit {
                print!("{}", format_junit(report));
            } else if agent {
                print!("{}", format_agent_manifest_with_source_map(report, &cfg.source_map));
            } else {
                print!("{}", format_markdown(report));
            }
        }
    }
}

fn main() {
    let cli = Cli::parse();
    match cli.command {
        Commands::Init => {
            let p = Path::new("beetle.toml");
            if p.exists() {
                eprintln!("beetle.toml already exists.");
                process::exit(1);
            }
            let template = r#"dir = "./public"
base_url = "https://example.com"
baseline_path = "./beetle-baseline.json"
max_pages = 5000
check_static_links = true

[gate]
fail_on = ["P0"]
fail_on_new_findings = false
fail_on_regression = true
"#;
            fs::write(p, template).expect("write beetle.toml");
            println!("Created beetle.toml");
        }
        Commands::Fast {
            dir,
            config,
            base_url,
            baseline,
            max_pages,
            mechanical_only,
            json,
            sarif,
            junit,
            agent,
            format,
        } => {
            let mut cfg = load_and_override(config, dir, base_url, baseline, max_pages);
            if mechanical_only {
                cfg.gate.mechanical_only = true;
            }
            match run_beetle("fast", &cfg, &[]) {
                Ok(res) => emit_report(&res.report, &cfg, json, sarif, junit, agent, format.as_deref()),
                Err(e) => {
                    eprintln!("Beetle error: {e}");
                    process::exit(1);
                }
            }
        }
        Commands::Live {
            url,
            config,
            base_url,
            allow_localhost,
            crawl,
            max_depth,
            max_pages,
            render_cmd,
            librecrawl_json,
            json,
            sarif,
            junit,
            agent,
            format,
        } => {
            let urls: Vec<String> = url
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            let effective_base = base_url.or_else(|| {
                urls.first()
                    .and_then(|u| beetle_site::derive_origin_from_url(u))
            });
            let mut cfg = load_and_override(config, None, effective_base, None, max_pages);
            cfg.allow_localhost = allow_localhost;
            if let Some(rc) = render_cmd {
                cfg.render_cmd = Some(rc);
            }
            if let Some(lc) = librecrawl_json {
                cfg.librecrawl_json_path = Some(lc);
            }
            let opts = LiveOptions { crawl, max_depth, screenshots_dir: None, skip_native_visual: false };
            match run_beetle_with_live("live", &cfg, &urls, &opts) {
                Ok(res) => emit_report(&res.report, &cfg, json, sarif, junit, agent, format.as_deref()),
                Err(e) => {
                    eprintln!("Beetle error: {e}");
                    process::exit(1);
                }
            }
        }
        Commands::Perf {
            urls,
            desktop,
            throttle_4g,
            allow_localhost,
            format,
        } => {
            let expanded: Vec<String> = urls
                .iter()
                .flat_map(|u| u.split(','))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            match beetle_site::visual::run_native_perf_audit(&expanded, !desktop, throttle_4g, allow_localhost) {
                Ok(rows) => {
                    if format == "json" {
                        println!("{}", serde_json::to_string_pretty(&rows).unwrap());
                    } else {
                        let profile = match (!desktop, throttle_4g) {
                            (true, true) => "Mobile · Slow 4G (1.6 Mbps, 4x CPU)",
                            (true, false) => "Mobile · Unthrottled (use --throttle-4g for Slow 4G)",
                            (false, true) => "Desktop · Slow 4G",
                            (false, false) => "Desktop · Unthrottled",
                        };
                        println!("Beetle Speed Check — {profile}");
                        println!("Measures: Server reply (TTFB) · First paint (FCP) · Main content visible (LCP) · Layout jump (CLS) · Download size\n");
                        println!(
                            "{:<38} | {:>6} | {:>7} | {:>7} | {:>7} | {:>5} | {:>7} | {}",
                            "Page", "Score", "Server", "1stPnt", "Main", "Jump", "Size", "Status"
                        );
                        println!("{}", "-".repeat(110));
                        for r in &rows {
                            let flag_s = if r.flags.is_empty() { "Fast (OK)".to_string() } else { r.flags.join(", ") };
                            let p = if r.path.len() > 38 { format!("{}…", &r.path[..37]) } else { r.path.clone() };
                            println!(
                                "{:<38} | {:>3}/100 | {:>5.0}ms | {:>5.0}ms | {:>5.0}ms | {:>5.3} | {:>5.0}KB | {}",
                                p, r.speed_score, r.ttfb_ms, r.fcp_ms, r.lcp_ms, r.cls, r.transfer_kb, flag_s
                            );
                        }
                    }
                }
                Err(e) => {
                    eprintln!("Beetle perf error: {e}");
                    process::exit(1);
                }
            }
        }
        Commands::Visual {
            dir,
            url,
            config,
            base_url,
            allow_localhost,
            max_routes,
            screenshots,
            visual_cmd,
            json,
            sarif,
            junit,
            agent,
            format,
        } => {
            let urls: Vec<String> = url
                .as_deref()
                .map(|u| {
                    u.split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            let effective_base = base_url.or_else(|| {
                urls.first()
                    .and_then(|u| beetle_site::derive_origin_from_url(u))
            });
            let mut cfg = load_and_override(config, dir, effective_base, None, max_routes);
            cfg.allow_localhost = allow_localhost;
            let skip_native_visual = visual_cmd.is_some();
            if let Some(vc) = visual_cmd {
                if !cfg.plugins.contains(&vc) {
                    cfg.plugins.push(vc);
                }
            }
            let opts = LiveOptions {
                crawl: false,
                max_depth: 1,
                screenshots_dir: screenshots,
                skip_native_visual,
            };
            let res = run_beetle_with_live("visual", &cfg, &urls, &opts);
            match res {
                Ok(r) => {
                    emit_report(&r.report, &cfg, json, sarif, junit, agent, format.as_deref());
                    if !r.report.passed {
                        process::exit(2);
                    }
                }
                Err(e) => {
                    eprintln!("Beetle visual error: {e}");
                    process::exit(1);
                }
            }
        }
        Commands::Gate {
            dir,
            config,
            base_url,
            baseline,
            max_pages,
            mechanical_only,
            json,
            sarif,
            junit,
            agent,
            format,
        } => {
            let mut cfg = load_and_override(config, dir, base_url, baseline, max_pages);
            if mechanical_only {
                cfg.gate.mechanical_only = true;
            }
            match run_beetle("fast", &cfg, &[]) {
                Ok(res) => {
                    emit_report(&res.report, &cfg, json, sarif, junit, agent, format.as_deref());
                    if !res.report.passed {
                        process::exit(2);
                    }
                }
                Err(e) => {
                    eprintln!("Beetle error: {e}");
                    process::exit(1);
                }
            }
        }
        Commands::Diff {
            reference,
            candidate,
            config,
            allow_localhost,
            max_depth,
            max_pages,
            fail_on_diff,
            json,
            sarif,
            junit,
            agent,
            format,
        } => {
            let mut cfg = load_and_override(config, None, None, None, max_pages);
            cfg.allow_localhost = allow_localhost;
            let opts = LiveOptions {
                crawl: true,
                max_depth,
                screenshots_dir: None,
                skip_native_visual: false,
            };
            match run_beetle_diff(&reference, &candidate, &cfg, &opts) {
                Ok(diff_res) => {
                    emit_report(&diff_res.report, &cfg, json, sarif, junit, agent, format.as_deref());
                    if !diff_res.report.passed
                        || (fail_on_diff && !diff_res.report.findings.is_empty())
                    {
                        process::exit(2);
                    }
                }
                Err(e) => {
                    eprintln!("Beetle diff error: {e}");
                    process::exit(1);
                }
            }
        }
        Commands::Baseline {
            dir,
            config,
            base_url,
            baseline,
            max_pages,
            force,
        } => {
            let cfg = load_and_override(config, dir, base_url, baseline, max_pages);
            let b_path = cfg.baseline_path.clone().unwrap_or_else(|| "./beetle-baseline.json".to_string());
            match run_beetle("fast", &cfg, &[]) {
                Ok(res) => {
                    let existing = load_baseline(Some(Path::new(&b_path))).unwrap_or(None);
                    let growth = compute_baseline_growth(&res.report.findings, existing.as_ref());
                    if let Some(max_growth) = cfg.gate.max_baseline_growth {
                        if existing.is_some() && growth.added_entries > max_growth && !force {
                            eprintln!(
                                "Anti-cheating baseline guard: refusing to add {} new finding(s) into {b_path} (limit gate.max_baseline_growth = {max_growth}). Fix the regressions or pass --force if intentionally re-baselining.",
                                growth.added_entries
                            );
                            process::exit(2);
                        }
                    }
                    match save_baseline(Path::new(&b_path), &res.report.findings, existing.as_ref()) {
                        Ok(saved) => println!(
                            "Saved Beetle baseline ({} entries; +{} new, -{} resolved, {} suppressed) to {b_path}",
                            saved.entries.len(),
                            growth.added_entries,
                            growth.resolved_entries,
                            growth.suppressed_entries
                        ),
                        Err(e) => {
                            eprintln!("Beetle error: {e}");
                            process::exit(1);
                        }
                    }
                }
                Err(e) => {
                    eprintln!("Beetle error: {e}");
                    process::exit(1);
                }
            }
        }
        Commands::Graph { dir, config, entity, out } => {
            let cfg = load_and_override(config, dir, None, None, None);
            match run_beetle("fast", &cfg, &[]) {
                Ok(res) => {
                    let serialized = if let Some(eid) = entity {
                        let ent = res.graph.entities.get(&eid);
                        let facts = res.graph.get_facts_by_entity(&eid);
                        serde_json::to_string_pretty(&serde_json::json!({ "entity": ent, "facts": facts })).unwrap()
                    } else {
                        serde_json::to_string_pretty(&res.graph).unwrap()
                    };
                    if let Some(out_path) = out {
                        if let Some(parent) = out_path.parent() {
                            if !parent.as_os_str().is_empty() {
                                let _ = fs::create_dir_all(parent);
                            }
                        }
                        if let Err(e) = fs::write(&out_path, format!("{serialized}\n")) {
                            eprintln!("Failed writing SiteGraph to {}: {e}", out_path.display());
                            process::exit(1);
                        }
                        println!(
                            "Saved SiteGraph snapshot ({} routes, {} entities, {} facts) to {}",
                            res.graph.routes.len(),
                            res.graph.entities.len(),
                            res.graph.facts.len(),
                            out_path.display()
                        );
                    } else {
                        println!("{serialized}");
                    }
                }
                Err(e) => {
                    eprintln!("Beetle error: {e}");
                    process::exit(1);
                }
            }
        }
        Commands::Explain { finding_id, dir, config } => {
            let cfg = load_and_override(config, dir, None, None, None);
            match run_beetle("fast", &cfg, &[]) {
                Ok(res) => {
                    if let Some(f) = res.report.findings.iter().find(|f| {
                        f.id == finding_id || f.fingerprint == finding_id || f.rule_id == finding_id
                    }) {
                        println!("{}", serde_json::to_string_pretty(f).unwrap());
                    } else {
                        eprintln!("No finding matched \"{finding_id}\" (resolved or not present).");
                    }
                }
                Err(e) => {
                    eprintln!("Beetle error: {e}");
                    process::exit(1);
                }
            }
        }
        Commands::Mcp => {
            if let Err(e) = run_mcp_stdio() {
                eprintln!("Beetle MCP error: {e}");
                process::exit(1);
            }
        }
    }
}
