# Beetle — Static-Build Semantic Integrity & CI Gate

[![Release](https://img.shields.io/github/v/release/jaindeepak100/beetle?color=059669)](https://github.com/jaindeepak100/beetle/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](./LICENSE)
[![Rust](https://img.shields.io/badge/Rust-Single_Binary-orange.svg)](./Cargo.toml)

Beetle is a fast, deterministic Rust CLI (~6.4 MB single binary, MIT) that builds a **SiteGraph** of your static build (`./dist`, `./public`) before deploy to prove that your site's facts, invariants, and templates haven't silently broken or contradicted each other.

**Designed as the pre-deploy complement** to [Lychee](https://github.com/lycheeverse/lychee) (external link checking) and [Unlighthouse](https://unlighthouse.dev/) (Core Web Vitals / CrUX field data) — focused on the failure modes pure link checkers and Lighthouse miss:

- **Scoped cross-route factual contradictions (SiteGraph)** — hydrates Schema.org JSON-LD (`Product`, `Event`, `Organization`, `Article`, `Person`), `data/*.json`, `/llms.txt`, and declarative `[[declarative_facts]]` selectors while respecting `areaServed`, `inLanguage`, currency, unit conversion, and `priceValidUntil` (catching `$19` on `/pricing` vs `$29` on `/faq` without locale false positives).
- **Non-flaky CI merge gates** — 6-state baseline diff (`new`, `persisting`, `resolved`, `changed`, `suppressed`, `reappeared`), non-suppressible `[[invariants]]`, `max_baseline_growth` anti-cheating guards, SARIF/JUnit output, and template-clustered root-cause grouping.
- **Hosting & template drift** — catches Cloudflare `wrangler.jsonc` / Vercel `vercel.json` trailing-slash vs. `<link rel="canonical">` loops, stale CSS versions (`?v=1` vs `?v=4`), divergent headers/footers, missing dark-mode toggles, empty `<tbody>` tables, and broken internal links/anchors.
- **First-class coding-agent UX** — built-in offline stdio MCP server (`beetle mcp`), token-efficient `--format llm` / `--agent` output, and `SKILL.md`.

---

## Reproducible 10-Second Demo (`~120ms` for 1,500 routes)

Run the self-contained 1,500-route fixture and timing harness in [`./bench/`](./bench/README.md):

```bash
./bench/run.sh
```

```text
BEETLE status=FAIL routes=1500 duration_ms=109 active=8 (P0=3 P1=0 P2=5 P3=0)
GATE_FAIL: 3 active P0 finding(s) violate gate.fail_on

[P0] broken_internal_link (count=1, method=deterministic)
  - /blog/launch: Broken internal link to /pricing-old on /blog/launch

[P0] cross_route_fact_contradiction (count=1, method=deterministic)
  - /faq: Conflicting price for product:products-pro: 29.0 USD vs 19.0 USD

[P0] redirect_canonical_loop (count=1, method=deterministic)
  - /blog/launch: Trailing-slash redirect vs. canonical conflict on 3 routes (wrangler.jsonc (html_handling=drop-trailing-slash))

[P2] asset_version_drift (count=5, method=deterministic)
  - /docs/page-0001 .. /docs/page-0005: Stale asset version /core.css?v=1 (latest is ?v=4)
```

*Measured on Apple M4 (10-core, warm FS cache): **120.3 ms mean** across 1,500 HTML routes, 0 false positives. See [`bench/README.md`](./bench/README.md) for the fixture generator and `hyperfine` runner.*

> **Note on sparse/JS-injected markup:** Zero-config contradiction detection works best when routes emit Schema.org JSON-LD, `data/*.json`, or `/llms.txt`. For sites with custom or JS-rendered markup, configure `[[declarative_facts]]` CSS selectors in `beetle.toml` or pass `--render-cmd`.

---

## Experimental Browser Checks (Requires Local Chrome/Chromium)

Beetle also includes two **experimental, opt-in** commands that speak Chrome DevTools Protocol (CDP) directly from Rust (no Node.js or Playwright install required, **a local Chrome/Chromium binary is required**):

```bash
# Experimental: dead buttons, broken images, WCAG 2.2 AA, mobile overflow & HTML diff gallery
beetle visual ./public --base-url https://yoursite.com --screenshots ./shots

# Experimental: mobile 4G TTFB / FCP / LCP / CLS check on live URLs
beetle perf --throttle-4g https://yoursite.com/ https://yoursite.com/pricing
```

Keep your hard CI merge gates on the deterministic static engine (`beetle fast` / `beetle gate`), and use `visual` / `perf` as optional runtime checks or pair with Unlighthouse for full CrUX/Lighthouse coverage.

---

## How Beetle Fits the 2026 Landscape

| Tool | Stack & License | MCP / Agent UX | Core Strength | Where Beetle Differs |
|---|---|---|---|---|
| **Beetle (v0.6.1)** | Rust single binary (~6.4 MB) · MIT | Built-in offline stdio (`beetle mcp`), `--format llm`, `SKILL.md` | **Pre-deploy SiteGraph semantic integrity**, scoped cross-route contradictions, 6-state invariant CI gates, hosting canonical-loop & template drift | Narrower than full crawlers; focused on deterministic pre-deploy graph diffing |
| **squirrelscan** | TypeScript/binary · MIT CLI (Pro $19/mo) | Hosted & local MCP, skills, `--llm` | Broad 380+ rule site auditor, leaked secrets, JSON-LD entity map, cloud rendering (Pro) | Beetle focuses on scoped cross-route fact comparability, non-suppressible invariants & 6-state baseline diffs |
| **SiteOne Crawler** | Rust binary (+ optional GUI) · MIT | Markdown/`llms.txt` export, optional BYO-LLM | All-in-one Rust crawler (SEO/security/a11y/perf), CI gate, CDP screenshots, offline clone | Beetle targets local static-build semantic contradictions & hosting-config canonical checks rather than live crawling |
| **Unlighthouse** | Node.js + Rust (`riplh`) · MIT | `unlighthouse-mcp` (26 tools) + SQLite SQL | Whole-site Lighthouse + CrUX field data, lazy Chrome escalation, PR score budgets | **Complement:** use Unlighthouse for CWV/CrUX; Beetle for pre-deploy semantic & template integrity |
| **Lychee** | Rust · Apache-2.0 / MIT | CLI / JSON / Markdown | Mature, fast external & internal link/email checker with universal package managers | **Complement:** use Lychee for external link rot; Beetle for cross-route facts, canonicals & drift |
| **Screaming Frog** | Desktop · Proprietary (£199/yr; free ≤500 URLs) | Paid MCP server (v24/v25, DB mode + Node.js) | Deep desktop technical SEO crawler, log analysis, custom extraction | Beetle is MIT, headless, and runs in `<1s` inside PR CI on local build folders |

---

## Install & Run

### 1. Download a prebuilt binary (macOS / Linux / Windows)
Grab the latest release archive from [GitHub Releases (`v0.6.1`)](https://github.com/jaindeepak100/beetle/releases).

### 2. Or build from source via Cargo
```bash
cargo install --git https://github.com/jaindeepak100/beetle --locked
```

### 3. Run in your terminal or CI
```bash
# Compact pre-deploy semantic & structural scan
beetle fast ./public --base-url https://yoursite.com --format llm

# Hard CI gate (6-state baseline diff + SARIF upload)
beetle baseline ./public --base-url https://yoursite.com
beetle gate ./public --base-url https://yoursite.com --sarif > beetle.sarif

# Connect to Claude Code, Cursor, Windsurf, or Antigravity
beetle mcp
```

### 4. GitHub Actions (with PR comments & SARIF)
```yaml
- uses: jaindeepak100/beetle@v0.6.1
  with:
    dir: ./public
    base-url: https://yoursite.com
    pr-comment: "true"
```

---

## Docs

- [Homepage](https://jaindeepak100.github.io/beetle/)
- [Reproducible 1,500-Route Benchmark & Contradiction Fixture](./bench/README.md)
- [CricRizz Case Study (2,884 pages in 329ms)](./docs/cricrizz-case-study.md)
- [Beetle vs. 2026 Website QA Tools](./docs/screaming-frog-alternative.md)
- [Architecture Overview](./docs/architecture.md)
- [AI Coding-Agent & MCP Setup](./docs/agent-integration.md)
- [SiteGraph Specification](./docs/sitegraph-ir.md)

## License

MIT — Copyright (c) 2026 Deepak Jain ([LICENSE](./LICENSE)).
