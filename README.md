# Beetle — Open-Source Website Integrity Engine

> **Find what developers didn't know they needed to test.**

**Beetle** is an open-source (MIT) **Website Integrity Engine** that verifies whether your website remains internally consistent as a complete system — in milliseconds.

Most QA tools inspect one page at a time or flood CI with noisy 0–100 scores and thousands of duplicate log lines. Beetle models your entire site as a **SiteGraph** and catches structural, factual, numerical, and cross-page contradictions before you deploy.

## What Beetle Does

- **Zero-Config Cross-Route Factual Consistency:** Automatically hydrates the SiteGraph from standard Schema.org JSON-LD (`Product`, `Event`, `Organization`, `Article`, `Person`) on Run 1 with zero config — plus optional `[[declarative_facts]]` selectors. Its **Fact Comparability Engine** respects scopes (`region`, `season`, `currency`), built-in & custom unit conversions (`USD`, `EUR`, `GBP`, `INR`, data sizes), relative tolerances, and temporal validity so different contexts never trigger false positives.
- **Template-Clustered Root-Cause Reporting:** Combines normalized URL patterns with DOM structural skeletons to collapse 1,000 repeated page errors into **1 actionable template root cause** (e.g., `tmpl:products/:slug — 1,000 nodes affected`) with plain-English **What is wrong**, **What it can hurt**, **Sample routes**, and **How to fix**.
- **Pre-Deploy Static & Live Checks:** Runs natively against local build directories (`dist/`, `.next/`, `public/`) or live sites (`beetle live --crawl`) — catching broken internal links, broken `#fragment` anchors, missing local static assets, duplicate HTML IDs, Google Search Console Rich Result criticals & warnings, missing JSON-LD `@id` brand identity, homepage soft-404s, unstyled shared chrome, SSR empty states, and accessibility landmark/label defects.
- **Deterministic CI Gates & Built-In Offline MCP Server:** Zero-flake 6-state baseline diff (`new`, `persisting`, `resolved`, `changed`, `suppressed`, `reappeared`) with explicit deployment policies, human Markdown, full `--json`, GitHub Code Scanning `--sarif`, compact `--agent` fix manifests, and a built-in zero-cost stdio MCP server (`beetle mcp`) for Claude Code, Cursor, and Windsurf.
- **Fast, Local-First & Private:** Single `5.5 MB` native binary (scans 1,200+ pages in ~220ms), zero runtime dependencies, zero telemetry, SSRF-hardened live fetching, and 100% MIT licensed.

## Example Output

```markdown
# Beetle Website Integrity Report — https://shop.example.com [FAIL]

**Scan Summary:** Mode `fast` (148ms) · **420** routes · **6** templates · **185** entities · **370** facts · **812** observations
**Severity Breakdown:** P0 (Blocker)=2 · P1 (High)=0 · P2 (Medium)=1 · P3 (Low)=0

## Template-Clustered Root Causes (2 cluster(s) across 2 finding(s))

### Data & Factual Consistency (1)
- **[P0] `cross_route_fact_contradiction`** on `sitewide` — **1 node(s) affected** _(beetle:entity-numerical)_
  - **What is wrong:** Conflicting `price` for `product:pro-plan`: `199 USD` vs `249 USD`
  - **What it can hurt:** Visitors and AI answer engines see conflicting numbers for the same entity on different pages, directly eroding trust and authority.
  - **Sample routes:** /pricing, /compare/pro-vs-team
  - **How to fix:** Unify all routes and JSON artifacts onto a single versioned data snapshot.

### Google Rich Results & Structured Data (1)
- **[P0] `gsc_rich_result_critical`** on `tmpl:events/:slug` — **1 node(s) affected** _(beetle:gsc-schema)_
  - **What is wrong:** GSC critical `Event` fields missing on `/events/launch-2026`: `location, startDate`
  - **What it can hurt:** Google Search Console will reject this page's Rich Result and send critical error alerts, costing you rich snippets and CTR.
  - **Sample routes:** /events/launch-2026
  - **How to fix:** Add required `Event` properties (`location`, `startDate`) to the JSON-LD block.
```

> **Scoped Comparability (Zero False Positives):** If `/us/pricing` declares `areaServed: "US"` (`199 USD`) and `/ca/pricing` declares `areaServed: "CA"` (`229 USD`), Beetle classifies them as `NOT_COMPARABLE` — never a false contradiction.

## Quickstart

```bash
# Option 1: Zero-Rust install via npm (downloads SHA-256 verified prebuilt binary)
npx beetle-qa gate ./public --base-url https://example.com

# Option 2: Install via Cargo
cargo install --git https://github.com/jaindeepak100/beetle

# Option 3: Build from source
cargo build --release

# Initialize beetle.toml
beetle init

# Run pre-deploy integrity gate
beetle gate ./public --base-url https://example.com

# Output formats: Markdown (default), compact AI-agent manifest, GitHub SARIF, JUnit XML, or full JSON
beetle gate ./public --agent
beetle gate ./public --sarif > beetle.sarif
beetle gate ./public --junit > beetle-junit.xml
beetle explain cross_route_fact_contradiction ./public
beetle graph ./public --entity product:pro-plan

# Bounded live HTTP crawl (SSRF-hardened)
beetle live --url https://example.com --crawl --max-depth 2

# Browser runtime & visual audit (JS route discovery, live assets/fonts/images, dead controls, computed CSS, CLS, multi-viewport responsive)
beetle visual ./public --base-url https://example.com
beetle visual --url http://localhost:3000 --allow-localhost

# Client-rendered SPA fallback (optional Playwright renderer hook)
beetle live --url http://localhost:3000 --render-cmd "node examples/custom-plugin/render-spa.mjs"

# Offline stdio MCP server (for Claude Code, Cursor, Windsurf)
beetle mcp
```

## Extensibility (`beetle.toml`)

1. **Declarative Facts (Zero Code):** Define CSS selectors, path regexes, units, and scopes directly in `beetle.toml` (`[[declarative_facts]]`).
2. **Universal Plugins:** Plug in custom extractors or checkers in any language (Node, Python, Go, Bash) via stdin/stdout JSON (`plugins = ["node .beetle/plugin.mjs"]`).
3. **Client-Rendered SPA Hook:** Use `--render-cmd` with [examples/custom-plugin/render-spa.mjs](./examples/custom-plugin/render-spa.mjs) for JS-hydrated routes.
4. **External Crawl Ingestion:** Ingest live crawl exports such as LibreCrawl JSON (`beetle live --url ... --librecrawl-json crawl.json`).

## Documentation

- [Architecture Overview](./docs/architecture.md) — 8-layer Rust streaming pipeline, SSRF model, and plugin protocol
- [SiteGraph IR](./docs/sitegraph-ir.md) — Versioned `Route`, `Template`, `Entity`, `Fact`, `Relationship`, and `Observation` graph model
- [Fact Comparability Engine](./docs/comparability.md) — Scopes, temporal validity, unit conversions, and tolerance rules
- [Coding-Agent & MCP Integration](./docs/agent-integration.md) — Compact `--agent` manifests, `beetle mcp`, and verify-fix loops

## License

MIT — Copyright (c) 2026 Deepak Jain ([LICENSE](./LICENSE)).
