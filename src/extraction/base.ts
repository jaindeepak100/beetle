import crypto from "node:crypto";
import * as cheerio from "cheerio";
import type {
  BeetleConfig,
  BeetleExtractor,
  ExtractionContext,
  GraphContribution,
  ObservationNode,
  PagePayload,
  TemplateDetectionMethod,
} from "../ir/types.js";
import { ExtractionCache } from "../cache/store.js";
import { SiteGraph } from "../ir/graph.js";

const TEMPLATE_LEAK_PATTERNS: { label: string; re: RegExp }[] = [
  { label: "empty-count-cell", re: />\s+(?:players|items|results|products)\s*</ },
  { label: "uncompiled-mustache", re: /\{\{\s*[a-zA-Z0-9_.]+\s*\}\}/ },
  { label: "raw-nan-token", re: />\s*NaN\s*</ },
  { label: "raw-undefined-token", re: />\s*undefined\s*</ },
  { label: "raw-null-token", re: />\s*null\s*</ },
  { label: "broken-style-attr", re: /style=\\"/ },
];

const SSR_EMPTY_STATE_PATTERNS: { label: string; re: RegExp }[] = [
  { label: "no-matching-posts", re: /\bNo matching posts\b/i },
  { label: "no-records-found", re: /\bNo records found\b/i },
  { label: "request-failed", re: /\bRequest failed\b/i },
];

const BROKEN_ORDINAL_RE =
  /\b\d*(?:1[123](?:st|nd|rd)|(?<!1)1th|(?<!1)2th|(?<!1)3th|[04-9](?:st|nd|rd))\b/g;

const CURRENCY_SIGN_BUG_RE = /(?:₹|\$|€|£)-\d+(?:\.\d+)?/g;

const GRAMMAR_BUG_RE = /\b1\s+(?:matches|wickets|items|products|results|reviews)\b/gi;

function detectTemplate(
  page: PagePayload,
  $: cheerio.CheerioAPI,
  config: BeetleConfig,
): { id: string; method: TemplateDetectionMethod; signature: string; confidence: number } {
  // 1. Explicit user manifest
  if (config.templateManifest) {
    for (const [pattern, tmplId] of Object.entries(config.templateManifest)) {
      if (new RegExp(pattern).test(page.path)) {
        return { id: tmplId, method: "manifest", signature: pattern, confidence: 1.0 };
      }
    }
  }

  // 2. Framework/meta template hint
  const metaTmpl = $('meta[name="beetle:template"]').attr("content")?.trim();
  if (metaTmpl) {
    return { id: metaTmpl, method: "metadata", signature: metaTmpl, confidence: 0.98 };
  }

  // 3. Structural HTML signature (top-level landmark & section tags)
  const topTags: string[] = [];
  $("body > *").each((_, el) => {
    const tag = el.type === "tag" ? el.name : "";
    if (tag && tag !== "script" && tag !== "style") {
      const cls = ($(el).attr("class") ?? "").trim().split(/\s+/).filter(Boolean).slice(0, 2).join(".");
      topTags.push(cls ? `${tag}.${cls}` : tag);
    }
  });
  const sig = topTags.slice(0, 8).join(">") || "body";

  // 4. URL pattern fallback label combined with structural signature
  const segs = page.path.split("/").filter(Boolean);
  let urlBucket = "home";
  if (segs.length === 1) urlBucket = segs[0]!;
  else if (segs.length >= 2) urlBucket = `${segs[0]}/:slug`;

  return {
    id: `tmpl:${urlBucket}`,
    method: topTags.length >= 2 ? "structural" : "url",
    signature: sig,
    confidence: topTags.length >= 2 ? 0.85 : 0.65,
  };
}

export const baseHtmlExtractor: BeetleExtractor = {
  name: "beetle:base-html",
  version: "1.1.0",
  supports: ["build", "live", "browser"],

  extract(ctx: ExtractionContext): GraphContribution[] {
    const { page, $, baseUrl, config } = ctx;
    const title = $("title").first().text().trim() || undefined;
    const description = $('meta[name="description"]').attr("content")?.trim() || undefined;
    const robots = $('meta[name="robots"]').attr("content")?.trim() || undefined;
    const canonicalUrl = $('link[rel="canonical"]').attr("href")?.trim() || undefined;

    const h1s: string[] = [];
    $("h1").each((_, el) => {
      const t = $(el).text().replace(/\s+/g, " ").trim();
      if (t) h1s.push(t);
    });

    const outgoingLinks: string[] = [];
    $("a[href]").each((_, el) => {
      const href = ($(el).attr("href") ?? "").trim();
      if (!href || href.startsWith("#") || href.startsWith("mailto:") || href.startsWith("tel:") || href.startsWith("javascript:")) {
        return;
      }
      try {
        const resolved = new URL(href, page.url);
        if (resolved.origin === new URL(baseUrl).origin) {
          outgoingLinks.push(resolved.pathname + resolved.search);
        }
      } catch {
        // Ignore unparseable hrefs (linkinator catches broken links)
      }
    });

    // Chrome signatures (<nav> and <footer> normalized link sets)
    const navHrefs: string[] = [];
    $("header nav a[href], nav a[href]").slice(0, 12).each((_, el) => {
      const h = ($(el).attr("href") ?? "").trim();
      if (h) navHrefs.push(h);
    });
    const footerHrefs: string[] = [];
    $("footer a[href]").slice(0, 20).each((_, el) => {
      const h = ($(el).attr("href") ?? "").trim();
      if (h) footerHrefs.push(h);
    });

    // Check for unstyled shared chrome:
    // Header/nav exists, no external stylesheet is linked, AND either inline <style> is absent
    // OR the header's own CSS class (e.g. .cz-nav) is never styled in inline <style>.
    const headerEl = $("header").first();
    const hasHeader = headerEl.length > 0 || $("nav").length > 0;
    const hasExternalStylesheet = $('link[rel="stylesheet"]').length > 0;
    const inlineCss = $("style").text();
    let unstyledChrome = false;
    if (hasHeader && !hasExternalStylesheet) {
      if (inlineCss.length <= 200) {
        unstyledChrome = true;
      } else {
        const headerClasses = (headerEl.attr("class") ?? "")
          .trim()
          .split(/\s+/)
          .filter(Boolean);
        if (headerClasses.length > 0 && !headerClasses.some((cls) => inlineCss.includes(`.${cls}`))) {
          unstyledChrome = true;
        }
      }
    }

    // JSON-LD extraction
    const jsonLdBlocks: unknown[] = [];
    const jsonLdErrors: string[] = [];
    $('script[type="application/ld+json"]').each((_, el) => {
      const raw = $(el).text().trim();
      if (!raw) return;
      try {
        const parsed = JSON.parse(raw);
        if (Array.isArray(parsed)) {
          jsonLdBlocks.push(...parsed);
        } else if (parsed && typeof parsed === "object" && Array.isArray((parsed as Record<string, unknown>)["@graph"])) {
          jsonLdBlocks.push(...((parsed as Record<string, unknown>)["@graph"] as unknown[]));
        } else {
          jsonLdBlocks.push(parsed);
        }
      } catch (err) {
        jsonLdErrors.push(err instanceof Error ? err.message : String(err));
      }
    });

    // Media & table stats (used for extreme-route visual sampling)
    let imageCount = 0;
    let missingImageAltCount = 0;
    $("img").each((_, el) => {
      imageCount++;
      const alt = $(el).attr("alt");
      if (alt === undefined || alt.trim() === "") missingImageAltCount++;
    });

    const tableRowCounts: number[] = [];
    $("table").each((_, el) => {
      tableRowCounts.push($(el).find("tr").length);
    });

    const domNodeCount = $("*").length;

    // Visible text analysis (preserve whitespace across adjacent block tags like </h1><p>)
    const bodyClone = $("body").clone();
    bodyClone.find("script, style, noscript").remove();
    const visibleText = (bodyClone.html() ?? "")
      .replace(/<[^>]+>/g, " ")
      .replace(/&nbsp;/gi, " ")
      .replace(/\s+/g, " ")
      .trim();
    const wordCount = visibleText ? visibleText.split(/\s+/).length : 0;

    // Template leak & formatting checks on HTML / visible text
    const templateLeaks: string[] = [];
    for (const pat of TEMPLATE_LEAK_PATTERNS) {
      if (pat.re.test(page.html)) {
        templateLeaks.push(pat.label);
      }
    }

    const ssrEmptyStates: string[] = [];
    for (const pat of SSR_EMPTY_STATE_PATTERNS) {
      if (pat.re.test(visibleText)) {
        ssrEmptyStates.push(pat.label);
      }
    }

    const brokenOrdinals = [...new Set(visibleText.match(BROKEN_ORDINAL_RE) ?? [])].slice(0, 5);
    const currencySignBugs = [...new Set(visibleText.match(CURRENCY_SIGN_BUG_RE) ?? [])].slice(0, 5);
    const grammarBugs = [...new Set(visibleText.match(GRAMMAR_BUG_RE) ?? [])].slice(0, 5);

    // High-ROI structural & accessibility signals (replicated from SiteOne + Squirrelscan)
    const hasMainLandmark = $("main, [role='main']").length > 0;

    // Skipped heading levels (e.g. h1 -> h3 without h2)
    const skippedHeadingLevels: string[] = [];
    let prevLevel = 0;
    $("h1, h2, h3, h4, h5, h6").each((_, el) => {
      const lvl = Number.parseInt(el.name.slice(1), 10);
      if (prevLevel > 0 && lvl > prevLevel + 1) {
        skippedHeadingLevels.push(`h${prevLevel}->h${lvl}`);
      }
      prevLevel = lvl;
    });

    // Unlabeled <input> / <select> / <textarea> controls
    const labelForIds = new Set<string>();
    $("label[for]").each((_, el) => {
      const f = $(el).attr("for")?.trim();
      if (f) labelForIds.add(f);
    });
    let unlabeledFormControls = 0;
    $("input, select, textarea").each((_, el) => {
      const type = ($(el).attr("type") ?? "").toLowerCase();
      if (type === "hidden" || type === "submit" || type === "button" || type === "reset") return;
      const id = $(el).attr("id")?.trim();
      const hasAria = Boolean($(el).attr("aria-label")?.trim() || $(el).attr("aria-labelledby")?.trim());
      const wrappedInLabel = $(el).parents("label").length > 0;
      const linkedLabel = Boolean(id && labelForIds.has(id));
      if (!hasAria && !wrappedInLabel && !linkedLabel) {
        unlabeledFormControls++;
      }
    });

    // WCAG 2.5.3 label-in-name mismatch (visible button/link text not contained in aria-label)
    const labelNameMismatches: string[] = [];
    $("button[aria-label], a[aria-label]").each((_, el) => {
      const aria = ($(el).attr("aria-label") ?? "").trim().toLowerCase();
      const vis = $(el).text().replace(/[^\p{L}\p{N}\s]/gu, "").replace(/\s+/g, " ").trim().toLowerCase();
      if (vis.length >= 2 && aria.length >= 2 && !aria.includes(vis)) {
        labelNameMismatches.push(`"${vis}" vs aria-label="${aria}"`);
      }
    });

    // Distinct hex colors in inline <style> for sitewide design-token sprawl detection
    const inlineHexColors = [
      ...new Set(
        (inlineCss.match(/#[0-9a-fA-F]{6}\b/g) ?? []).map((c) => c.toLowerCase()),
      ),
    ].slice(0, 60);

    // Numeric float tokens for sibling-card entropy check
    const floatMatches = visibleText.match(/\b\d+\.\d\b/g) ?? [];
    const numericTokens = floatMatches
      .map((x) => Number.parseFloat(x))
      .filter((n) => Number.isFinite(n) && n > 10 && n < 500)
      .slice(0, 40);

    // Homepage soft-404 signal
    const hasSoft404Signal =
      page.path !== "/" &&
      Boolean(config.homepageSoft404Title) &&
      (h1s.some((h) => h === config.homepageSoft404Title) ||
        title === config.homepageSoft404Title);

    const tmpl = detectTemplate(page, $, config);
    const obsId = `obs:${crypto
      .createHash("sha256")
      .update(`${page.routeId}:${page.contentHash}:base`)
      .digest("hex")
      .slice(0, 14)}`;

    const observation: ObservationNode = {
      id: obsId,
      routeId: page.routeId,
      sourceType: page.sourceType,
      observedAt: new Date().toISOString(),
      contentHash: page.contentHash,
      provenance: "beetle:base-html",
      sourceLocation: page.sourceLocation,
    };

    const contributions: GraphContribution[] = [
      {
        observations: [observation],
        templates: [
          {
            id: tmpl.id,
            detectionMethod: tmpl.method,
            structuralSignature: tmpl.signature,
            routeIds: [page.routeId],
            confidence: tmpl.confidence,
          },
        ],
        routes: [
          {
            id: page.routeId,
            url: page.url,
            path: page.path,
            canonicalUrl,
            title,
            description,
            robots,
            h1s,
            templateId: tmpl.id,
            statusCode: page.statusCode,
            redirectChain: page.redirectChain,
            outgoingLinks: [...new Set(outgoingLinks)],
            incomingLinks: [],
            entityIds: [],
            navSignature: navHrefs.join("|"),
            footerSignature: footerHrefs.join("|"),
            wordCount,
            domNodeCount,
            imageCount,
            missingImageAltCount,
            tableRowCounts,
            jsonLdBlocks,
            jsonLdErrors,
            contentHash: page.contentHash,
            sourceType: page.sourceType,
            sourceLocation: page.sourceLocation,
            rawExcerpt: visibleText.slice(0, 240),
            numericTokens,
            textFlags: {
              hasSoft404Signal,
              templateLeaks,
              ssrEmptyStates,
              brokenOrdinals,
              currencySignBugs,
              grammarBugs,
              unstyledChrome,
              hasMainLandmark,
              skippedHeadingLevels: [...new Set(skippedHeadingLevels)].slice(0, 5),
              unlabeledFormControls,
              labelNameMismatches: [...new Set(labelNameMismatches)].slice(0, 5),
              inlineHexColors,
            },
          },
        ],
      },
    ];

    // Declarative config-based fact extraction (zero-code domain facts!)
    if (config.declarativeFacts?.length) {
      for (const rule of config.declarativeFacts) {
        let entitySlug: string | undefined;
        if (rule.entityFromPath) {
          const m = page.path.match(rule.entityFromPath);
          entitySlug = m?.[1];
        } else if (rule.entitySelector) {
          entitySlug = $(rule.entitySelector).first().text().trim().toLowerCase().replace(/\s+/g, "-");
        }
        if (!entitySlug) continue;
        const rawVal = $(rule.valueSelector).first().text().trim();
        if (!rawVal) continue;

        let parsedVal: unknown = rawVal;
        if (rule.datatype === "number" || rule.datatype === "currency" || rule.datatype === "percentage") {
          const numMatch = rawVal.replace(/,/g, "").match(/-?\d+(?:\.\d+)?/);
          if (!numMatch) continue;
          parsedVal = Number.parseFloat(numMatch[0]);
        }

        const entityId = `${rule.entityType}:${entitySlug}`;
        const factObsId = `obs:${crypto
          .createHash("sha256")
          .update(`${page.routeId}:${entityId}:${rule.predicate}:${rawVal}`)
          .digest("hex")
          .slice(0, 14)}`;

        contributions.push({
          observations: [
            {
              id: factObsId,
              routeId: page.routeId,
              sourceType: page.sourceType,
              observedAt: new Date().toISOString(),
              selector: rule.valueSelector,
              contentHash: page.contentHash,
              excerpt: rawVal,
              provenance: "beetle:declarative-fact",
              sourceLocation: page.sourceLocation,
            },
          ],
          entities: [{ id: entityId, type: rule.entityType, names: [entitySlug] }],
          facts: [
            {
              entityId,
              predicate: rule.predicate,
              value: parsedVal,
              datatype: rule.datatype,
              unit: rule.unit,
              scope: rule.scope ?? {},
              observationIds: [factObsId],
            },
          ],
        });
      }
    }

    return contributions;
  },
};

/**
 * Streaming page ingestion & extraction:
 * Parses one DOM at a time, runs all applicable extractors (with content-hash caching),
 * commits typed contributions to the SiteGraph, and immediately releases the DOM.
 */
export async function ingestPagesStreaming(
  pages: Iterable<PagePayload> | AsyncIterable<PagePayload>,
  graph: SiteGraph,
  config: BeetleConfig,
  extractors: BeetleExtractor[],
  cache?: ExtractionCache,
): Promise<{ pagesProcessed: number; cacheHits: number }> {
  const configHash = crypto
    .createHash("sha256")
    .update(
      JSON.stringify({
        templateManifest: config.templateManifest ?? {},
        homepageSoft404Title: config.homepageSoft404Title ?? "",
        declarativeFacts: (config.declarativeFacts ?? []).map((f) => ({
          ...f,
          entityFromPath: f.entityFromPath?.source,
        })),
      }),
    )
    .digest("hex")
    .slice(0, 12);

  let pagesProcessed = 0;
  let cacheHits = 0;

  for await (const page of pages) {
    pagesProcessed++;
    const applicable = extractors.filter((e) => e.supports.includes(page.sourceType));
    let $: cheerio.CheerioAPI | null = null;

    for (const ext of applicable) {
      const cacheKey = cache?.computeKey(page.contentHash, ext.name, ext.version, configHash);
      if (cache && cacheKey) {
        const cached = cache.get(cacheKey);
        if (cached) {
          cacheHits++;
          graph.applyContributions(cached);
          continue;
        }
      }
      if (!$) {
        $ = cheerio.load(page.html);
      }
      const contributions = await ext.extract({
        page,
        $,
        baseUrl: config.baseUrl,
        config,
      });
      if (contributions.length) {
        graph.applyContributions(contributions);
        if (cache && cacheKey) {
          cache.set(cacheKey, contributions);
        }
      }
    }
    // DOM `$` goes out of scope here and is immediately GC-eligible!
    $ = null;
  }

  graph.finalizeLinks();
  return { pagesProcessed, cacheHits };
}
