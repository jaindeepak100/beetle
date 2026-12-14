# Beetle (`beetle-site`) — Open-Source Website Integrity Engine & Static Site QA CLI (Rust)

[![Release](https://img.shields.io/github/v/release/jaindeepak100/beetle?color=059669)](https://github.com/jaindeepak100/beetle/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](https://github.com/jaindeepak100/beetle/blob/main/LICENSE)
[![Built in Rust](https://img.shields.io/badge/Rust-Single_Binary-orange.svg)](https://github.com/jaindeepak100/beetle/blob/main/Cargo.toml)
[![MCP Server](https://img.shields.io/badge/MCP-Offline_Stdio_Server-7c3aed.svg)](https://github.com/jaindeepak100/beetle/blob/main/docs/agent-integration.md)

> **Find what developers didn't know they needed to test.**

**Beetle (v0.4.0)** is an open-source (MIT) **Website Integrity Engine & Static Site QA CLI** written in Rust (zero Node.js runtime deps, zero Playwright, zero telemetry). It models your entire site as a **SiteGraph** — catching cross-route factual contradictions, broken links/anchors, GSC canonical/noindex traps, JSON-LD errors, dead buttons, CLS layout shifts, and responsive overflows in milliseconds.

## Quickstart (npm / npx)

```bash
# Run without installing globally
npx beetle-site gate ./public --base-url https://example.com

# Or install globally
npm i -g beetle-site

# Token-efficient output for coding agents (Claude Code, Cursor, Codex)
beetle gate ./public --format llm

# Native Rust CDP visual & runtime audit (dead buttons, CLS, broken imgs, responsive)
beetle visual --url http://localhost:3000 --allow-localhost

# Differential SiteGraph oracle (prod vs staging / build dir)
beetle diff https://prod.example.com ./dist --fail-on-diff

# Offline stdio MCP server (beetle_gate, beetle_explain, beetle_graph, beetle_diff)
beetle mcp
```

## Documentation & Source

- [GitHub Repository](https://github.com/jaindeepak100/beetle)
- [Architecture Overview](https://github.com/jaindeepak100/beetle/blob/main/docs/architecture.md)
- [SiteGraph IR](https://github.com/jaindeepak100/beetle/blob/main/docs/sitegraph-ir.md)
- [Coding-Agent & MCP Integration](https://github.com/jaindeepak100/beetle/blob/main/docs/agent-integration.md)
- [Examples](https://github.com/jaindeepak100/beetle/tree/main/examples)

## License

MIT — Copyright (c) 2026 Deepak Jain ([LICENSE](https://github.com/jaindeepak100/beetle/blob/main/LICENSE)).
