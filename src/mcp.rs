use crate::config::BeetleConfig;
use crate::diff::run_beetle_diff;
use crate::reporters::format_agent_manifest_with_source_map;
use crate::{derive_origin_from_url, run_beetle, run_beetle_with_live, LiveOptions, RunResult};
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::path::Path;

/// Session-scoped in-memory cache so calling `beetle_gate` followed by `beetle_explain`
/// and `beetle_graph` reuses the already-computed SiteGraph & findings instead of re-parsing.
#[derive(Default)]
pub struct McpSessionCache {
    last_key: Option<String>,
    last_cfg: Option<BeetleConfig>,
    last_run: Option<RunResult>,
}

impl McpSessionCache {
    pub fn new() -> Self {
        Self::default()
    }

    fn get_or_run(
        &mut self,
        args: &Value,
        force_refresh: bool,
    ) -> Result<(&BeetleConfig, &RunResult), String> {
        let dir = args.get("dir").and_then(|v| v.as_str());
        let url_arg = args.get("url").and_then(|v| v.as_str());
        let base_url = args.get("base_url").and_then(|v| v.as_str());
        let config_path = args.get("config").and_then(|v| v.as_str());
        let baseline = args.get("baseline").and_then(|v| v.as_str());
        let crawl = args.get("crawl").and_then(|v| v.as_bool()).unwrap_or(false);
        let max_depth = args
            .get("max_depth")
            .and_then(|v| v.as_u64())
            .map(|n| n as usize)
            .unwrap_or(2);
        let allow_localhost_arg = args.get("allow_localhost").and_then(|v| v.as_bool());
        let allow_plugins = args
            .get("allow_plugins")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let refresh = force_refresh
            || args.get("refresh").and_then(|v| v.as_bool()).unwrap_or(false);

        if dir.is_none() && url_arg.is_none() {
            return Err("Provide either `dir` (static build directory) or `url` (live / localhost dev server URL).".to_string());
        }

        let dir_mtime = dir
            .and_then(|d| std::fs::metadata(d).ok())
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let cache_key = format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{:?}|{}",
            dir.unwrap_or(""),
            dir_mtime,
            url_arg.unwrap_or(""),
            base_url.unwrap_or(""),
            config_path.unwrap_or(""),
            baseline.unwrap_or(""),
            crawl,
            max_depth,
            allow_localhost_arg,
            allow_plugins
        );

        let cache_hit = !refresh && self.last_key.as_deref() == Some(cache_key.as_str());
        if !cache_hit {
            let mut cfg = BeetleConfig::load(config_path.map(Path::new))?;
            // Keep readOnlyHint: true truthful in untrusted repos unless plugins are explicitly opted in
            if !allow_plugins {
                cfg.plugins.clear();
                cfg.render_cmd = None;
            }
            if let Some(d) = dir {
                cfg.dir = Some(d.to_string());
            }
            if let Some(b) = base_url {
                cfg.base_url = b.to_string();
            }
            if let Some(bl) = baseline {
                cfg.baseline_path = Some(bl.to_string());
            }

            let run = if let Some(u_str) = url_arg {
                let urls: Vec<String> = u_str
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                if base_url.is_none() {
                    if let Some(origin) = urls.first().and_then(|u| derive_origin_from_url(u)) {
                        cfg.base_url = origin;
                    }
                }
                cfg.allow_localhost = allow_localhost_arg.unwrap_or(false);
                run_beetle_with_live(
                    "live",
                    &cfg,
                    &urls,
                    &LiveOptions {
                        crawl,
                        max_depth,
                        screenshots_dir: None,
                        skip_native_visual: false,
                    },
                )?
            } else {
                run_beetle("fast", &cfg, &[])?
            };

            self.last_key = Some(cache_key);
            self.last_cfg = Some(cfg);
            self.last_run = Some(run);
        }

        Ok((
            self.last_cfg.as_ref().unwrap(),
            self.last_run.as_ref().unwrap(),
        ))
    }
}

/// Stateless convenience wrapper (used by single-shot tests).
pub fn handle_mcp_request(req: &Value) -> Option<Value> {
    let mut cache = McpSessionCache::new();
    handle_mcp_request_with_cache(req, &mut cache)
}

