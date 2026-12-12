# Fact Comparability Engine

Implemented in `src/comparability.rs` and invoked by `src/checks/entity.rs`.

Before Beetle flags two facts about the same entity as contradictory, it verifies that they are **actually comparable**.

## Comparability Criteria

Two `FactNode` values are evaluated across six dimensions:

1. **Entity identity** — Must share the same canonical `entity_id` (e.g., `product:pro-widget`).
2. **Predicate compatibility** — Must share the same `predicate` (e.g., `price`, `start_date`).
3. **Scope compatibility** — `scope` key/value maps (e.g., `{ region = "US", plan = "annual" }`) must match. Different scopes return `NOT_COMPARABLE`, never `CONTRADICTION`.
4. **Temporal validity** — `valid_from` / `valid_until` windows must overlap. Different seasons or years are `NOT_COMPARABLE`.
5. **Unit compatibility** — Built-in canonical conversion tables cover:
   - Currency: `USD`/`USD_CENTS`, `EUR`/`EUR_CENTS`, `GBP`/`GBP_PENCE`, `INR`/`INR_LAKH`/`INR_CR`
   - Data sizes: `B`, `KB`, `MB`, `GB`, `KiB`, `MiB`, `GiB`
   - Percentages: `%`, `PCT`, `PERCENT`
   - Plus **custom `unit_conversions`** configured in `beetle.toml`.
6. **Tolerance** — Numeric facts agree if either:
   - `|a - b| <= numeric_tolerance` (default `0.05`), or
   - `|a - b| / max(|a|, |b|) * 100 <= relative_tolerance_pct` (when `relative_tolerance_pct > 0`).

## Outcomes

- `CONSISTENT` — Comparable facts agree within tolerance.
- `CONTRADICTION` — Comparable facts disagree (`P0` `cross_route_fact_contradiction` with evidence from both routes).
- `NOT_COMPARABLE` — Different scope, non-overlapping time window, or incompatible units.
- `INCONCLUSIVE` — Insufficient or non-comparable datatype evidence.

## Configuring Custom Units & Relative Tolerance

```toml
numeric_tolerance = 0.05
relative_tolerance_pct = 0.5

[unit_conversions.KG]
G = 0.001
LB = 0.453592
```
