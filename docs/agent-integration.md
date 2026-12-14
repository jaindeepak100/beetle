# Coding-Agent & MCP Integration

Beetle is built for local-first, zero-cost coding-agent loops (Claude Code, Cursor, Windsurf, Codex, Antigravity) with no cloud accounts or credit limits.

## 1. Built-In Offline Stdio MCP Server (`beetle mcp`)

The single Beetle binary includes a zero-dependency JSON-RPC 2.0 MCP server over stdin/stdout:

```json
{
  "mcpServers": {
    "beetle": {
      "command": "beetle",
      "args": ["mcp"]
    }
  }
}
```

### Exposed MCP Tools

| Tool | Purpose |
|---|---|
| `beetle_gate` | Scan a static build directory and return a compact, template-clustered fix manifest (`passed`, `failure_reasons`, `root_cause_clusters`). |
| `beetle_explain` | Inspect full evidence, provenance, affected routes, and remediation for a specific `finding_id`, fingerprint, or `rule_id`. |
| `beetle_graph` | Query SiteGraph IR counts or inspect all extracted facts and observations for one `entity` (e.g. `product:pro-widget`). |
| `beetle_diff` | Compare any two targets (snapshot JSON, static build dir, or live URL) to detect dropped routes, mutated facts, and template structure regressions. |

## 2. CLI Agent Loop

Run Beetle directly in any terminal or agent harness:

```bash
# 1. Ultra-compact, token-efficient output for LLM loops (--format llm) or JSON clusters (--agent)
beetle gate ./dist --format llm
beetle gate ./dist --agent

# 2. Inspect exact evidence & source locations for one finding
beetle explain fnd:<fingerprint> ./dist

# 3. Inspect an entity's cross-route facts in the SiteGraph IR
beetle graph ./dist --entity product:pro-widget

# 4. Re-run gate after editing source & rebuilding to verify resolution (exit 0 = pass, exit 2 = policy fail)
beetle gate ./dist --agent
```

Never auto-suppress findings in `beetle-baseline.json` without fixing and re-verifying the underlying defect.
