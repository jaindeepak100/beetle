# Contributing to Beetle

Thank you for contributing to Beetle! Beetle is an MIT-licensed, domain-agnostic Website Integrity Engine written in Rust.

## Core Principles

1. **Keep core domain-agnostic.** Never hardcode industry-specific or site-specific heuristics into `src/`. Domain logic belongs in `beetle.toml` (`[[declarative_facts]]`) or external stdin/stdout plugins.
2. **Deterministic first.** Every finding must carry a stable fingerprint, concrete evidence, and clear remediation.
3. **Zero bloat.** Keep the Rust binary fast, self-contained, and free of heavy runtime dependencies.

## Local Development

```bash
# Run all unit & integration tests
cargo test

# Build optimized release binary
cargo build --release

# Run Beetle on a local static build
./target/release/beetle gate ./dist
```

## Project Layout

- `src/ir.rs` — SiteGraph Intermediate Representation (`RouteNode`, `TemplateNode`, `EntityNode`, `FactNode`, `ObservationNode`, `Finding`)
- `src/ingest.rs` — Static HTML discovery & SSRF-hardened live HTTP fetching
- `src/extract.rs` — Rayon parallel streaming DOM extraction, zero-config JSON-LD auto-hydration, and precompiled declarative rules
- `src/comparability.rs` — Scope/time/unit/tolerance-aware Fact Comparability Engine
- `src/checks/` — Built-in structural, entity, template, structured-data, and accessibility checkers
- `src/baseline.rs` — 6-state baseline diff (`new`, `persisting`, `resolved`, `changed`, `suppressed`, `reappeared`) and policy gate
- `src/reporters.rs` — Template-clustered Markdown, JSON, Agent Manifest, and SARIF 2.1.0 formatters
- `src/mcp.rs` — Offline stdio JSON-RPC 2.0 MCP server (`beetle mcp`)
- `tests/integration_tests.rs` — End-to-end integration test suite

## Submitting Pull Requests

1. Add or update integration tests in `tests/integration_tests.rs` covering your change.
2. Ensure `cargo test` passes with zero compiler warnings.
3. Keep PRs focused and well-scoped.
