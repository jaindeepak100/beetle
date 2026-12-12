# Security Policy

Beetle is designed to scan untrusted build directories and live URLs safely.

## Built-In Protections

- **SSRF & DNS-Rebinding Protection (`src/ingest.rs`):** Every live URL and redirect hop is resolved, validated against private/loopback/link-local/CGNAT/metadata IPv4 & IPv6 blocklists, and pinned into `reqwest::ClientBuilder::resolve()` before connecting.
- **Response Size Caps:** All live HTTP responses (`fetch_safe_live_page_pooled`, `robots.txt`, `sitemap.xml`, `llms.txt`) enforce a hard 10 MiB (`MAX_RESPONSE_BYTES`) body limit to prevent OOM DoS.
- **Path Containment:** Static JSON feeds (`[[json_feeds]]`) are canonicalized and verified to stay inside the configured build directory.
- **Zero Telemetry:** Beetle makes zero outbound network calls in `fast`, `gate`, `baseline`, `graph`, `explain`, or static `mcp` modes.
- **Verified Binary Downloads:** `npm/bin/beetle.js` verifies the 64-char SHA-256 digest from `checksums.sha256` and writes atomically before setting executable permissions.

## External Command Trust Boundary

- **`plugins` in `beetle.toml` & `--render-cmd`:** External plugins and SPA renderers execute user-configured binaries directly (via `split_command_args`, never `sh -c`).
- **MCP Safety (`beetle mcp`):** External `plugins` from `beetle.toml` are **disabled by default** inside `beetle mcp` so `readOnlyHint: true` remains accurate even when inspecting untrusted repositories (opt in explicitly with `allow_plugins: true`).
- Only run `beetle` with `plugins` or `--render-cmd` on repositories and commands you trust.

## Reporting a Vulnerability

Please open a private security advisory on GitHub at `https://github.com/jaindeepak100/beetle/security/advisories`.