/// Handle a single JSON-RPC 2.0 MCP request with session-level SiteGraph caching.
pub fn handle_mcp_request_with_cache(req: &Value, cache: &mut McpSessionCache) -> Option<Value> {
    let id_val = req.get("id")?.clone();
    let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");

    let read_only_annotations = json!({
        "readOnlyHint": true,
        "destructiveHint": false,
        "idempotentHint": true,
        "openWorldHint": false
    });

    match method {
        "initialize" => Some(json!({
            "jsonrpc": "2.0",
            "id": id_val,
            "result": {
                "protocolVersion": "2024-11-05",
                "capabilities": {
                    "tools": {}
                },
                "serverInfo": {
                    "name": "beetle",
                    "version": crate::BEETLE_VERSION
                }
            }
        })),
        "ping" => Some(json!({
            "jsonrpc": "2.0",
            "id": id_val,
            "result": {}
        })),
        "tools/list" => Some(json!({
            "jsonrpc": "2.0",
            "id": id_val,
            "result": {
                "tools": [
                    {
                        "name": "beetle_gate",
                        "description": "Run Beetle's Website Integrity Gate against a static build directory (`dir`) or live/localhost dev server (`url`) and return a compact, source-mapped fix manifest.",
                        "annotations": read_only_annotations,
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "dir": { "type": "string", "description": "Path to static build directory (e.g. ./dist or ./public)" },
                                "url": { "type": "string", "description": "Live or local dev-server URL (e.g. http://localhost:3000)" },
                                "crawl": { "type": "boolean", "description": "Follow same-origin internal links & sitemap in live mode" },
                                "max_depth": { "type": "integer", "description": "Max BFS crawl depth in live mode (default 2)" },
                                "allow_localhost": { "type": "boolean", "description": "Allow scanning localhost/127.0.0.1 dev servers" },
                                "base_url": { "type": "string", "description": "Optional canonical base URL" },
                                "config": { "type": "string", "description": "Optional path to beetle.toml" },
                                "baseline": { "type": "string", "description": "Optional path to beetle-baseline.json" },
                                "allow_plugins": { "type": "boolean", "description": "Opt-in to running configured plugins/render_cmd from beetle.toml (default false for read-only safety)" },
                                "refresh": { "type": "boolean", "description": "Bypass session cache and force a fresh scan" }
                            }
                        }
                    },
                    {
                        "name": "beetle_explain",
                        "description": "Return full evidence, provenance, affected routes, and remediation for a finding ID, fingerprint, or rule_id (reuses cached SiteGraph when available).",
                        "annotations": read_only_annotations,
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "dir": { "type": "string", "description": "Path to static build directory" },
                                "url": { "type": "string", "description": "Live or local dev-server URL" },
                                "finding_id": { "type": "string", "description": "Finding ID (fnd:...), fingerprint, or rule_id" },
                                "config": { "type": "string", "description": "Optional path to beetle.toml" },
                                "refresh": { "type": "boolean", "description": "Force fresh scan instead of cached result" }
                            },
                            "required": ["finding_id"]
                        }
                    },
                    {
                        "name": "beetle_graph",
                        "description": "Query Beetle's SiteGraph IR summary or inspect all facts and observations for one entity_id (reuses cached SiteGraph when available).",
                        "annotations": read_only_annotations,
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "dir": { "type": "string", "description": "Path to static build directory" },
                                "url": { "type": "string", "description": "Live or local dev-server URL" },
                                "entity": { "type": "string", "description": "Optional entity_id to inspect (e.g. product:pro-plan)" },
                                "config": { "type": "string", "description": "Optional path to beetle.toml" },
                                "refresh": { "type": "boolean", "description": "Force fresh scan instead of cached result" }
                            }
                        }
                    },
                    {
                        "name": "beetle_diff",
                        "description": "Differential SiteGraph oracle: compare any two targets (saved sitegraph.json snapshot, static build directory, or live URL) to detect dropped routes, canonical/noindex flips, and mutated entity facts.",
                        "annotations": read_only_annotations,
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "reference": { "type": "string", "description": "Reference oracle: sitegraph.json snapshot, previous build dir, or live URL" },
                                "candidate": { "type": "string", "description": "Candidate to verify: new build dir, sitegraph.json snapshot, or preview URL" },
                                "config": { "type": "string", "description": "Optional path to beetle.toml" },
                                "allow_localhost": { "type": "boolean", "description": "Allow localhost/127.0.0.1 URLs" },
                                "max_depth": { "type": "integer", "description": "Max crawl depth if a target is a live URL (default 2)" }
                            },
                            "required": ["reference", "candidate"]
                        }
                    },
                    {
                        "name": "beetle_perf",
                        "description": "Measure Core Web Vitals (TTFB, FCP, LCP, CLS, Transfer KB, 0-100 Speed Score) on one or more URLs via native Chrome CDP.",
                        "annotations": { "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": true },
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "urls": { "type": "array", "items": { "type": "string" }, "description": "List of URLs to benchmark" },
                                "desktop": { "type": "boolean", "description": "Use desktop viewport (1280x800) instead of mobile (390x844)" },
                                "throttle_4g": { "type": "boolean", "description": "Emulate Slow-4G network + 4x CPU throttling" },
                                "allow_localhost": { "type": "boolean", "description": "Explicitly allow localhost URLs" }
                            },
                            "required": ["urls"]
                        }
                    }
                ]
            }
        })),
        "tools/call" => {
            let params = req.get("params").cloned().unwrap_or(json!({}));
            let tool_name = params.get("name").and_then(|n| n.as_str()).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            let res = dispatch_tool(tool_name, &args, cache);
            match res {
                Ok(text) => Some(json!({
                    "jsonrpc": "2.0",
                    "id": id_val,
                    "result": {
                        "content": [{ "type": "text", "text": text }]
                    }
                })),
                Err(err) => Some(json!({
                    "jsonrpc": "2.0",
                    "id": id_val,
                    "result": {
                        "isError": true,
                        "content": [{ "type": "text", "text": err }]
                    }
                })),
            }
        }
        _ => Some(json!({
            "jsonrpc": "2.0",
            "id": id_val,
            "error": {
                "code": -32601,
                "message": format!("Method not found: {method}")
            }
        })),
    }
}

