# Beetle Architecture

Beetle processes a website through 8 deterministic layers:

1. **Streaming Ingestion (`src/ingestion/`):** Reads static build artifacts (`dist/`/`public/`) or SSRF-hardened live HTTP responses one page at a time, computing SHA-256 content hashes and releasing DOMs immediately after extraction.
2. **Extraction (`src/extraction/`):** Runs built-in base extractors and user-registered `BeetleExtractor` plugins (backed by `.beetle-cache/`) to emit typed `GraphContribution[]`.
3. **Versioned SiteGraph IR (`src/ir/`):** Normalizes contributions into `Route`, `Template`, `Entity`, `Fact`, `Relationship`, and `Observation` nodes with lookup indexes and deterministic JSON snapshots. Conflicting facts are **preserved**, never overwritten.
4. **Fact Comparability Engine (`src/comparability/`):** Before comparing two facts, evaluates entity identity, predicate, generic `scope` dimensions, explicit `unit` conversions, and temporal validity (`CONSISTENT | CONTRADICTION | NOT_COMPARABLE | INCONCLUSIVE`).
5. **Checker Engine (`src/checks/`):** Runs Structural, Entity/Numerical, Template, and Structured Data (`google-rich-results`) checkers plus custom `BeetleChecker` plugins in parallel.
6. **External QA Adapters (`src/adapters/`):** Integrates established OSS tools (`linkinator`, `html-validate`, pure-Playwright extreme-route visual checks, `lighthouse`, `librecrawl`) into the same `Finding` schema.
7. **Findings & 6-State Baselines (`src/findings/`, `src/baseline/`):** Assigns stable fingerprints and computes `new | persisting | resolved | changed | suppressed | reappeared` transitions.
8. **Policy Quality Gate & Reporters (`src/gate/`, `src/reporters/`):** Enforces explicit CI deployment policies (`failOn`, `failOnNewFindings`, `failOnRegression`) and emits Markdown, AI-agent `--json`, and GitHub Code Scanning `--sarif`.
