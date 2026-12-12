# Beetle Architecture (Rust Core)

Beetle is a single-binary, zero-runtime-dependency Website Integrity Engine written in Rust. It models an entire website as a typed **SiteGraph Intermediate Representation (IR)** so structural, factual, numerical, template, and SEO invariants can be evaluated deterministically in milliseconds.

## Processing Pipeline

```text
Static Build (dist/, public/) or Live HTTP (--crawl)
                   │
                   ▼
        src/ingest.rs (WalkDir / SSRF-guarded HTTP)
                   │
                   ▼
  src/extract.rs (Rayon parallel streaming DOM parse)
  ├── Structural, SEO, Accessibility, Assets & #Anchors
  ├── Zero-Config JSON-LD Auto-Hydration (Product, Event, Org, Article, Person)
  └── Precompiled [[declarative_facts]] rules from beetle.toml
                   │
                   ▼
        src/plugins.rs (Optional stdin/stdout JSON plugins)
                   │
                   ▼
        src/ir.rs (SiteGraph IR — Routes, Templates, Entities, Facts, Observations)
                   │
                   ▼
  src/checks/ (Deterministic Checkers + src/comparability.rs)
  ├── structural.rs  — HTTP errors, canonicals, broken links, #anchors, static assets, duplicate H1/title/IDs, sitemap parity
  ├── entity.rs      — Cross-route fact contradictions (scope/time/unit/tolerance-aware)
  ├── template.rs    — URL+DOM-skeleton clustering, soft-404s, unstyled chrome, footer/nav drift, template leaks, sibling entropy
  ├── structured.rs  — JSON-LD syntax, Google Rich Result rules, @id entity graph
  └── a11y.rs        — Landmarks, heading hierarchy, form labels, WCAG 2.5.3 label-in-name
                   │
                   ▼
  src/baseline.rs (6-State Baseline Diff + Explicit Gate Policy)
                   │
                   ▼
  src/reporters.rs / src/mcp.rs
  ├── Template-clustered Markdown
  ├── Compact Coding-Agent JSON (--agent)
  ├── Full JSON (--json) & SARIF 2.1.0 (--sarif)
  └── Offline Stdio MCP Server (`beetle mcp`)
```

## Streaming Memory Model

Beetle never holds parsed DOM trees for the entire site in memory:

1. `src/ingest.rs` discovers static HTML files (or fetches live URLs with SSRF protection).
2. `src/extract.rs` precompiles all `beetle.toml` regexes and CSS selectors once, then processes pages in parallel via `rayon::par_iter()`.
3. Each worker parses one HTML document (`scraper::Html`), emits a lightweight `GraphContribution`, and drops the DOM immediately.
4. `SiteGraph::apply_contributions` merges contributions deterministically into indexed `BTreeMap` structures.

## Extending Beetle

Beetle stays 100% domain-agnostic in core. Domain-specific checks plug in via two mechanisms:

1. **Zero-code `[[declarative_facts]]` in `beetle.toml`** — map URL patterns or CSS selectors to `(entity_type, predicate, datatype, unit, scope)`.
2. **Language-agnostic stdin/stdout plugins (`plugins = ["node ./my-plugin.mjs"]`)** — Beetle pipes `{ dir, base_url }` on stdin and reads `{ contributions, findings }` JSON from stdout. See `examples/custom-plugin/`.
