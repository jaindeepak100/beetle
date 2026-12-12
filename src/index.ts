export * from "./ir/types.js";
export { SiteGraph, normalizeRoutePath, canonicalScopeKey } from "./ir/graph.js";
export { compareFacts } from "./comparability/engine.js";
export { createFinding, buildFingerprint } from "./findings/fingerprint.js";
export { ExtractionCache } from "./cache/store.js";
export { assertSafeUrl, isBlockedIp } from "./ingestion/ssrf.js";
export { discoverStaticSite, streamStaticPages, parseSitemapsInDir } from "./ingestion/static.js";
export { fetchSafePage } from "./ingestion/http.js";
export { baseHtmlExtractor, ingestPagesStreaming } from "./extraction/base.js";
export { structuralChecker } from "./checks/structural.js";
export { entityAndNumericalChecker } from "./checks/entity.js";
export { templateChecker } from "./checks/template.js";
export { gscSchemaChecker } from "./checks/gsc-schema.js";
export { loadBaseline, saveBaseline, applyBaselineDiff } from "./baseline/store.js";
export { evaluateGatePolicy, sortFindingsDeterministically } from "./gate/policy.js";
export { runBeetle } from "./gate/runner.js";
export { formatMarkdownReport, formatJsonReport, formatSarifReport } from "./reporters/formatters.js";

// First-class OSS Adapters
export { linkinatorAdapter } from "./adapters/linkinator.js";
export { htmlValidateAdapter } from "./adapters/html-validate.js";
export { playwrightVisualAdapter, selectExtremeRoutes } from "./adapters/playwright-visual.js";
export { lighthouseAdapter } from "./adapters/lighthouse.js";
export { librecrawlAdapter } from "./adapters/librecrawl.js";

// Typed helper builders for beetle.config.mjs / third-party plugins
import type { BeetleAdapter, BeetleChecker, BeetleConfig, BeetleExtractor } from "./ir/types.js";

export function defineConfig(config: BeetleConfig): BeetleConfig {
  return config;
}
export function defineExtractor(extractor: BeetleExtractor): BeetleExtractor {
  return extractor;
}
export function defineChecker(checker: BeetleChecker): BeetleChecker {
  return checker;
}
export function defineAdapter(adapter: BeetleAdapter): BeetleAdapter {
  return adapter;
}
