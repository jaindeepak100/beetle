# Security Policy

## Security Model

Beetle inspects local build outputs and (optionally) live HTTP URLs. Because URL crawling can expose SSRF and denial-of-service risks, Beetle enforces strict defaults:

1. **SSRF Protection:** Live HTTP ingestion blocks private, loopback, link-local, and cloud metadata IP ranges (`127.0.0.0/8`, `10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`, `169.254.169.254`, `::1`, `fc00::/7`, `fe80::/10`) unless `--allow-localhost` is explicitly passed for local staging verification.
2. **Redirect Validation:** Every redirect hop is re-validated against SSRF rules and capped (`maxRedirects: 5`).
3. **Resource Limits:** Strict request timeouts, response size caps (`maxBodyBytes`), bounded concurrency, and configurable page limits prevent runaway crawls.
4. **No Script Execution:** Static and HTTP ingestion never execute website JavaScript. Only the opt-in `playwright-visual` adapter renders pages in an isolated headless browser.
5. **Zero Telemetry:** Beetle never phones home, never collects analytics, and never transmits crawl data or URLs to any external service.

## Reporting a Vulnerability

Please report security vulnerabilities responsibly by opening a private Security Advisory on GitHub rather than a public issue. Include reproduction steps and affected versions. We aim to acknowledge reports within 72 hours.