fn dispatch_tool(name: &str, args: &Value, cache: &mut McpSessionCache) -> Result<String, String> {
    match name {
        "beetle_gate" => {
            // Always run fresh on beetle_gate so coding agents see post-edit/rebuild fixes immediately,
            // while populating the cache for follow-up beetle_explain / beetle_graph calls.
            let (cfg, run) = cache.get_or_run(args, true)?;
            Ok(format_agent_manifest_with_source_map(&run.report, &cfg.source_map))
        }
        "beetle_explain" => {
            let finding_id = args
                .get("finding_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required argument: finding_id".to_string())?;
            let (_cfg, run) = cache.get_or_run(args, false)?;
            if let Some(f) = run.report.findings.iter().find(|f| {
                f.id == finding_id || f.fingerprint == finding_id || f.rule_id == finding_id
            }) {
                serde_json::to_string_pretty(f).map_err(|e| e.to_string())
            } else {
                Ok(format!(
                    "No finding matched \"{finding_id}\" (resolved or not present)."
                ))
            }
        }
        "beetle_graph" => {
            let (_cfg, run) = cache.get_or_run(args, false)?;
            if let Some(eid) = args.get("entity").and_then(|v| v.as_str()) {
                let ent = run.graph.entities.get(eid);
                let facts = run.graph.get_facts_by_entity(eid);
                serde_json::to_string_pretty(&json!({ "entity": ent, "facts": facts }))
                    .map_err(|e| e.to_string())
            } else {
                let entity_ids: Vec<&String> = run.graph.entities.keys().take(100).collect();
                serde_json::to_string_pretty(&json!({
                    "ir_version": run.graph.ir_version,
                    "base_url": run.graph.base_url,
                    "routes": run.graph.routes.len(),
                    "templates": run.graph.templates.len(),
                    "entities": run.graph.entities.len(),
                    "facts": run.graph.facts.len(),
                    "observations": run.graph.observations.len(),
                    "sample_entity_ids": entity_ids,
                }))
                .map_err(|e| e.to_string())
            }
        }
        "beetle_diff" => {
            let reference = args
                .get("reference")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required argument: reference".to_string())?;
            let candidate = args
                .get("candidate")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required argument: candidate".to_string())?;
            let config_path = args.get("config").and_then(|v| v.as_str());
            let mut cfg = BeetleConfig::load(config_path.map(Path::new))?;
            cfg.plugins.clear();
            cfg.render_cmd = None;
            let allow_localhost = args
                .get("allow_localhost")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            cfg.allow_localhost = allow_localhost;
            let max_depth = args
                .get("max_depth")
                .and_then(|v| v.as_u64())
                .map(|n| n as usize)
                .unwrap_or(2);
            let opts = LiveOptions {
                crawl: true,
                max_depth,
                screenshots_dir: None,
                skip_native_visual: false,
            };
            let diff_res = run_beetle_diff(reference, candidate, &cfg, &opts)?;
            serde_json::to_string_pretty(&diff_res).map_err(|e| e.to_string())
        }
        "beetle_perf" => {
            let urls: Vec<String> = args
                .get("urls")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            let desktop = args.get("desktop").and_then(|v| v.as_bool()).unwrap_or(false);
            let throttle_4g = args.get("throttle_4g").and_then(|v| v.as_bool()).unwrap_or(false);
            let allow_localhost = args.get("allow_localhost").and_then(|v| v.as_bool()).unwrap_or(false);
            let rows = crate::visual::run_native_perf_audit(&urls, !desktop, throttle_4g, allow_localhost)?;
            serde_json::to_string_pretty(&rows).map_err(|e| e.to_string())
        }
        _ => Err(format!("Unknown MCP tool: {name}")),
    }
}

/// Run the offline stdio JSON-RPC 2.0 MCP server loop with session caching until EOF.
pub fn run_mcp_stdio() -> Result<(), String> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    let mut cache = McpSessionCache::new();

    for line in stdin.lock().lines() {
        let raw = line.map_err(|e| format!("MCP stdin read error: {e}"))?;
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                let err_resp = json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": { "code": -32700, "message": format!("Parse error: {e}") }
                });
                writeln!(out, "{err_resp}").map_err(|e| e.to_string())?;
                out.flush().map_err(|e| e.to_string())?;
                continue;
            }
        };
        if let Some(resp) = handle_mcp_request_with_cache(&req, &mut cache) {
            writeln!(out, "{resp}").map_err(|e| e.to_string())?;
            out.flush().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
