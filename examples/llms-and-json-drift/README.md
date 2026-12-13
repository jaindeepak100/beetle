# `/llms.txt` Parity & HTML ↔ JSON API Drift

## What This Example Means (Real-World Story)

Modern websites don't just serve HTML to humans — they serve JSON feeds to apps and `/llms.txt` to AI assistants (ChatGPT, Claude, Perplexity).

In this example, your team updated `/pricing` to **$99/mo**, forgot to regenerate `data/pricing.json` (which still says **$129/mo**), and left a deleted guide (`/docs/missing-guide`) plus an internal `noindex` beta page (`/secret-beta`) inside `/llms.txt`. Normal link checkers never compare HTML against JSON files or audit `/llms.txt` — **Beetle catches all three before AI answer engines cite stale prices or dead links.**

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
