# Beetle Specification (`SPEC.md`)

> *Programming is theory building (Peter Naur). This document records the theory, boundaries, and non-negotiable invariants of Beetle so any human or coding agent can safely evolve the codebase without silent drift.*

## 1. Who Is It For
- Developers, CI/CD pipelines, and AI coding agents shipping static, SSR, or hybrid websites (`dist/`, `.next/`, `public/`, Astro, Hugo, SvelteKit, Next.js) or auditing live/preview URLs.
- Teams building programmatic, data-heavy, or commerce websites where a local template or data edit can silently corrupt hundreds of pages.

## 2. What It Is
Beetle (`beetle-site`) is a **single, zero-dependency native Rust binary** that models an entire website as a typed **SiteGraph IR** (`Route`, `Template`, `Entity`, `Fact`, `Relationship`, `Observation`) and runs deterministic, template-clustered integrity checks:
- **Fast static graph & factual checks (`beetle fast` / `beetle gate`):** Cross-route numeric/factual contradiction detection, JSON-LD / GSC Rich Results validation, broken links/anchors/assets, `robots.txt`/`sitemap.xml`/`llms.txt` parity, and `[[invariants]]`.
- **Differential SiteGraph Oracle (`beetle diff <ref> <cand>`):** Compare any two targets (saved `sitegraph.json` snapshot, static build directory, or live URL) to catch dropped routes, `noindex` flips, canonical regressions, and mutated entity facts.
- **Native Rust CDP Visual & Runtime Audit (`beetle visual`):** Built-in RFC 6455 WebSocket CDP client (zero Node.js, zero Playwright) for live CDN/font/image verification, dead interaction detection, computed-style outliers, CLS (`PerformanceObserver`), and multi-viewport responsive checks.
- **Offline Coding-Agent Loop (`beetle mcp` / `--agent`):** Local stdio JSON-RPC 2.0 MCP server (`beetle_gate`, `beetle_explain`, `beetle_graph`, `beetle_diff`) with zero cloud credits or telemetry.

## 3. What "Done" Looks Like
A change to Beetle is done only when:
1. It respects the core internal primitives (`RuleCatalog`, `AuditContext` + `Checker`, `SiteGraph` IR, `BEETLE_VERSION`).
2. `make check` exits `0` (`cargo clippy --all-targets -- -D warnings`, `cargo test` including property/fuzz tests, and CLI smoke checks).
3. Fast mode stays sub-second on typical sites (< 500ms on 1,500+ static pages).

## 4. Rejected Outcomes (Non-Goals)
We explicitly **reject** changes that:
- Re-introduce Node.js, Playwright, Puppeteer, or external runtime dependencies into the core binary.
- Replace deterministic pass/fail invariants with noisy 0–100 composite scores.
- Leak private/domain-specific heuristics (e.g. cricket, specific company names, hardcoded magic bounds) into the OSS core.
- Allow silent suppression of `invariant_*` or `non_suppressible_rules` via baseline files or `ignore_rules`.
- Weaken, skip, or delete failing tests to make CI green.
- Add cloud telemetry, login gates, or credit-metered features.

## 5. System Invariants
1. **Fail-Closed SSRF Guard:** `assert_safe_url` / `resolve_and_validate_url` must *always* block loopback, link-local (`169.254.0.0/16`), RFC 1918 private networks, IPv4-mapped IPv6 (`::ffff:...`), and non-`http(s)` schemes unless `allow_localhost` is explicitly `true` (and even then, never non-`http(s)`).
2. **Panic-Free Untrusted Parsing:** HTML, JSON-LD, `robots.txt`, `llms.txt`, URLs, and CLI `--render-cmd` strings are untrusted input. Parsers must never panic on malformed syntax, deep nesting, or multi-byte UTF-8 boundaries.
3. **Comparability Algebra:** `compare_facts_with_config(a, b)` must be symmetric (`outcome(a, b) == outcome(b, a)`) and reflexive (`outcome(a, a) == Consistent` for valid finite values).
4. **Single Rule Source of Truth:** Every emitted rule ID must be registered in `src/rules.rs` (`rule_spec`), never falling back silently to `"General Site Integrity"`.
5. **Single Version Constant:** CLI, MCP, and SARIF version strings must come from `BEETLE_VERSION = env!("CARGO_PKG_VERSION")`.
6. **Deterministic Output:** Findings, fingerprints, and baselines must be deterministically ordered across runs regardless of Rayon thread scheduling.
