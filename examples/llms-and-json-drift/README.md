# `/llms.txt` Parity & HTML ↔ JSON API Drift

This example demonstrates Beetle's **cross-artifact consistency engine** — catching when your rendered HTML disagrees with your public JSON feed or when your `/llms.txt` manifest sends AI crawlers to dead or `noindex` pages.

## What's Planted in This Example

| File | What's Inside | Expected Beetle Result |
|---|---|---|
| `pricing/index.html` + `data/pricing.json` | HTML displays **`99 USD`**, while `data/pricing.json` says **`129 USD`** for `product:starter` | **[P0] `cross_route_fact_contradiction`** (`129.0 USD` vs `99.0 USD`) |
| `llms.txt` | Links to `/docs/missing-guide` (does not exist) | **[P1] `llms_txt_broken_link`** |
| `llms.txt` + `secret-beta/index.html` | Links to `/secret-beta`, which has `<meta name="robots" content="noindex">` | **[P1] `llms_txt_noindex_link`** |

## Run It

```bash
beetle gate ./examples/llms-and-json-drift --config ./examples/llms-and-json-drift/beetle.toml
```

## Expected Output (Excerpt)

```text
• [P0] cross_route_fact_contradiction — Conflicting monthly_price for product:starter: 129.0 USD vs 99.0 USD (/data/pricing.json, /pricing)
• [P1] llms_txt_broken_link — /llms.txt links to missing route/file /docs/missing-guide
• [P1] llms_txt_noindex_link — /llms.txt links to noindex route /secret-beta
```
