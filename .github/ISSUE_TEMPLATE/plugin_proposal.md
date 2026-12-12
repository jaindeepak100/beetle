---
name: New Plugin or Rule Proposal
about: Propose a new built-in rule, declarative beetle.toml extractor, or universal JSON plugin for Beetle
labels: enhancement, plugin
---

## Rule / Plugin Name
<!-- e.g. OpenAPI-to-HTML drift checker, GraphQL schema extractor, etc. -->

## Integrity Defect Covered
<!-- What structural, factual, numerical, or cross-route inconsistency does this catch? -->

## Integration Mode
- [ ] Built-in Rust core checker (`src/checks/`)
- [ ] Declarative `beetle.toml` fact extractor (`[[declarative_facts]]`)
- [ ] Universal stdin/stdout JSON plugin (Node / Python / Go / Bash)

## Normalized Finding Mapping
<!-- How should findings map to Beetle severities (P0/P1/P2/P3), template clusters, and evidence? -->
