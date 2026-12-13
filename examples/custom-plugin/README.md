# Custom Plugins, Declarative Facts & SPA Renderer Hook

Beetle extends in any language (Node, Python, Go, Bash) without writing Rust.

## Files in This Folder

- **[`beetle.toml`](./beetle.toml)** — Declarative CSS-selector fact extraction (`[[declarative_facts]]`), custom unit conversions, and plugin registration (`plugins = [...]`).
- **[`plugin.mjs`](./plugin.mjs)** — Minimal universal stdin/stdout JSON plugin: reads `{ dir, base_url }` from stdin and emits `{ contributions: [...], findings: [...] }` to stdout.
- **[`render-spa.mjs`](./render-spa.mjs)** — Optional Playwright CSR renderer hook for `beetle live --render-cmd` when crawling client-rendered React/Vite SPAs.

## Run It

```bash
# Run with declarative facts + custom stdin/stdout JSON plugin
beetle gate ./dist --config ./examples/custom-plugin/beetle.toml

# Crawl a client-rendered SPA with the optional renderer hook
beetle live --url http://localhost:3000 --allow-localhost --render-cmd "node examples/custom-plugin/render-spa.mjs"
```
