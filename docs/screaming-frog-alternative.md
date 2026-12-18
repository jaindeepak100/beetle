# Beetle vs. Screaming Frog, Lighthouse & Link Checkers for CI/CD

If you deploy static or hybrid sites (Cloudflare Workers/Pages, Astro, Next.js, Hugo, Eleventy, Vercel, Netlify), most website auditors force an awkward trade-off: desktop GUIs that can't gate a PR, or heavy Node/Playwright suites that take minutes per build.

## Feature Comparison

| Capability | **Beetle (MIT, Rust)** | Screaming Frog ($259/yr) | Lighthouse CI | Link Checkers |
|---|:---:|:---:|:---:|:---:|
| **Audit 2,500+ pages pre-deploy** | **< 1 second** | Minutes (crawl) | Minutes | 2–5s (links only) |
| **Hosting trailing-slash vs. canonical loop check** | **Yes (`wrangler.jsonc` / `vercel.json`)** | Crawl-only | No | No |
| **Cross-page numeric contradiction detector** | **Yes** | No | No | No |
| **Header / footer / CSS / dark-mode drift** | **Yes (template-grouped)** | No | No | No |
| **Mobile 4G Core Web Vitals (`beetle perf`)** | **Yes (zero Node.js)** | Via PSI API | Yes (Node.js) | No |
| **Dead buttons & mobile overflow (`beetle visual`)** | **Yes (zero Playwright)** | No | No | No |
| **AI Coding Agent MCP (`beetle mcp`)** | **Yes (built-in)** | No | No | No |
| **GitHub Action PR comments + SARIF** | **Yes (`action.yml`)** | No | Partial | Partial |

## 5-Line GitHub Actions Gate

```yaml
- uses: jaindeepak100/beetle@v0.5.2
  with:
    dir: ./public
    base-url: https://yoursite.com
    pr-comment: "true"
```
