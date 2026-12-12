# Beetle — Open-Source Website Integrity Engine

**Beetle** is an open-source (MIT) **Website Integrity Engine** built in TypeScript/Node.js that detects structural, factual, numerical, and cross-page inconsistencies across an entire website.

Most QA tools test one page at a time (links, HTML syntax, or Lighthouse). Beetle answers the missing system-level question:

> **Does the website remain internally consistent as a complete system?**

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
