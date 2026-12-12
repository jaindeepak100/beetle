# SiteGraph IR (`irVersion: "1.0"`)

Beetle models a website as a versioned, serializable Intermediate Representation (`SiteGraph`) with six node types:

1. **`Route`**: Canonical URL, path, metadata, headings, outgoing/incoming links, template ID, JSON-LD blocks, and structural metrics.
2. **`Template`**: Structural HTML signature + detection method (`manifest | metadata | structural | component | url`) + confidence.
3. **`Entity`**: Canonical ID (`<type>:<slug>`), names, aliases, external IDs, linked facts, and relationships.
4. **`Fact`**: Domain-agnostic `(entityId, predicate, value, datatype, unit, scope, validFrom, validUntil, observationIds)`.
5. **`Relationship`**: Directed `(sourceEntityId, predicate, targetEntityId, observationIds)`.
6. **`Observation`**: Immutable provenance (`routeId`, `sourceType: build | live | browser | external`, `selector`, `contentHash`, `excerpt`, `sourceLocation`).

## Key Invariants
- Conflicting facts for the same `(entityId, predicate)` **never overwrite each other** — both facts and their observations are preserved so Checkers can report both sides with full evidence.
- Graph serialization (`graph.toJSON()`) is strictly deterministic for clean snapshots and diffs.
