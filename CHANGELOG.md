# Changelog

All notable changes to Beetle will be documented in this file.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning](https://semver.org/).

## [0.4.0] - 2026-12-13

### Added
- **Unified Differential SiteGraph Oracle (`beetle diff <reference> <candidate>` & `beetle_diff` MCP tool):** Compare any two targets — saved `sitegraph.json` snapshots (`beetle graph ./dist --out sitegraph.json`), local build directories (`./dist`), or live production/preview URLs (`https://prod.example.com`) — to catch dropped routes, accidental `noindex` flips, canonical regressions, lost headings/titles, dropped entities, and mutated entity facts (escalated to P0 if a value drops to `0`).
- **Declarative Site-Level Property Invariants (`[[invariants]]` in `beetle.toml`):** Enforce deterministic site-wide contracts (`min_routes`, `max_routes`, `require_route`, `forbid_zero_values`, `require_schema`, `forbid_noindex_on`, `min_entities`).
- **Mechanical vs. Judgment Report Split & `--mechanical-only` Gate:** Markdown reports and `--agent` fix manifests separate deterministic CI blockers from heuristic/judgment review warnings; `gate.mechanical_only = true` (or `--mechanical-only`) ensures only deterministic checks fail CI.
- **Anti-Cheating Baseline Guard:** All `invariant_*` rules and configured `gate.non_suppressible_rules` cannot be silenced via `beetle-baseline.json` or `gate.ignore_rules`; `beetle baseline` enforces `gate.max_baseline_growth` (unless `--force` is passed) and prints `+new / -resolved / suppressed` churn.

### Refactored (Internal Primitives)
- Unified `RuleCatalog` (`src/rules.rs`) as single source of truth for rule categories, business impact, detection methods, and non-suppressibility.
- Introduced `AuditContext` + `Checker` trait (`src/checks/mod.rs`), deduplicated IR helpers (`is_zero_like_value`, `has_noindex`, `canonical_path_key` in `src/ir.rs`), and unified `BEETLE_VERSION = env!("CARGO_PKG_VERSION")` across CLI, MCP, and SARIF.

## [0.3.0] - 2026-12-13

### Added
- **Zero-Dependency Native Rust CDP Visual & Runtime Engine (`beetle visual`, `src/visual.rs`):** Built-in RFC 6455 WebSocket CDP client over `std::net::TcpStream` + ephemeral `127.0.0.1` static server + Chrome/Chromium/Edge/Brave auto-discovery (zero Node.js, zero Playwright, zero new crates).
  - **JS-driven route discovery** via client-side nav/tab/filter clicks.
  - **Live runtime asset verification:** external CDN 4xx/5xx (`failed_runtime_asset`), `@font-face` load errors (`failed_webfont_load`), and broken images with `naturalWidth === 0` (`broken_runtime_image`).
  - **Dead interaction detection (`dead_interactive_control`):** clicks non-destructive visible buttons/tabs under `MutationObserver` + URL + scroll delta tracking.
  - **Computed-style CSS consistency audit (`computed_style_outlier`):** cross-route `getComputedStyle` outlier detection across `h1`/`button` components.
  - **Layout shift & stability (`high_layout_shift`):** `PerformanceObserver` CLS tracking during initial load.
  - **Multi-viewport responsive layout audit:** `1280×800`, `768×1024`, and `375×812` horizontal overflow, text clipping, and control overlap checks.
  - **Deterministic `Page.loadEventFired` waiting** and pure-Rust PNG screenshot capture (`--screenshots <dir>`).
- **Thin-Content Heuristic (`thin_content_page`):** Native Rust check flagging heavy DOM shells with sparse rendered copy (`word_count < 25 && dom_node_count >= 15`).

## [0.2.1] - 2026-12-13

### Added
- Active GitHub Actions CI (`.github/workflows/ci.yml`) and 5-platform release matrix (`.github/workflows/release.yml`) publishing prebuilt binaries and `checksums.sha256` for `npx beetle-qa`.
- Native `/llms.txt` validation and static JSON data feed (`data/*.json`) cross-artifact consistency checking.
- Parallelized `beetle live --crawl` with connection-pooled HTTP clients, `Allow:` / wildcard `robots.txt` parsing, and `--junit` XML CI output.
- In-memory MCP session caching, live/dev-server URL support (`localhost`), and `readOnlyHint: true` MCP tool annotations.
- SHA-256 binary checksum verification in `npm/bin/beetle.js`.

### Fixed
- Auto-derived `base_origin` from seed URL in `beetle live --crawl` when `--base-url` is omitted.
- Hardened JSON-LD entity identity (`@id` → `sku`/`gtin` → slugified `name`) and automatic `priceValidUntil` / `inLanguage` / `areaServed` scoping.
- Completed 6-state baseline diff (`resolved` / `reappeared`), canonical SARIF rule descriptions, and precompiled declarative regex/CSS selectors.

## [0.2.0] - 2026-12-12

### Changed
- Rebuilt core engine in **Rust** (`5.5 MB` single native binary, zero `node_modules`, ~15× faster: ~223ms on 1,200 routes via `rayon` parallel streaming).
- Replaced `linkinator` and `html-validate` npm adapters with native Rust offline broken-link and duplicate-ID checkers.
- Added **Template-Clustered Root-Cause Reporting** and compact token-efficient `--agent` fix manifest output.
- Replaced JS-only config plugins with declarative `beetle.toml` + universal stdin/stdout JSON plugin protocol (Node, Python, Go, Bash) + thin `npm/` `npx beetle-qa` shim.

## [0.1.0] - 2026-12-12

### Added
- Versioned SiteGraph IR (`irVersion: "1.0"`) with `Route`, `Template`, `Entity`, `Fact`, `Relationship`, and `Observation` nodes, graph indexes, validation, and deterministic JSON serialization.
- Fact Comparability Engine (`CONSISTENT`, `CONTRADICTION`, `NOT_COMPARABLE`, `INCONCLUSIVE`) with generic scope dimensions, temporal validity, and explicit unit conversions.
- Streaming static DOM ingestion (`cheerio`), SSRF-hardened live HTTP ingestion, and `.beetle-cache/` content-hash caching.
- Built-in Extractors (routes/links, metadata/canonicals, headings/template signatures, JSON-LD/OpenGraph, media, tables).
- Built-in Checkers (Structural, Entity, Numerical + sibling-card entropy, Template + chrome parity + soft-404 + formatting leaks, Structured Data + `google-rich-results` profile).
- First-class OSS Adapters: `linkinator`, `html-validate`, pure-Playwright `playwright-visual` (extreme-route sampling, computed contrast, overflow, broken images), `lighthouse`, and `librecrawl`.
- Stable finding fingerprints, 6-state baseline diff (`NEW`, `PERSISTING`, `RESOLVED`, `CHANGED`, `SUPPRESSED`, `REAPPEARED`), and explicit CI policy gate.
- Reporters: Markdown/CLI, agent-readable JSON, and GitHub Code Scanning SARIF.
