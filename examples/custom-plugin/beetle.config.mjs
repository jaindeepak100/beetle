import crypto from "node:crypto";
import { defineConfig, defineExtractor, defineChecker, createFinding } from "beetle-qa";

/**
 * Example: Custom Product Price Extractor + Margin Checker.
 * Shows how any domain plugs into Beetle's SiteGraph IR + Fact Comparability Engine
 * with zero changes to Beetle core.
 */
const productExtractor = defineExtractor({
  name: "example:product-prices",
  version: "1.0.0",
  supports: ["build", "live"],
  extract({ page, $ }) {
    const match = page.path.match(/^\/products\/([a-z0-9-]+)$/);
    if (!match) return [];
    const slug = match[1];
    const raw = $(".product-price").first().text().trim();
    const num = Number.parseFloat(raw.replace(/[^0-9.]/g, ""));
    if (!Number.isFinite(num)) return [];

    const obsId = `obs:${crypto.createHash("sha256").update(`${page.routeId}:${slug}:${num}`).digest("hex").slice(0, 12)}`;
    return [
      {
        observations: [
          {
            id: obsId,
            routeId: page.routeId,
            sourceType: page.sourceType,
            observedAt: new Date().toISOString(),
            selector: ".product-price",
            contentHash: page.contentHash,
            excerpt: raw,
            provenance: "example:product-prices",
            sourceLocation: page.sourceLocation,
          },
        ],
        entities: [{ id: `product:${slug}`, type: "product", names: [slug] }],
        facts: [
          {
            entityId: `product:${slug}`,
            predicate: "retail_price",
            value: num,
            datatype: "currency",
            unit: "USD",
            scope: { region: "US" },
            observationIds: [obsId],
          },
        ],
      },
    ];
  },
});

const negativePriceChecker = defineChecker({
  name: "example:positive-price",
  version: "1.0.0",
  requires: ["facts"],
  check({ graph }) {
    const findings = [];
    for (const fact of graph.facts.values()) {
      if (fact.predicate === "retail_price" && typeof fact.value === "number" && fact.value <= 0) {
        const obs = graph.observations.get(fact.observationIds[0] ?? "");
        const route = obs?.routeId?.replace(/^route:/, "") ?? "/";
        findings.push(
          createFinding({
            ruleId: "non_positive_price",
            severity: "P0",
            subjectKey: `${fact.entityId}::price`,
            title: `Non-positive price (${fact.value}) for ${fact.entityId}`,
            description: "Retail price must be strictly positive.",
            evidence: [{ route, observedValue: fact.value, observationId: obs?.id }],
            affectedRoutes: [route],
            entityIds: [fact.entityId],
            source: "example:positive-price",
          }),
        );
      }
    }
    return findings;
  },
});

export default defineConfig({
  dir: "./dist",
  baseUrl: "https://shop.example.com",
  baselinePath: "./beetle-baseline.json",
  extractors: [productExtractor],
  checkers: [negativePriceChecker],
  enabledAdapters: {
    linkinator: true,
    htmlValidate: true,
  },
  gate: {
    failOn: ["P0", "P1"],
    failOnNewFindings: false,
    failOnRegression: true,
  },
});
