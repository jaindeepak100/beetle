# Beetle — Catch Broken Websites Before You Ship

[![Release](https://img.shields.io/github/v/release/jaindeepak100/beetle?color=059669)](https://github.com/jaindeepak100/beetle/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](./LICENSE)
[![Rust](https://img.shields.io/badge/Rust-Single_Binary-orange.svg)](./Cargo.toml)

Point Beetle at your build folder (`./dist`, `./public`) or live URL. In **under 1 second**, it catches the real bugs that slip past unit tests and annoy users:

- **Broken links & dead pages** — 404s, broken `#anchors`, missing images, empty `<tbody>` tables
- **Pages that disagree with each other** — `$19/mo` on `/pricing` vs `$29/mo` on `/faq`
- **Design & template drift** — pages stuck on old `core.css?v=1`, pages missing dark mode, raw Unicode `▯` tofu icons, bloated `>512 KB` SVGs
- **Broken UI & slow mobile loads** — dead buttons, layout shift (CLS), mobile overflow, and real Core Web Vitals (`TTFB`, `LCP`, `CLS`) using Chrome directly — **zero Node.js, zero Playwright**

One 6 MB Rust binary. MIT licensed. Free forever.

---

## See It in 10 Seconds

### 1. Audit your build folder before deploy (`~800ms` for 2,800 pages)

```bash
beetle fast ./public --base-url https://yoursite.com --format llm
```

```text
BEETLE status=FAIL routes=2880 duration_ms=844 active=14

[P0] broken_internal_link (count=2)
  - /blog/launch: Broken internal link to /pricing-old

[P0] cross_route_fact_contradiction (count=1)
  - /pricing vs /faq: Pro Plan price is "$19" on /pricing and "$29" on /faq

[P1] empty_ssr_table (count=1)
  - /leaderboard: 1 empty <tbody> table (0 rows rendered)

[P2] asset_version_drift (count=6)
  - /legacy-page: loads /core.css?v=1 (latest is ?v=4)

[P2] theme_toggle_parity (count=4)
  - /docs/api: omits dark/light theme toggle used by the rest of the site
```

Instead of dumping 1,000 noisy lines, Beetle groups repeated errors by **template** so you fix the root cause once.

### 2. Check real mobile speed & Core Web Vitals (`beetle perf`)

```bash
beetle perf --throttle-4g https://yoursite.com/ https://yoursite.com/pricing
```

```text
Path      | Score  |  TTFB |    FCP |    LCP |   CLS |   Size | Flags
--------------------------------------------------------------------------------
/         | 94/100 |  48ms |  720ms |  980ms | 0.000 |  142KB | OK
/pricing  | 78/100 |  61ms | 1410ms | 1620ms | 0.000 |  290KB | render_blocking(4)
```

### 3. Check real browser UI (`beetle visual`)

```bash
beetle visual ./public --base-url https://yoursite.com --screenshots ./shots
```

Opens headless Chrome over native Rust CDP (no Playwright install) and flags **buttons that do nothing when clicked**, broken images (`naturalWidth === 0`), failed fonts, CLS jumps, and mobile horizontal overflow.

---

## Why Beetle Instead of Other Tools?

| What you want to check | **Beetle (v0.6.0)** | Lighthouse | Screaming Frog | Link checkers |
|---|:---:|:---:|:---:|:---:|
| Scan 2,500+ pages before deploy | **< 1 second** | Minutes | Minutes | 2–5s (links only) |
| Pages contradicting each other | **Yes** | No | No | No |
| CSS version drift, missing dark mode, empty tables | **Yes** | No | No | No |
| Mobile Core Web Vitals (`beetle perf`) | **Yes (zero Node)** | Yes (Node) | No | No |
| Dead buttons & mobile overflow (`beetle visual`) | **Yes (zero Playwright)** | No | No | No |
| Works with AI coding agents (`beetle mcp`) | **Yes (built-in)** | No | No | No |
| Price & License | **Free (MIT)** | Free | Paid ($259/yr) | Free |

---

## Install & Run

```bash
# Option 1: Prebuilt binary via cargo-binstall or npx
cargo binstall beetle-site
# or: npx beetle-site fast ./public --base-url https://yoursite.com --format llm

# Option 2: Install from source via Cargo
cargo install --git https://github.com/jaindeepak100/beetle --locked

# Option 3: Download prebuilt binary (macOS / Linux / Windows)
# https://github.com/jaindeepak100/beetle/releases

# Run compact scan on any static build folder
beetle fast ./public --base-url https://yoursite.com --format llm

# Use in CI (fails on P0s, or on new regressions after `beetle baseline ./public`)
beetle gate ./public --base-url https://yoursite.com --sarif > beetle.sarif

# Measure mobile 4G speed on live URLs
beetle perf --throttle-4g https://yoursite.com/ https://yoursite.com/blog

# Connect to Claude Code, Cursor, Windsurf, or Antigravity
beetle mcp
```

---

## Docs

- [Homepage](https://jaindeepak100.github.io/beetle/)
- [CricRizz Case Study (2,884 pages in 329ms)](./docs/cricrizz-case-study.md)
- [Beetle vs. Screaming Frog & Lighthouse CI](./docs/screaming-frog-alternative.md)
- [Architecture Overview](./docs/architecture.md)
- [AI Coding-Agent & MCP Setup](./docs/agent-integration.md)
- [SiteGraph Specification](./docs/sitegraph-ir.md)

## License

MIT — Copyright (c) 2026 Deepak Jain ([LICENSE](./LICENSE)).
