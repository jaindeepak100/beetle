# Beetle vs. 2026 Website QA Tools for CI/CD

If you deploy static or hybrid sites (Cloudflare Workers/Pages, Astro, Next.js, Hugo, Eleventy, Vercel, Netlify), most website auditors solve live crawling, external link checking, or Core Web Vitals — while leaving **pre-deploy semantic integrity** (contradictory prices/dates across routes, hosting trailing-slash canonical loops, and template drift) unchecked.

Beetle is designed as the **deterministic pre-deploy complement** to [Lychee](https://github.com/lycheeverse/lychee) (external links) and [Unlighthouse](https://unlighthouse.dev/) (CWV / CrUX).

## 2026 Feature & Positioning Comparison

| Capability | **Beetle v0.6.3 (MIT, Rust)** | **squirrelscan (MIT / Pro)** | **SiteOne Crawler (MIT, Rust)** | **Unlighthouse (MIT, Node + `riplh`)** | **Screaming Frog (Paid)** |
|---|---|---|---|---|---|
| **Pre-deploy local build scan** | **Yes (~120ms / 1,500 routes)** | Crawl / local | Live crawl | Fast static (`riplh`) + lazy Chrome | Live crawl |
| **Scoped cross-route contradictions (`SiteGraph`)** | **Yes** (JSON-LD, `data/*.json`, `llms.txt`, currency/locale) | Entity map | No | No | No |
| **6-state baseline diff & non-suppressible `[[invariants]]`** | **Yes** (`max_baseline_growth`) | Score / diff | Baseline + JUnit | Score budgets | Crawl compare |
| **Hosting trailing-slash vs. canonical loop (`wrangler.jsonc`/`vercel.json`)** | **Yes (pre-deploy)** | Crawl-only | Crawl-only | No | Crawl-only |
| **Template-clustered CSS / header / footer / dark-mode drift** | **Yes** | Partial | Partial | No | Custom extraction |
| **Core Web Vitals & CrUX field data** | Experimental `perf` (local Chrome) | Pro cloud | Basic | **Best-in-class (Lighthouse + CrUX)** | Via PSI API |
| **AI Coding Agent MCP** | **Built-in offline stdio (`beetle mcp`)** | Hosted & local MCP | Markdown / `llms.txt` | **`unlighthouse-mcp` (26 tools)** | **Paid MCP (v24/v25, DB mode)** |
| **GitHub Action PR comments + SARIF** | **Yes (`action.yml`)** | CLI / CI | CLI / JUnit | CI / PR budgets | No |

*Note: Beetle's `visual` and `perf` commands are **experimental** and require a local Chrome/Chromium binary (no Node.js or Playwright required). Keep hard CI merge gates on the deterministic static engine (`beetle fast` / `beetle gate`).*

## 5-Line GitHub Actions Gate

```yaml
- uses: jaindeepak100/beetle@v0.6.3
  with:
    dir: ./public
    base-url: https://yoursite.com
    pr-comment: "true"
```

See [`../bench/README.md`](../bench/README.md) to reproduce the 1,500-route benchmark and contradiction fixture locally.
