import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import {
  SiteGraph,
  applyBaselineDiff,
  assertSafeUrl,
  compareFacts,
  formatSarifReport,
  htmlValidateAdapter,
  linkinatorAdapter,
  loadBaseline,
  runBeetle,
  saveBaseline,
  selectExtremeRoutes,
  type BeetleConfig,
  type FactNode,
} from "../src/index.js";

function makeFact(overrides: Partial<FactNode>): FactNode {
  return {
    id: "fact:test",
    entityId: "product:widget",
    predicate: "price",
    value: 100,
    datatype: "currency",
    unit: "USD",
    scope: { region: "US" },
    observationIds: ["obs:1"],
    ...overrides,
  };
}

test("Fact Comparability Engine prevents false contradictions across scopes, units, and time", () => {
  // Same entity, predicate, scope, unit -> different values => CONTRADICTION
  const r1 = compareFacts(makeFact({ value: 199 }), makeFact({ value: 249 }));
  assert.equal(r1.outcome, "CONTRADICTION");

  // Different scopes (2025 vs 2026) => NOT_COMPARABLE (never a false positive!)
  const r2 = compareFacts(
    makeFact({ value: 45.2, scope: { season: "2025", format: "T20" } }),
    makeFact({ value: 38.1, scope: { season: "2026", format: "T20" } }),
  );
  assert.equal(r2.outcome, "NOT_COMPARABLE");

  // Explicit unit conversion (100 INR_LAKH == 1.0 INR_CR) => CONSISTENT
  const r3 = compareFacts(
    makeFact({ value: 100, unit: "INR_LAKH", scope: { season: "2027" } }),
    makeFact({ value: 1.0, unit: "INR_CR", scope: { season: "2027" } }),
  );
  assert.equal(r3.outcome, "CONSISTENT");

  // Incompatible units => NOT_COMPARABLE
  const r4 = compareFacts(
    makeFact({ value: 10, unit: "USD" }),
    makeFact({ value: 10, unit: "kg" }),
  );
  assert.equal(r4.outcome, "NOT_COMPARABLE");

  // Non-overlapping temporal validity => NOT_COMPARABLE
  const r5 = compareFacts(
    makeFact({ value: 100, validFrom: "2024-01-01", validUntil: "2024-12-31" }),
    makeFact({ value: 120, validFrom: "2025-01-01", validUntil: "2025-12-31" }),
  );
  assert.equal(r5.outcome, "NOT_COMPARABLE");
});

test("SSRF guard blocks private IPs, metadata endpoints, and non-HTTP protocols", async () => {
  await assert.rejects(() => assertSafeUrl("http://169.254.169.254/latest/meta-data/"), /SSRF/);
  await assert.rejects(() => assertSafeUrl("http://127.0.0.1:8787/"), /SSRF/);
  await assert.rejects(() => assertSafeUrl("http://10.0.0.5/admin"), /SSRF/);
  await assert.rejects(() => assertSafeUrl("http://[::1]:3000/"), /SSRF/);
  await assert.rejects(() => assertSafeUrl("file:///etc/passwd"), /protocol/);

  // Explicit localhost override works for local staging
  const ok = await assertSafeUrl("http://127.0.0.1:8787/", { allowLocalhost: true });
  assert.equal(ok.hostname, "127.0.0.1");
});

