# Reproducible Beetle Benchmark & Contradiction Demo

This directory contains a self-contained, deterministic 1,500-route static site generator (`generate_fixture.py`) and benchmark runner (`run.sh`) so anyone can verify Beetle's speed and cross-route semantic checks locally.

## What the Fixture Plants

`generate_fixture.py` generates a realistic Cloudflare Workers static site (`fixture-1500/wrangler.jsonc` + `fixture-1500/public/`, 1,500 HTML routes) with four intentional pre-deploy defects and zero unrelated noise:

1. **Cross-route price contradiction (`P0`)**: Schema.org `Product` `@id: https://acme.example/products/pro` declares `$19 USD` on `/pricing` and `$29 USD` on `/faq`.
2. **Hosting trailing-slash vs. canonical loop (`P0`)**: `wrangler.jsonc` sets `"html_handling": "drop-trailing-slash"` while 3 routes declare trailing-slash `<link rel="canonical">` URLs.
3. **Broken internal link (`P0`)**: `/blog/launch` links to `/pricing-old`.
4. **Template asset version drift (`P2`)**: 5 legacy docs pages load `/core.css?v=1` while the other 1,495 routes load `/core.css?v=4`.

## Reproduce Locally

```bash
cargo build --release
./bench/run.sh
```

If `hyperfine` and/or `lychee` are installed on your machine, `run.sh` automatically runs `hyperfine --warmup 1 --runs 5` and compares `beetle fast` alongside `lychee --offline` on the exact same `fixture-1500/public` directory.

## Reference Results

- **Hardware**: Apple M4 (10-core CPU), macOS, warm filesystem cache
- **Corpus**: 1,500 HTML routes (~1.3 KB each, JSON-LD + links + CSS + `wrangler.jsonc`)
- **Command**: `./target/release/beetle fast bench/fixture-1500/public --base-url https://acme.example --format llm`
- **Timing (5 runs after 1 warmup)**: **120.3 ms mean** (median `119.8 ms`, min `118.4 ms`, max `123.9 ms`)
- **Findings**: `active=8 (P0=3, P1=0, P2=5, P3=0)` — 0 false positives.

```text
BEETLE status=FAIL routes=1500 duration_ms=109 active=8 (P0=3 P1=0 P2=5 P3=0)
GATE_FAIL: 3 active P0 finding(s) violate gate.fail_on

[P0] broken_internal_link (count=1, method=deterministic)
  - /blog/launch: Broken internal link to /pricing-old on /blog/launch

[P0] cross_route_fact_contradiction (count=1, method=deterministic)
  - /faq: Conflicting price for product:products-pro: 29.0 USD vs 19.0 USD

[P0] redirect_canonical_loop (count=1, method=deterministic)
  - /blog/launch: Trailing-slash redirect vs. canonical conflict on 3 routes (wrangler.jsonc (html_handling=drop-trailing-slash))

[P2] asset_version_drift (count=5, method=deterministic)
  - /docs/page-0001 .. /docs/page-0005: Stale asset version /core.css?v=1 (latest is ?v=4)
```
