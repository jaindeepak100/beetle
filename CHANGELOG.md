# Changelog

All notable changes to Beetle will be documented in this file.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning](https://semver.org/).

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
