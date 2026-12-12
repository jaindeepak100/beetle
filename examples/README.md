# Beetle Examples

Try Beetle immediately without configuring anything:

## 1. Runnable Demo Site (`examples/demo-site/`)

A 4-page static storefront with intentional defects (**cross-route JSON-LD price contradiction** `199 USD` vs `249 USD`, a **scoped Canadian price** `229 USD` that Beetle proves is `NOT_COMPARABLE`, a **broken internal link**, and a **GSC Event missing `startDate`**):

```bash
beetle gate ./examples/demo-site --base-url https://shop.example.com
beetle gate ./examples/demo-site --base-url https://shop.example.com --agent
beetle visual ./examples/demo-site --base-url https://shop.example.com
```

## 2. Custom Plugin & Declarative Facts (`examples/custom-plugin/`)

- `beetle.toml` — declarative `[[declarative_facts]]` selectors and custom unit conversions
- `plugin.mjs` — universal stdin/stdout JSON plugin (works in Node, Python, Go, or Bash)
- `render-spa.mjs` — optional client-rendered SPA hook for `beetle live --render-cmd`

## 3. CI/CD Templates

- `github-action.yml` — drop-in GitHub Actions SARIF gate using `jaindeepak100/beetle@v0.3.0`
- `ci.yml` — Rust test + build workflow template
- `release.yml` — 5-platform static `musl`/macOS/Windows release matrix template
