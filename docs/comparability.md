# Fact Comparability Engine

Before Beetle flags two facts as a contradiction, `compareFacts(a, b, config)` evaluates:

1. **Entity Identity** — `a.entityId === b.entityId`
2. **Predicate Compatibility** — `a.predicate === b.predicate`
3. **Generic Scope Compatibility** — exact match across `scope: Record<string, string>` (e.g. `{ season: "2025" }` vs `{ season: "2026" }` returns `NOT_COMPARABLE`, never a false contradiction!)
4. **Temporal Validity Overlap** — `[validFrom, validUntil]` intervals must intersect
5. **Explicit Unit Compatibility** — converts only via explicit deterministic multipliers (e.g., `INR_LAKH` ↔ `INR_CR`, `USD_CENTS` ↔ `USD`, `km` ↔ `m`, `kg` ↔ `g`, plus user-configured `unitConversions`)
6. **Numeric Tolerance** — configurable `numericTolerance` (default `0.05`)

## Outcomes
- `CONSISTENT` — comparable facts agree within tolerance.
- `CONTRADICTION` — comparable facts disagree → emits P0 `cross_route_fact_contradiction` with both observations.
- `NOT_COMPARABLE` — different scope, unit, or timeframe → ignored cleanly.
- `INCONCLUSIVE` — missing/null value → never treated as inconsistent.
