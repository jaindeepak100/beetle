# Beetle — Open-Source Website Integrity Engine

**Beetle** is an open-source (MIT) **Website Integrity Engine** built in TypeScript/Node.js that detects structural, factual, numerical, and cross-page inconsistencies across an entire website.

Most QA tools test one page at a time (links, HTML syntax, or Lighthouse). Beetle answers the missing system-level question:

> **Does the website remain internally consistent as a complete system?**

## Example Output (What Beetle Catches & Why It Matters)

When Beetle finds a defect, it groups issues by category and explains **what is wrong**, **what it can hurt**, and **how to fix it**:

```markdown
# Beetle Website Integrity Report — https://shop.example.com [FAIL]

**Scan Summary:** Mode `fast` · **420** routes · **6** templates · **185** entities · **370** facts · **812** observations
**Severity Breakdown:** P0 (Blocker)=2 · P1 (High)=0 · P2 (Medium)=1 · P3 (Low)=0

## Issues Found by Category

### Data & Factual Consistency (1)
- **[P0] `cross_route_fact_contradiction`** — **1 instance(s)** _(beetle:entity-numerical)_
  - **What is wrong:** Conflicting `price` for `product:pro-plan`: `199 USD` on `/pricing` vs `249 USD` on `/compare/pro-vs-team` (same scope `{ region: "US" }`)
  - **What it can hurt:** Visitors and AI answer engines see conflicting numbers for the same product on different pages, directly eroding trust and conversions.
  - **Affected routes:** /pricing, /compare/pro-vs-team
  - **How to fix:** Unify all routes and JSON artifacts onto a single versioned data snapshot.

### Google Rich Results & Structured Data (1)
- **[P0] `gsc_rich_result_critical`** — **1 instance(s)** _(beetle:gsc-schema)_
  - **What is wrong:** GSC critical `Event` fields missing on `/events/launch-2026`: `location, startDate`
  - **What it can hurt:** Google Search Console will reject this page's Rich Result and send critical error alerts, costing you rich snippets and organic CTR.
  - **Affected routes:** /events/launch-2026
  - **How to fix:** Add required `Event` properties (`location`, `startDate`) to the JSON-LD block.
```

> **Zero False Positives Across Scopes:** If `/pricing` shows `199 USD` (`{ region: "US" }`) and `/eu/pricing` shows `189 EUR` (`{ region: "EU" }`), Beetle's Fact Comparability Engine classifies them as `NOT_COMPARABLE` — never a false contradiction.

## Why Beetle?

- **Versioned SiteGraph IR (`irVersion: "1.0"`):** Models routes, templates, entities, facts, relationships, and multi-source observations (`build | live | browser | external`) without silently overwriting conflicts.
- **Fact Comparability Engine:** Evaluates entity, predicate, generic `scope`, explicit `unit` conversions, and temporal validity (`CONSISTENT | CONTRADICTION | NOT_COMPARABLE | INCONCLUSIVE`) so different seasons, regions, or currencies never cause false positives.
- **Built-in Integrity Checkers:** Cross-route contradictions, sibling-card statistical entropy leaks, Google Search Console Rich Result pre-flight validation (`Event`/`SportsEvent`, `Dataset`, `Article`, `Product`, `FAQPage`, `BreadcrumbList`, `VideoObject`, `Recipe`), homepage soft-404s, chrome drift, and template leaks.
- **First-Class OSS Adapters:** Directly imports proven JS QA libraries (`linkinator`, `html-validate`, optional pure-`playwright` extreme-route visual checks, optional `lighthouse`, and `librecrawl` REST/JSON ingest) into one normalized finding model.
- **Explicit Policy Gates & 6-State Baselines:** Fail CI on explicit severity/regression policies (`NEW | PERSISTING | RESOLVED | CHANGED | SUPPRESSED | REAPPEARED`) with Markdown, AI-agent `--json`, and GitHub Code Scanning `--sarif` outputs.
- **Zero Telemetry & SSRF-Hardened:** Local-first, streaming DOM processing (bounded memory), content-hash `.beetle-cache/`, and strict private/metadata IP blocking.

## Quickstart

```bash
npm install -D beetle-qa
npx beetle init
npx beetle gate ./public --base-url https://example.com
```

### Modes

```bash
beetle fast ./public --base-url https://example.com --json
beetle visual ./public --base-url https://example.com
beetle live --url https://example.com
beetle baseline ./public --base-url https://example.com
beetle gate ./public --base-url https://example.com --sarif
beetle graph ./public --entity product:widget
```

## Extensibility (3 Clean Primitives)

Create a `beetle.config.mjs` to add custom **Extractors**, **Checkers**, or **Adapters**:

```js
import { defineConfig, defineExtractor, defineChecker } from "beetle-qa";

export default defineConfig({
  dir: "./public",
  baseUrl: "https://example.com",
  baselinePath: "./beetle-baseline.json",
  enabledAdapters: {
    linkinator: true,
    htmlValidate: true,
  },
  gate: {
    failOn: ["P0"],
    failOnNewFindings: false,
    failOnRegression: true,
  },
});
```

## License

MIT — see [LICENSE](./LICENSE).
