# Beetle Examples

Every example below is self-contained and runnable in seconds against the `beetle` binary.

| Example | What It Demonstrates | Run Command |
|---|---|---|
| **[demo-site/](./demo-site/)** | Zero-config JSON-LD cross-route price contradiction (`$199` vs `$249`), scoped `areaServed: CA` non-contradiction, broken link, GSC Event critical | `beetle gate ./examples/demo-site --base-url https://shop.example.com` |
| **[visual-runtime-demo/](./visual-runtime-demo/)** | Pure-Rust CDP visual audit (`beetle visual`): dead button, mobile `+305px` overflow, broken runtime image (`naturalWidth=0`), computed-style `<h1>` outlier across routes | `beetle visual ./examples/visual-runtime-demo --base-url https://app.example.com --screenshots ./shots` |
| **[llms-and-json-drift/](./llms-and-json-drift/)** | HTML ↔ `data/pricing.json` pricing drift (`$99` vs `$129`) + `/llms.txt` broken & `noindex` link parity | `beetle gate ./examples/llms-and-json-drift --config ./examples/llms-and-json-drift/beetle.toml` |
| **[mcp-agent-loop/](./mcp-agent-loop/)** | Offline stdio MCP config (`beetle mcp`) for Claude Code, Cursor, Windsurf & Antigravity | See [mcp-agent-loop/README.md](./mcp-agent-loop/README.md) |
| **[custom-plugin/](./custom-plugin/)** | Declarative `beetle.toml` facts, universal stdin/stdout JSON plugin (`plugin.mjs`), and SPA `--render-cmd` hook | `beetle gate ./dist --config ./examples/custom-plugin/beetle.toml` |

## CI/CD Workflow Templates

- [github-action.yml](./github-action.yml) — Drop-in GitHub Actions SARIF gate using `jaindeepak100/beetle@v0.3.0` (~2s prebuilt binary)
- [ci.yml](./ci.yml) — Rust `cargo test` + release build workflow
- [release.yml](./release.yml) — 5-platform static `musl`/macOS/Windows release matrix with `checksums.sha256`
