use beetle_site::baseline::{load_baseline, save_baseline};
use beetle_site::config::BeetleConfig;
use beetle_site::mcp::run_mcp_stdio;
use beetle_site::reporters::{
    format_agent_manifest_with_source_map, format_json, format_junit, format_markdown, format_sarif,
};
use beetle_site::{run_beetle, run_beetle_with_live, LiveOptions};
use clap::{Parser, Subcommand};
use std::fs;
use std::path::{Path, PathBuf};
use std::process;

#[derive(Parser)]
#[command(name = "beetle", version = "0.3.0", about = "Open-source Website Integrity Engine (Rust)")]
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
        json: bool,
        #[arg(long)]
        sarif: bool,
        #[arg(long)]
        junit: bool,
        #[arg(long)]
        agent: bool,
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
        json: bool,
        #[arg(long)]
        sarif: bool,
        #[arg(long)]
        junit: bool,
        #[arg(long)]
        agent: bool,
    },
    /// Save or update beetle-baseline.json from current scan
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
    },
    /// Inspect serialized SiteGraph IR or a single entity
    Graph {
        dir: Option<String>,
        #[arg(long)]
        config: Option<PathBuf>,
        #[arg(long)]
        entity: Option<String>,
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
) {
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
        Commands::Fast { dir, config, base_url, baseline, max_pages, json, sarif, junit, agent } => {
            let cfg = load_and_override(config, dir, base_url, baseline, max_pages);
            match run_beetle("fast", &cfg, &[]) {
                Ok(res) => emit_report(&res.report, &cfg, json, sarif, junit, agent),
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
            let opts = LiveOptions { crawl, max_depth, screenshots_dir: None };
            match run_beetle_with_live("live", &cfg, &urls, &opts) {
                Ok(res) => emit_report(&res.report, &cfg, json, sarif, junit, agent),
                Err(e) => {
                    eprintln!("Beetle error: {e}");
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
            if let Some(vc) = visual_cmd {
                if !cfg.plugins.contains(&vc) {
                    cfg.plugins.push(vc);
                }
            }
            let opts = LiveOptions {
                crawl: false,
                max_depth: 1,
                screenshots_dir: screenshots,
            };
            let res = run_beetle_with_live("visual", &cfg, &urls, &opts);
            match res {
                Ok(r) => {
                    emit_report(&r.report, &cfg, json, sarif, junit, agent);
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
        Commands::Gate { dir, config, base_url, baseline, max_pages, json, sarif, junit, agent } => {
            let cfg = load_and_override(config, dir, base_url, baseline, max_pages);
            match run_beetle("fast", &cfg, &[]) {
                Ok(res) => {
                    emit_report(&res.report, &cfg, json, sarif, junit, agent);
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
        Commands::Baseline { dir, config, base_url, baseline, max_pages } => {
            let cfg = load_and_override(config, dir, base_url, baseline, max_pages);
            let b_path = cfg.baseline_path.clone().unwrap_or_else(|| "./beetle-baseline.json".to_string());
            match run_beetle("fast", &cfg, &[]) {
                Ok(res) => {
                    let existing = load_baseline(Some(Path::new(&b_path))).unwrap_or(None);
                    match save_baseline(Path::new(&b_path), &res.report.findings, existing.as_ref()) {
                        Ok(saved) => println!("Saved Beetle baseline ({} entries) to {b_path}", saved.entries.len()),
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
        Commands::Graph { dir, config, entity } => {
            let cfg = load_and_override(config, dir, None, None, None);
            match run_beetle("fast", &cfg, &[]) {
                Ok(res) => {
                    if let Some(eid) = entity {
                        let ent = res.graph.entities.get(&eid);
                        let facts = res.graph.get_facts_by_entity(&eid);
                        println!("{}", serde_json::to_string_pretty(&serde_json::json!({ "entity": ent, "facts": facts })).unwrap());
                    } else {
                        println!("{}", serde_json::to_string_pretty(&res.graph).unwrap());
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
