# Demo Site — Cross-Route Contradictions & Scoped Comparability

## What This Example Means (Real-World Story)

Imagine your team lowers your US Pro Plan from **$249** to **$199** on `/pricing`, forgets to update the old **$249** on `/compare`, and also sells a **$229** plan in Canada (`/ca/pricing`).

- Every page returns **HTTP 200**, has valid HTML, and passes Lighthouse — so traditional QA tools say **"All Green."**
- Meanwhile, real buyers see two conflicting US prices, Google Search Console rejects your Launch Event rich snippet because `startDate` is missing, and a naive script would falsely panic over Canada's `$229` price.
- **Beetle catches the real US contradiction (`$249` vs `$199`), flags the broken link and GSC error, and leaves Canada's `$229` alone because its `areaServed: "CA"` scope is different** — all in `~5ms` with zero config.

## What's Planted in This Example

| Route | What's Inside | Expected Beetle Result |
|---|---|---|
| `/` (`index.html`) | Links to `/missing-docs` | **[P0] `broken_internal_link`** |
| `/pricing` (`pricing/index.html`) | Schema.org `Product` (`#pro-plan`) with `price: 199 USD`, `areaServed: "US"` | Baseline US fact |
| `/compare` (`compare/index.html`) | Same `#pro-plan` entity with stale **`price: 249 USD`**, `areaServed: "US"` + `Event` missing `startDate` & `location` | **[P0] `cross_route_fact_contradiction`** (`249 USD` vs `199 USD`) + **[P0] `gsc_rich_result_critical`** |
| `/ca/pricing` (`ca/pricing/index.html`) | Same `#pro-plan` entity with **`price: 229 USD`**, **`areaServed: "CA"`** | **Zero false positive** (`NOT_COMPARABLE` because `areaServed` differs!) |

## Run It

```bash
beetle gate ./examples/demo-site --base-url https://shop.example.com
```

## Expected Output (Excerpt)

```text
# Beetle Website Integrity Report — https://shop.example.com [FAIL]
Scan Summary: Mode fast (5ms) · 4 routes · 4 templates · 1 entities · 3 facts

• [P0] broken_internal_link — Broken internal link to /missing-docs on /
• [P0] cross_route_fact_contradiction — Conflicting price for product:pro-plan: 249.0 USD vs 199.0 USD (/compare, /pricing)
• [P0] gsc_rich_result_critical — GSC critical Event fields missing on /compare: startDate, location
```
