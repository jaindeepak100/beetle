use crate::config::BeetleConfig;
use crate::reporters::format_agent_manifest;
use crate::run_beetle;
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::path::Path;

/// Handle a single JSON-RPC 2.0 MCP request. Returns `None` for notifications (no `id`).
pub fn handle_mcp_request(req: &Value) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");

    // Notifications (no id) require no response
    let id_val = id?;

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
                    "version": "0.2.0"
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
                        "description": "Run Beetle's offline Website Integrity Gate against a static build directory and return a compact, template-clustered fix manifest.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "dir": { "type": "string", "description": "Path to static build directory (e.g. ./dist or ./public)" },
                                "base_url": { "type": "string", "description": "Optional canonical base URL (e.g. https://example.com)" },
                                "config": { "type": "string", "description": "Optional path to beetle.toml" },
                                "baseline": { "type": "string", "description": "Optional path to beetle-baseline.json" }
                            },
                            "required": ["dir"]
                        }
                    },
                    {
                        "name": "beetle_explain",
                        "description": "Return full evidence, provenance, affected routes, and remediation for a specific finding ID, fingerprint, or rule_id.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "dir": { "type": "string", "description": "Path to static build directory" },
                                "finding_id": { "type": "string", "description": "Finding ID (fnd:...), fingerprint, or rule_id" },
                                "config": { "type": "string", "description": "Optional path to beetle.toml" }
                            },
                            "required": ["dir", "finding_id"]
                        }
                    },
                    {
                        "name": "beetle_graph",
                        "description": "Query Beetle's SiteGraph IR for summary counts or inspect all facts and observations for a specific entity_id (e.g. product:pro-widget).",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "dir": { "type": "string", "description": "Path to static build directory" },
                                "entity": { "type": "string", "description": "Optional entity_id to inspect" },
                                "config": { "type": "string", "description": "Optional path to beetle.toml" }
                            },
                            "required": ["dir"]
                        }
                    }
                ]
            }
        })),
        "tools/call" => {
            let params = req.get("params").cloned().unwrap_or(json!({}));
            let tool_name = params.get("name").and_then(|n| n.as_str()).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            let res = dispatch_tool(tool_name, &args);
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

fn load_cfg_from_args(args: &Value) -> Result<BeetleConfig, String> {
    let cfg_path = args.get("config").and_then(|v| v.as_str()).map(Path::new);
    let mut cfg = BeetleConfig::load(cfg_path)?;
    if let Some(d) = args.get("dir").and_then(|v| v.as_str()) {
        cfg.dir = Some(d.to_string());
    }
    if let Some(b) = args.get("base_url").and_then(|v| v.as_str()) {
        cfg.base_url = b.to_string();
    }
    if let Some(bl) = args.get("baseline").and_then(|v| v.as_str()) {
        cfg.baseline_path = Some(bl.to_string());
    }
    Ok(cfg)
}

fn dispatch_tool(name: &str, args: &Value) -> Result<String, String> {
    match name {
        "beetle_gate" => {
            let cfg = load_cfg_from_args(args)?;
            let run = run_beetle("fast", &cfg, &[])?;
            Ok(format_agent_manifest(&run.report))
        }
        "beetle_explain" => {
            let finding_id = args
                .get("finding_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required argument: finding_id".to_string())?;
            let cfg = load_cfg_from_args(args)?;
            let run = run_beetle("fast", &cfg, &[])?;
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
            let cfg = load_cfg_from_args(args)?;
            let run = run_beetle("fast", &cfg, &[])?;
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
        _ => Err(format!("Unknown MCP tool: {name}")),
    }
}

/// Run the offline stdio JSON-RPC 2.0 MCP server loop until EOF.
pub fn run_mcp_stdio() -> Result<(), String> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();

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
        if let Some(resp) = handle_mcp_request(&req) {
            writeln!(out, "{resp}").map_err(|e| e.to_string())?;
            out.flush().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
