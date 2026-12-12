import {
  IR_VERSION,
  type AdapterResult,
  type BeetleAdapter,
  type BeetleChecker,
  type BeetleConfig,
  type BeetleExtractor,
  type Finding,
  type GateReport,
  type RunMode,
} from "../ir/types.js";
import { ExtractionCache } from "../cache/store.js";
import { SiteGraph } from "../ir/graph.js";
import { discoverStaticSite, streamStaticPages } from "../ingestion/static.js";
import { fetchSafePage } from "../ingestion/http.js";
import { baseHtmlExtractor, ingestPagesStreaming } from "../extraction/base.js";
import { compareFacts } from "../comparability/engine.js";
import { structuralChecker } from "../checks/structural.js";
import { entityAndNumericalChecker } from "../checks/entity.js";
import { templateChecker } from "../checks/template.js";
import { gscSchemaChecker } from "../checks/gsc-schema.js";
import { applyBaselineDiff, loadBaseline } from "../baseline/store.js";
import { evaluateGatePolicy, sortFindingsDeterministically } from "./policy.js";

export interface RunBeetleOptions {
  mode: RunMode;
  config: BeetleConfig;
  adapters?: BeetleAdapter[];
  liveUrls?: string[];
  useCache?: boolean;
}

export interface RunBeetleResult {
  report: GateReport;
  graph: SiteGraph;
}

export async function runBeetle(options: RunBeetleOptions): Promise<RunBeetleResult> {
  const { mode, config } = options;
  const graph = new SiteGraph(config.baseUrl);
  const extractors: BeetleExtractor[] = [baseHtmlExtractor, ...(config.extractors ?? [])];
  const cache = options.useCache !== false && config.cacheDir
    ? new ExtractionCache(config.cacheDir)
    : undefined;

  let sitemapUrls = new Set<string>();

  // 1. Ingestion (Build / Static vs Live HTTP)
  if (mode === "live" && options.liveUrls?.length) {
    async function* liveGen() {
      for (const u of options.liveUrls ?? []) {
        try {
          yield await fetchSafePage(u, config.baseUrl, {
            allowLocalhost: config.allowLocalhost,
          });
        } catch (err) {
          // Record failed live fetch as a synthetic error route so structural checker catches it
          const pathPart = (() => {
            try { return new URL(u).pathname; } catch { return u; }
          })();
          yield {
            routeId: `route:${pathPart}`,
            url: u,
            path: pathPart,
            html: `<html><head><title>Fetch Error</title></head><body>${String(err)}</body></html>`,
            contentHash: "fetch-error",
            sourceType: "live" as const,
            statusCode: 599,
          };
        }
      }
    }
    await ingestPagesStreaming(liveGen(), graph, config, extractors, cache);
  } else if (config.dir) {
    const discovered = discoverStaticSite(config.dir, config.maxPages ?? 5000);
    sitemapUrls = discovered.sitemapUrls;
    const stream = streamStaticPages(config.dir, config.baseUrl, discovered.htmlFiles);
    await ingestPagesStreaming(stream, graph, config, extractors, cache);
  }

  // 2. Built-in + Custom Checkers (parallel execution)
  const checkers: BeetleChecker[] = [
    structuralChecker,
    entityAndNumericalChecker,
    templateChecker,
    gscSchemaChecker,
    ...(config.checkers ?? []),
  ];

  const checkerCtx = {
    graph,
    config,
    sitemapUrls,
    compareFacts: (a: Parameters<typeof compareFacts>[0], b: Parameters<typeof compareFacts>[1]) =>
      compareFacts(a, b, config),
  };

  const checkerFindings = (
    await Promise.all(checkers.map((c) => Promise.resolve(c.check(checkerCtx))))
  ).flat();

  // 3. External Tool Adapters (parallel execution for adapters matching current mode)
  const allAdapters = [...(options.adapters ?? []), ...(config.adapters ?? [])].filter((a) =>
    a.modes.includes(mode),
  );

  const adapterResults: AdapterResult[] = await Promise.all(
    allAdapters.map(async (adapter) => {
      const start = Date.now();
      try {
        return await adapter.run({
          mode,
          targetDir: config.dir,
          baseUrl: config.baseUrl,
          graph,
          config,
        });
      } catch (err) {
        return {
          adapter: adapter.name,
          version: adapter.version,
          findings: [],
          skipped: true,
          skipReason: err instanceof Error ? err.message : String(err),
          durationMs: Date.now() - start,
        };
      }
    }),
  );

  const rawFindings: Finding[] = [
    ...checkerFindings,
    ...adapterResults.flatMap((r) => r.findings),
  ];

  // 4. Deduplicate by fingerprint & apply 6-state baseline diff
  const uniqueMap = new Map<string, Finding>();
  for (const f of rawFindings) {
    if (!uniqueMap.has(f.fingerprint)) {
      uniqueMap.set(f.fingerprint, f);
    }
  }
  const deduped = [...uniqueMap.values()];

  const baseline = loadBaseline(config.baselinePath);
  const { findings: diffed } = applyBaselineDiff(deduped, baseline);
  const sorted = sortFindingsDeterministically(diffed);

  // 5. Evaluate explicit deployment policy gate
  const gateEval = evaluateGatePolicy(sorted, config.gate, baseline !== null);

  const report: GateReport = {
    irVersion: IR_VERSION,
    baseUrl: config.baseUrl,
    mode,
    timestamp: new Date().toISOString(),
    routesScanned: graph.routes.size,
    templatesDetected: graph.templates.size,
    entitiesIndexed: graph.entities.size,
    factsIndexed: graph.facts.size,
    observationsIndexed: graph.observations.size,
    passed: gateEval.passed,
    failureReasons: gateEval.failureReasons,
    countsBySeverity: gateEval.countsBySeverity,
    countsByStatus: gateEval.countsByStatus,
    adapterSummaries: adapterResults.map((r) => ({
      adapter: r.adapter,
      version: r.version,
      findings: r.findings.length,
      skipped: r.skipped,
      skipReason: r.skipReason,
      durationMs: r.durationMs,
    })),
    findings: sorted,
  };

  return { report, graph };
}
