# Coding-Agent MCP Loop (`beetle mcp`)

## What This Example Means (Real-World Story)

Instead of manually running crawlers, reading 500-line error logs, and pasting snippets into your AI coding assistant, **`beetle mcp` turns Beetle into a local, zero-cost tool your coding agent calls directly.**

Your agent runs `beetle_gate`, inspects the root-cause template with `beetle_explain`, edits the source file, rebuilds, and re-runs `beetle_gate` to prove the bug is actually gone — completely offline, with zero cloud credits.

## 1. Register the MCP Server

Copy `mcp-config.json` into your MCP client configuration (`.cursor/mcp.json`, Claude Code `mcpServers`, etc.):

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

## 2. Exposed Tools (All `readOnlyHint: true`, In-Memory Session Cache)

| Tool | Purpose |
|---|---|
| `beetle_gate` | Scan a static build directory (`./dist`, `./public`) or live dev server (`http://localhost:3000`) and return template-clustered root causes. |
| `beetle_explain` | Return full multi-source evidence, provenance, and source-mapped remediation for any finding or rule ID (instant from session cache). |
| `beetle_graph` | Inspect all facts, scopes, and cross-route observations for a specific entity (e.g. `product:pro-plan`). |

## 3. Automated Agent Fix Loop Prompt

> "Run `beetle_gate` on `./dist`, inspect any P0/P1 root-cause clusters with `beetle_explain`, fix the underlying source templates, rebuild, and re-run `beetle_gate` until `passed: true`."
