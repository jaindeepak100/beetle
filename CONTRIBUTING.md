# Contributing to Beetle

Thank you for contributing to **Beetle**! Beetle is built around three clean, domain-agnostic extension primitives:

1. **`BeetleExtractor`** — parses page content and returns typed `GraphContribution[]` (entities, facts, relationships, observations).
2. **`BeetleChecker`** — inspects the normalized `SiteGraph` and returns evidence-backed `Finding[]`.
3. **`BeetleAdapter`** — integrates an external QA tool (e.g., `linkinator`, `html-validate`, `playwright`, `lighthouse`, `librecrawl`, or a custom accessibility engine) and normalizes its output into `Finding[]`.

## Local Setup

```bash
npm install
npm run typecheck
npm run test:ts
```

## Authoring a New Adapter

1. Create `src/adapters/<tool-name>.ts` implementing `BeetleAdapter` (or publish an independent npm package importing types from `beetle-qa`).
2. Keep heavy dependencies optional (`peerDependenciesMeta: { optional: true }`) and return a clean diagnostic notice when the peer tool isn't installed.
3. Enforce timeouts, bounded concurrency, and deterministic finding fingerprints.
4. Add unit tests under `tests/adapters/` using fixtures (no live internet calls in unit tests).

## Pull Request Checklist

- [ ] Domain-agnostic core (no site-specific hardcoding)
- [ ] `npm run typecheck` passes with zero errors
- [ ] `npm run test:ts` passes with 100% deterministic tests
- [ ] Docs and `CHANGELOG.md` updated when adding public APIs or rules
