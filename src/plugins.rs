use crate::ingest::split_command_args;
use crate::ir::{create_finding, DetectionMethod, Evidence, Finding, GraphContribution, Severity, SourceType};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Debug, Serialize)]
pub struct PluginInput<'a> {
    pub dir: Option<&'a str>,
    pub base_url: &'a str,
}

#[derive(Debug, Default, Deserialize)]
pub struct PluginOutput {
    #[serde(default)]
    pub contributions: Vec<GraphContribution>,
    #[serde(default)]
    pub findings: Vec<Finding>,
}

/// Executes an external domain plugin (Node, Python, Go, Rust) via cross-platform direct exec
/// (no `sh -c` shell wrapper, so Windows works and shell injection is avoided).
pub fn run_external_plugin(cmd_str: &str, dir: Option<&str>, base_url: &str) -> Result<PluginOutput, String> {
    let parts = split_command_args(cmd_str);
    if parts.is_empty() {
        return Err("Empty plugin command".to_string());
    }
    let mut child = Command::new(&parts[0])
        .args(&parts[1..])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to spawn plugin `{cmd_str}`: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        let payload = serde_json::to_string(&PluginInput { dir, base_url })
            .map_err(|e| format!("Serialize plugin input failed: {e}"))?;
        let _ = stdin.write_all(payload.as_bytes());
    }

    let output = child
        .wait_with_output()
        .map_err(|e| format!("Plugin `{cmd_str}` execution error: {e}"))?;

    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Plugin `{cmd_str}` exited {}: {}", output.status, err.trim()));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    if stdout.trim().is_empty() {
        return Ok(PluginOutput::default());
    }

    serde_json::from_str::<PluginOutput>(&stdout)
        .map_err(|e| format!("Plugin `{cmd_str}` returned invalid JSON: {e}"))
}

/// Native LibreCrawl JSON export ingestion (opt-in when `librecrawl_json_path` is provided).
pub fn ingest_librecrawl_json(path: &Path) -> Result<Vec<Finding>, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("Failed reading {}: {e}", path.display()))?;
    let val: serde_json::Value =
        serde_json::from_str(&raw).map_err(|e| format!("Invalid LibreCrawl JSON: {e}"))?;
    let mut findings = Vec::new();

    if let Some(issues) = val.get("issues").and_then(|v| v.as_array()) {
        for iss in issues {
            let url = iss.get("url").and_then(|v| v.as_str()).unwrap_or("").trim();
            let name = iss.get("issue").and_then(|v| v.as_str()).unwrap_or("").trim();
            if url.is_empty() || name.is_empty() {
                continue;
            }
            let is_local = url.starts_with("http://127.0.0.1") || url.starts_with("http://localhost");
            if is_local && name == "Canonical URL Different" {
                continue;
            }
            let slug: String = name
                .to_lowercase()
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                .collect();
            let sev = if name.to_lowercase().contains("broken internal") {
                Severity::P0
            } else if iss.get("type").and_then(|v| v.as_str()) == Some("error") {
                Severity::P1
            } else {
                Severity::P2
            };
            let details = iss.get("details").and_then(|v| v.as_str()).unwrap_or(name);
            findings.push(create_finding(
                &format!("librecrawl_{}", slug.trim_matches('_')),
                sev,
                DetectionMethod::Deterministic,
                &format!("librecrawl:{slug}:{url}"),
                format!("{name} on {url}"),
                details.to_string(),
                vec![Evidence {
                    route: Some(url.to_string()),
                    selector: None,
                    excerpt: Some(details.to_string()),
                    observed_value: None,
                    source_type: Some(SourceType::External),
                    source_location: None,
                    observation_id: None,
                }],
                vec![url.to_string()],
                vec![],
                vec![],
                None,
                "adapter:librecrawl",
            ));
        }
    }

    Ok(findings)
}