test("Controlled defect injection on unrelated e-commerce fixture + Linkinator + html-validate + SARIF", async () => {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "beetle-ecom-"));
  const cacheDir = path.join(tmpDir, ".beetle-cache");
  const baselinePath = path.join(tmpDir, "beetle-baseline.json");

  const writePage = (rel: string, html: string) => {
    const full = path.join(tmpDir, "public", rel);
    fs.mkdirSync(path.dirname(full), { recursive: true });
    fs.writeFileSync(full, html, "utf8");
  };

  // Homepage (clean)
  writePage(
    "index.html",
    `<!doctype html><html lang="en"><head><title>Acme Store</title><style>header{display:flex;padding:12px;background:#fff;color:#111;border-bottom:1px solid #ddd;}footer{padding:16px;color:#555;}main{max-width:960px;margin:0 auto;}</style></head><body><header><nav><a href="/">Home</a><a href="/products/widget">Widget</a></nav></header><main><h1>Acme Store</h1><a href="/products/widget">Buy Widget</a><a href="/compare/widget-vs-gadget">Compare</a></main><footer><a href="/about">About</a></footer></body></html>`,
  );

  // Product page: Widget priced at $199 (US) + GSC Dataset missing license + duplicate ID for html-validate
  writePage(
    "products/widget/index.html",
    `<!doctype html><html lang="en"><head><title>Widget — Acme</title><style>header{display:flex;padding:12px;background:#fff;color:#111;border-bottom:1px solid #ddd;}footer{padding:16px;color:#555;}main{max-width:960px;margin:0 auto;}</style><script type="application/ld+json">{"@context":"https://schema.org","@type":"Dataset","name":"Widget Pricing Dataset","description":"Comprehensive historical retail pricing dataset for Acme Widget across North America."}</script></head><body><header><nav><a href="/">Home</a><a href="/products/widget">Widget</a></nav></header><main><h1>Acme Widget</h1><div class="price" id="dup">$199.00</div><div id="dup">Ranked 82th in category · Save $-10.00</div><a href="/does-not-exist-404">Broken Link</a></main><footer><a href="/about">About</a></footer></body></html>`,
  );

  // Compare page: Widget priced at $249 (CONTRADICTION!) + SportsEvent missing location/startDate (GSC P0)
  writePage(
    "compare/widget-vs-gadget/index.html",
    `<!doctype html><html lang="en"><head><title>Widget vs Gadget</title><style>header{display:flex;padding:12px;background:#fff;color:#111;border-bottom:1px solid #ddd;}footer{padding:16px;color:#555;}main{max-width:960px;margin:0 auto;}</style><script type="application/ld+json">{"@context":"https://schema.org","@type":"SportsEvent","name":"Widget Launch Event"}</script></head><body><header><nav><a href="/">Home</a><a href="/products/widget">Widget</a></nav></header><main><h1>Widget vs Gadget</h1><div class="price">$249.00</div><p>Total: <span>NaN</span></p></main><footer><a href="/about">About</a></footer></body></html>`,
  );

  // Soft-404 route rendering homepage H1 + unstyled chrome (even with >200 chars of body CSS missing .site-nav!)
  writePage(
    "broken-soft-404/index.html",
    `<!doctype html><html lang="en"><head><title>Acme Store</title><style>body{margin:0;padding:0;font-family:sans-serif;background:#ffffff;color:#111111;}main{max-width:960px;margin:24px auto;padding:16px;border:1px solid #eeeeee;border-radius:8px;box-shadow:0 2px 6px rgba(0,0,0,0.05);}p{line-height:1.6;margin:12px 0;}</style></head><body><header class="site-nav"><nav><a href="/">Home</a></nav></header><main><h1>Acme Store</h1><p>No matching posts</p></main></body></html>`,
  );

  const config: BeetleConfig = {
    dir: path.join(tmpDir, "public"),
    baseUrl: "https://acme.example.com",
    cacheDir,
    homepageSoft404Title: "Acme Store",
    declarativeFacts: [
      {
        entityFromPath: /\/(?:products|compare)\/(widget)/,
        entityType: "product",
        predicate: "price",
        valueSelector: ".price",
        datatype: "currency",
        unit: "USD",
        scope: { region: "US" },
      },
    ],
    enabledAdapters: {
      linkinator: true,
      htmlValidate: true,
    },
    gate: {
      failOn: ["P0"],
      failOnNewFindings: false,
      failOnRegression: true,
    },
  };

  const { report, graph } = await runBeetle({
    mode: "fast",
    config,
    adapters: [linkinatorAdapter, htmlValidateAdapter],
  });

  const ruleIds = new Set(report.findings.map((f) => f.ruleId));

  assert.equal(report.passed, false);
  assert.ok(ruleIds.has("cross_route_fact_contradiction"), "Should detect Widget $199 vs $249 contradiction");
  assert.ok(ruleIds.has("gsc_rich_result_critical"), "Should detect SportsEvent missing location/startDate");
  assert.ok(ruleIds.has("gsc_rich_result_warning"), "Should detect Dataset missing license/creator/url");
  assert.ok(ruleIds.has("template_artifact_leak"), "Should detect NaN leak");
  assert.ok(ruleIds.has("broken_english_ordinal"), "Should detect 82th ordinal");
  assert.ok(ruleIds.has("currency_sign_typo"), "Should detect $-10.00 typo");
  assert.ok(ruleIds.has("homepage_soft_404"), "Should detect homepage soft-404");
  assert.ok(ruleIds.has("unstyled_shared_chrome"), "Should detect unstyled .site-nav chrome even with inline body CSS");
  assert.ok(ruleIds.has("ssr_empty_state_leak"), "Should detect 'No matching posts' SSR empty state");
  assert.ok(ruleIds.has("broken_link"), "Linkinator adapter should detect /does-not-exist-404");
  assert.ok(ruleIds.has("html_validate_no_dup_id"), "html-validate adapter should detect duplicate #dup ID");

  // Verify cross-route contradiction includes BOTH sides in evidence
  const contradiction = report.findings.find((f) => f.ruleId === "cross_route_fact_contradiction");
  assert.ok(contradiction && contradiction.evidence.length >= 2);
  assert.ok(contradiction.affectedRoutes.includes("/products/widget"));
  assert.ok(contradiction.affectedRoutes.includes("/compare/widget-vs-gadget"));

  // Verify SARIF v2.1.0 formatting
  const sarif = JSON.parse(formatSarifReport(report)) as { version: string; runs: { results: unknown[] }[] };
  assert.equal(sarif.version, "2.1.0");
  assert.ok((sarif.runs[0]?.results.length ?? 0) >= 8);

  // Verify Extreme-Route sampler selects routes across templates
  const sampled = selectExtremeRoutes(graph, 2);
  assert.ok(sampled.length >= 3);

  // Verify 6-state baseline save + diff (all findings become persisting on second run)
  saveBaseline(baselinePath, report.findings);
  const loaded = loadBaseline(baselinePath);
  const diffed = applyBaselineDiff(report.findings, loaded);
  assert.ok(diffed.findings.every((f) => f.status === "persisting"));

  fs.rmSync(tmpDir, { recursive: true, force: true });
});

test("SiteGraph preserves conflicting observations without overwriting and serializes deterministically", () => {
  const g = new SiteGraph("https://example.com");
  g.applyContributions([
    {
      observations: [
        { id: "obs:a", routeId: "route:/a", sourceType: "build", observedAt: "2026-01-01T00:00:00Z", contentHash: "h1", provenance: "test" },
        { id: "obs:b", routeId: "route:/b", sourceType: "live", observedAt: "2026-01-01T00:00:00Z", contentHash: "h2", provenance: "test" },
      ],
      facts: [
        { entityId: "item:1", predicate: "price", value: 10, datatype: "currency", unit: "USD", scope: {}, observationIds: ["obs:a"] },
        { entityId: "item:1", predicate: "price", value: 15, datatype: "currency", unit: "USD", scope: {}, observationIds: ["obs:b"] },
      ],
    },
  ]);

  const facts = g.getFactsByEntityPredicate("item:1", "price");
  assert.equal(facts.length, 2, "Must preserve both conflicting facts without overwriting");
  const snap1 = JSON.stringify(g.toJSON());
  const snap2 = JSON.stringify(g.toJSON());
  assert.equal(snap1, snap2, "Serialization must be deterministic");
});
