# Beetle Examples

Each folder below demonstrates a **real website failure mode that traditional QA tools miss** — along with a plain-English explanation of what it means, the exact command to run it, and what Beetle catches.

---

## 1. [demo-site/](./demo-site/) — SiteGraph Price Contradictions & Scoped Comparability (`5ms`)
Shows Beetle catching a stale `$249` vs `$199` US Pro Plan price across `/compare` and `/pricing`, a broken `/missing-docs` link, and a Google Search Console `Event` missing `startDate` & `location` — while **correctly ignoring** `/ca/pricing` (`$229 USD`, `areaServed: "CA"`) as `NOT_COMPARABLE`.

```bash
beetle gate ./examples/demo-site --base-url https://shop.example.com
```

## 2. [visual-runtime-demo/](./visual-runtime-demo/) — Pure-Rust CDP Visual & Runtime Audit (`~2.8s`)
Shows `beetle visual` (zero Node.js, zero Playwright) catching a **dead `"Start Free Trial"` button**, a **broken runtime image (`naturalWidth=0`)**, a **`+357px` mobile horizontal overflow**, and a **computed-style `<h1>` font outlier** on `/pricing` — with zero false positives on working buttons.

```bash
beetle visual ./examples/visual-runtime-demo --base-url https://app.example.com --screenshots ./shots
```

## 3. [llms-and-json-drift/](./llms-and-json-drift/) — `/llms.txt` Parity & HTML ↔ JSON Drift (`1ms`)
Shows Beetle catching `pricing/index.html` (`$99 USD`) disagreeing with `data/pricing.json` (`$129 USD`), plus `/llms.txt` linking to a missing route (`/docs/missing-guide`) and a `noindex` route (`/secret-beta`).

```bash
beetle gate ./examples/llms-and-json-drift --config ./examples/llms-and-json-drift/beetle.toml
```

## 4. [mcp-agent-loop/](./mcp-agent-loop/) — Offline Coding-Agent MCP Server (`beetle mcp`)
Copy-paste `mcp-config.json` and fix-loop prompt for **Claude Code, Cursor, Windsurf, and Antigravity** (zero cloud credits, `readOnlyHint: true`, in-memory session cache).

## 5. [custom-plugin/](./custom-plugin/) — Declarative `beetle.toml` + Universal JSON Plugins
Shows how to extract custom facts via CSS selectors, write a custom checker in Node/Python/Go/Bash via stdin/stdout JSON, or attach an optional SPA `--render-cmd` hook.

## 6. CI/CD Workflow Templates
- [github-action.yml](./github-action.yml) — Drop-in GitHub Actions SARIF gate using `jaindeepak100/beetle@v0.3.0` (~2s prebuilt binary)
- [ci.yml](./ci.yml) — Rust `cargo test` + release build workflow
- [release.yml](./release.yml) — 5-platform static `musl`/macOS/Windows release matrix with `checksums.sha256`
