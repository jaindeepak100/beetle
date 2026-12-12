# SiteGraph Intermediate Representation (IR)

Implemented in `src/ir.rs` (`IR_VERSION = "1.0"`). All JSON serialization uses `snake_case` field names.

## Node Types

- **`RouteNode`** — `id`, `url`, `path`, `canonical_url`, `title`, `description`, `robots`, `og_title`, `og_image`, `response_headers`, `h1s`, `template_id`, `status_code`, `redirect_chain`, `outgoing_links`, `incoming_links`, `anchor_ids`, `outgoing_anchors`, `local_assets`, `nav_signature`, `footer_signature`, `word_count`, `dom_node_count`, `json_ld_blocks`, `content_hash`, `source_type`, `source_location`, `numeric_tokens`, `text_flags`.
- **`TemplateNode`** — `id`, `detection_method` (`"url+dom-skeleton"`), `structural_signature`, `route_ids`, `confidence`.
- **`EntityNode`** — `id` (e.g. `product:pro-plan`), `entity_type`, `names`, `fact_ids`, `relationship_ids`.
- **`FactNode`** — `id`, `entity_id`, `predicate`, `value`, `datatype`, `unit`, `scope` (`BTreeMap<String, String>`), `valid_from`, `valid_until`, `observation_ids`.
- **`RelationshipNode`** — `id`, `source_entity_id`, `predicate`, `target_entity_id`, `observation_ids`.
- **`ObservationNode`** — `id`, `route_id`, `source_type` (`build` | `live` | `browser` | `external`), `observed_at`, `selector`, `content_hash`, `excerpt`, `provenance`, `source_location`.

## Key Invariants

1. **Preserve all observations.** Conflicting facts for the same `(entity_id, predicate)` are stored as distinct `FactNode`s rather than silently overwritten.
2. **Deterministic serialization.** All collections use `BTreeMap` / sorted `Vec` so `beetle graph ./dist` produces byte-identical snapshots across runs.
3. **Domain-agnostic core.** `scope` is an arbitrary `BTreeMap<String, String>` (e.g., `area`, `lang`, `season`, `tier`).
