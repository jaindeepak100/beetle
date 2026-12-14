# Beetle — Open-Source Website Integrity Engine & Static Site QA CLI (Rust)

[![Release](https://img.shields.io/github/v/release/jaindeepak100/beetle?color=059669)](https://github.com/jaindeepak100/beetle/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](./LICENSE)
[![Built in Rust](https://img.shields.io/badge/Rust-5.9MB_Single_Binary-orange.svg)](./Cargo.toml)
[![MCP Server](https://img.shields.io/badge/MCP-Offline_Stdio_Server-7c3aed.svg)](./docs/agent-integration.md)

> **Find what developers didn't know they needed to test.**

**Beetle** is an open-source (MIT) **Website Integrity Engine & Static Site QA CLI** written in Rust (`5.9 MB` single binary, zero Node.js, zero Playwright, zero telemetry). It models your entire site as a **SiteGraph** — catching cross-route factual contradictions, broken links/anchors, JSON-LD / Google Rich Result errors, dead buttons, CLS layout shifts, and responsive overflows in milliseconds.

Most QA tools inspect one page at a time or flood CI with noisy 0–100 scores and thousands of duplicate log lines. Beetle collapses 1,000 repeated page errors into **1 template root cause** and exposes an **offline MCP server (`beetle mcp`)** for coding agents.

![Beetle Terminal Demo](./docs/demo-terminal.svg)

## What Beetle Does

- **Zero-Dependency Native Rust CDP Visual & Runtime Auditor (`beetle visual`):** Built-in RFC 6455 WebSocket Chrome DevTools Protocol client in pure Rust `std` (zero Node.js, zero Playwright) — detects **dead buttons/tabs**, **multi-viewport responsive overflow/clipping/overlap** (`1280×800`, `768×1024`, `375×812`), **CLS layout shifts**, **broken runtime images (`naturalWidth === 0`)**, **failed `@font-face`/CDN loads**, **computed-style CSS outliers**, and captures PNG screenshots (`--screenshots`).
- **Built-In Offline MCP Server (`beetle mcp`):** Zero-cost stdio JSON-RPC 2.0 MCP server for **Claude Code, Cursor, Windsurf, and Antigravity** with in-memory session caching and `readOnlyHint: true` annotations (`beetle_gate`, `beetle_explain`, `beetle_graph`, `beetle_diff`).
- **Zero-Config Cross-Route Factual Consistency:** Automatically hydrates the SiteGraph from Schema.org JSON-LD (`Product`, `Event`, `Organization`, `Article`, `Person`) + static JSON feeds (`data/*.json`) and `/llms.txt`. Its **Fact Comparability Engine** respects scopes (`areaServed`, `inLanguage`, `currency`), unit conversions, relative tolerances, and `priceValidUntil` so different locales never trigger false contradictions.
- **Template-Clustered Root-Cause Reporting:** Combines normalized URL patterns with DOM structural skeletons to collapse 1,000 repeated page errors into **1 actionable template root cause** with plain-English **What is wrong**, **What it can hurt**, **Sample routes**, and **How to fix**.
- **Pre-Deploy Static & Live Checks (`beetle fast` / `beetle live`):** Scans 1,500+ routes in ~300ms via Rayon parallel streaming — catching broken internal links, broken `#fragment` anchors, missing static assets, thin-content shells, duplicate HTML IDs, Google Search Console Rich Result criticals & warnings, `robots.txt` vs `sitemap.xml` parity, homepage soft-404s, and accessibility landmark/label defects.
- **Deterministic CI Gates:** Zero-flake 6-state baseline diff (`new`, `persisting`, `resolved`, `changed`, `suppressed`, `reappeared`) with Markdown, `--format llm` (ultra-compact coding-agent output), `--json`, GitHub Code Scanning `--sarif`, `--junit` XML, and compact `--agent` fix manifests.

## Beetle vs. Alternatives

| Capability | **Beetle (v0.4.0)** | Lighthouse / Unlighthouse | Screaming Frog | Lychee / Linkinator |
|---|:---:|:---:|:---:|:---:|
| **Cross-route factual contradiction detection (SiteGraph)** | **Yes (Zero-config JSON-LD)** | No | No | No |
| **Template-clustered root-cause grouping** | **Yes** | No | Partial | No |
| **Native Rust CDP visual audit (dead buttons, CLS, responsive)** | **Yes (Zero Playwright/Node)** | Needs Chrome + Node | Paid GUI | No |
| **Pre-deploy static build speed (1,500 pages)** | **~300ms** | Minutes | Minutes | ~2–5s (links only) |
| **Zero-flake 6-state baseline CI gate (SARIF + JUnit)** | **Yes** | Flaky 0–100 scores | Paid CLI | Exit code only |
| **Built-in offline MCP server for coding agents** | **Yes (`beetle mcp`, free)** | No | No | No |
| **License & Runtime** | **MIT · 5.9 MB Rust binary** | Apache · Node.js | Proprietary | MIT · Rust/Node |

> **Scoped Comparability (Zero False Positives):** If `/us/pricing` declares `areaServed: "US"` (`199 USD`) and `/ca/pricing` declares `areaServed: "CA"` (`229 USD`), Beetle classifies them as `NOT_COMPARABLE` — never a false contradiction.

## Quickstart

```bash
# Option 1: Install via Cargo
cargo install --git https://github.com/jaindeepak100/beetle --locked

# Option 2: Download prebuilt binary from GitHub Releases (macOS/Linux/Windows)
# https://github.com/jaindeepak100/beetle/releases

# Option 3: Build from source
cargo build --release

# Initialize beetle.toml
beetle init

# Run pre-deploy static integrity gate (~300ms on 1,500 pages)
beetle gate ./public --base-url https://example.com

# Run pure-Rust CDP visual & runtime audit (dead buttons, CLS, broken imgs, responsive + PNGs)
beetle visual ./public --base-url https://example.com --screenshots ./beetle-shots
beetle visual --url http://localhost:3000 --allow-localhost

# Differential SiteGraph Oracle: compare any two targets (snapshot JSON, build dir, or live URL)
beetle graph ./public --out sitegraph.json
beetle diff sitegraph.json ./public-new --fail-on-diff
beetle diff https://prod.example.com ./dist --fail-on-diff

# Output formats: LLM-compact, Markdown (Mechanical vs. Judgment split), AI-agent manifest, SARIF, JUnit XML, or JSON
beetle gate ./public --format llm
beetle gate ./public --mechanical-only
beetle gate ./public --agent
beetle gate ./public --sarif > beetle.sarif
beetle gate ./public --junit > beetle-junit.xml
beetle explain cross_route_fact_contradiction ./public
beetle graph ./public --entity product:pro-plan

# Bounded live HTTP crawl (SSRF-hardened)
beetle live --url https://example.com --crawl --max-depth 2

# Offline stdio MCP server (beetle_gate, beetle_explain, beetle_graph, beetle_diff)
beetle mcp
```

## Extensibility & Invariants (`beetle.toml`)

1. **Site-Level Property Invariants (`[[invariants]]`):** Enforce non-suppressible site-wide contracts (`min_routes`, `max_routes`, `require_route`, `forbid_zero_values`, `require_schema`, `forbid_noindex_on`, `min_entities`) and anti-cheating baseline guards (`non_suppressible_rules`, `max_baseline_growth`).
2. **Declarative Facts (Zero Code):** Define CSS selectors, path regexes, units, and scopes directly in `beetle.toml` (`[[declarative_facts]]`).
3. **Universal Plugins:** Plug in custom extractors or checkers in any language (Node, Python, Go, Bash) via stdin/stdout JSON (`plugins = ["node .beetle/plugin.mjs"]`).
4. **Client-Rendered SPA Hook:** Use `--render-cmd` with [examples/custom-plugin/render-spa.mjs](./examples/custom-plugin/render-spa.mjs) for JS-hydrated live crawls.
5. **External Crawl Ingestion:** Ingest live crawl exports such as LibreCrawl JSON (`beetle live --url ... --librecrawl-json crawl.json`).

## Documentation

- [Architecture Overview](./docs/architecture.md) — 8-layer Rust streaming pipeline, SSRF model, and plugin protocol
- [SiteGraph IR](./docs/sitegraph-ir.md) — Versioned `Route`, `Template`, `Entity`, `Fact`, `Relationship`, and `Observation` graph model
- [Fact Comparability Engine](./docs/comparability.md) — Scopes, temporal validity, unit conversions, and tolerance rules
- [Coding-Agent & MCP Integration](./docs/agent-integration.md) — Compact `--agent` manifests, `beetle mcp`, and verify-fix loops

## License

MIT — Copyright (c) 2026 Deepak Jain ([LICENSE](./LICENSE)).
