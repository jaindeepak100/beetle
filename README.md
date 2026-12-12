# Beetle — Open-Source Website Integrity Engine (Rust)

**Beetle** is an open-source (MIT), **5.5 MB single-binary Rust Website Integrity Engine** that detects structural, factual, numerical, and cross-page inconsistencies across an entire website in **milliseconds**.

Most QA tools test one page at a time or drown CI in noisy 0–100 Lighthouse scores and 4,000 duplicate log lines. Beetle answers the missing system-level question:

> **Does the website remain internally consistent as a complete system?**

## Benchmark & Backtest Proof

- **Speed:** Scans **1,200 static HTML pages** (parallel streaming via `rayon` + `scraper`, native broken-link + HTML duplicate-ID + GSC Rich Results + A11y + SiteGraph Comparability) in **~223ms** (~324ms with an external domain plugin).
- **Zero-Dependency Native Binary:** `5.5 MB` single executable — zero `node_modules`, zero telemetry, zero cloud credits.
- **Historical Backtest:** Independently caught **6/6 (100%)** static-build historical production bugs from a real 1,200-page site's git history (GSC schema rejections, cross-route valuation drift, retired-entity leaks, unstyled shared chrome, ghost-town SSR empty states, intra-page math contradictions) in **153–170ms per build**.

## Example Output (Template-Clustered Root Causes)

Instead of flooding CI with 1,000 repeated errors, Beetle clusters failures by **Category → (Rule, Template)** and explains **What is wrong**, **What it can hurt**, and **How to fix**:

```markdown
# Beetle Website Integrity Report — https://shop.example.com [FAIL]

**Scan Summary:** Mode `fast` (148ms) · **420** routes · **6** templates · **185** entities · **370** facts · **812** observations
**Severity Breakdown:** P0 (Blocker)=2 · P1 (High)=0 · P2 (Medium)=1 · P3 (Low)=0

## Template-Clustered Root Causes (2 cluster(s) across 2 finding(s))

### Data & Factual Consistency (1)
- **[P0] `cross_route_fact_contradiction`** on `sitewide` — **1 node(s) affected** _(beetle:entity-numerical)_
  - **What is wrong:** Conflicting `price` for `product:pro-plan`: `199 USD` vs `249 USD` (same scope `{ region: "US" }`)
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

> **Zero False Positives Across Scopes:** If `/pricing` shows `199 USD` (`{ region: "US" }`) and `/eu/pricing` shows `189 EUR` (`{ region: "EU" }`), Beetle's Fact Comparability Engine classifies them as `NOT_COMPARABLE` — never a false contradiction.

## Quickstart

```bash
# Build native Rust binary
cargo build --release

# Initialize beetle.toml
./target/release/beetle init

# Run pre-deploy integrity gate
./target/release/beetle gate ./public --base-url https://example.com

# Output formats: Human Markdown (default), full JSON, GitHub SARIF, or compact AI-agent fix manifest
./target/release/beetle gate ./public --agent
./target/release/beetle gate ./public --sarif > beetle.sarif
./target/release/beetle explain cross_route_fact_contradiction ./public
./target/release/beetle graph ./public --entity product:pro-plan
```

## Universal Plugin Protocol (`beetle.toml`)

1. **Zero-code declarative facts** in `beetle.toml` (`[[declarative_facts]]` with CSS selector, path regex, predicate, unit, and generic `scope`).
2. **Any-language custom plugins** via stdin/stdout JSON (`plugins = ["node .beetle/plugin.mjs"]` or `["python3 .beetle/plugin.py"]`).
3. **LibreCrawl JSON ingestion** (`beetle live --url ... --librecrawl-json crawl.json`).

## License

MIT — Copyright (c) 2026 Deepak Jain ([LICENSE](./LICENSE)).
