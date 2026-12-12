#!/usr/bin/env node
/**
 * Example external Beetle plugin (stdin/stdout JSON protocol).
 *
 * Beetle pipes `{ "dir": "./dist", "base_url": "https://shop.example.com" }` to stdin
 * and reads `{ "contributions": [...], "findings": [...] }` from stdout.
 *
 * Write plugins in any language (Node, Python, Go, Ruby, Bash).
 */
import fs from "node:fs";
import path from "node:path";

const raw = fs.readFileSync(0, "utf8").trim();
const input = raw ? JSON.parse(raw) : {};
const buildDir = input.dir || "./dist";

const contributions = [];
const findings = [];

// Example: ingest a static catalog.json alongside HTML pages so Beetle catches
// HTML <-> JSON price drift automatically via its Fact Comparability Engine.
const catalogPath = path.join(buildDir, "catalog.json");
if (fs.existsSync(catalogPath)) {
  const catalog = JSON.parse(fs.readFileSync(catalogPath, "utf8"));
  const now = new Date().toISOString();
  for (const item of catalog.products || []) {
    const entityId = `product:${item.sku}`;
    const obsId = `obs:catalog:${item.sku}:price`;
    contributions.push({
      observations: [
        {
          id: obsId,
          route_id: "route:/catalog.json",
          source_type: "build",
          observed_at: now,
          selector: `$.products[sku=${item.sku}].price`,
          content_hash: "catalog-json",
          excerpt: `${item.price} ${item.currency || "USD"}`,
          provenance: "example:catalog-json-plugin",
        },
      ],
      entities: [
        {
          id: entityId,
          entity_type: "product",
          names: [item.name || item.sku],
          fact_ids: [],
          relationship_ids: [],
        },
      ],
      facts: [
        {
          id: "",
          entity_id: entityId,
          predicate: "price",
          value: Number(item.price),
          datatype: "currency",
          unit: item.currency || "USD",
          scope: {},
          observation_ids: [obsId],
        },
      ],
    });
  }
}

process.stdout.write(JSON.stringify({ contributions, findings }));
