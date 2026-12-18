# Beetle Roadmap & TODO (v0.5.2+)

## Completed in v0.5.2 (2026-12-18)
- [x] **Hosting Trailing-Slash vs. Canonical Loop Detector (`redirect_canonical_loop`, P0)** — inspects `wrangler.jsonc`/`wrangler.json` (`html_handling`) and `vercel.json` (`trailingSlash`) against `<link rel="canonical">` across all indexable routes.
- [x] **Site-Wide Header & Footer Implementation Drift (`header_implementation_drift` P1, `footer_implementation_drift` P2)** — fingerprints `<header class="...">` and `<footer class="...">` across all templates against the homepage.
- [x] **GitHub Action PR Comment & Step Summary (`action.yml`)** — adds `pr-comment: true` + `GITHUB_STEP_SUMMARY` Markdown reporting.

## Release & Distribution
- [ ] Tag and publish `v0.5.2` 5-platform GitHub Release (`beetle-darwin-arm64`, `beetle-darwin-x64`, `beetle-linux-x64`, `beetle-linux-arm64`, `beetle-win32-x64.exe` + `checksums.sha256`) and verify `npx beetle-site --version` + `cargo binstall beetle-site`.
- [ ] Publish `action.yml` to GitHub Marketplace.
- [ ] Submit `server.json` (`beetle mcp`) to Smithery, Glama, PulseMCP, and the official MCP registry.

## Next Engineering Milestones
- [ ] **Perceptual Visual Diffing (`beetle visual --diff-baseline`)** — desktop (1440px) + mobile (390px) screenshot diffing with `[data-dynamic]` masking and side-by-side HTML PR diff report.
- [ ] **Zero-Node WCAG 2.2 AA Accessibility Gate (`beetle a11y`)** — native Rust CDP contrast ratios, focus traps, and `<44x44px` tap-target checks.
- [ ] **Mobile Header Height Variance (`mobile_header_height_variance`)** in `beetle visual` (390px viewport).
