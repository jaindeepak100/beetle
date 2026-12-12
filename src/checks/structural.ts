import type { BeetleChecker, CheckerContext, Finding } from "../ir/types.js";
import { normalizeRoutePath } from "../ir/graph.js";
import { createFinding } from "../findings/fingerprint.js";

function isNoindex(robots?: string): boolean {
  return Boolean(robots && /\bnoindex\b/i.test(robots));
}

export const structuralChecker: BeetleChecker = {
  name: "beetle:structural",
  version: "1.0.0",
  requires: ["routes"],

  check(ctx: CheckerContext): Finding[] {
    const findings: Finding[] = [];
    const { graph, sitemapUrls } = ctx;

    const h1Index = new Map<string, string[]>();
    const titleIndex = new Map<string, string[]>();

    for (const route of graph.routes.values()) {
      const noindex = isNoindex(route.robots);

      // 1. Live HTTP error status
      if (route.statusCode && route.statusCode >= 400) {
        findings.push(
          createFinding({
            ruleId: "http_error_status",
            severity: "P0",
            subjectKey: route.id,
            title: `HTTP ${route.statusCode} on ${route.path}`,
            description: `Route ${route.url} returned HTTP ${route.statusCode}.`,
            evidence: [{ route: route.path, observedValue: route.statusCode, sourceType: route.sourceType, sourceLocation: route.sourceLocation }],
            affectedRoutes: [route.path],
            remediation: "Fix route handler or remove broken URL from internal links and sitemaps.",
            source: "beetle:structural",
          }),
        );
      }

      // 2. Redirect-canonical mismatch (canonical points to a different normalized URL than final URL when redirected)
      if (route.canonicalUrl && !noindex) {
        const canonPath = normalizeRoutePath(route.canonicalUrl, graph.baseUrl);
        if (route.redirectChain?.length && canonPath !== route.path) {
          findings.push(
            createFinding({
              ruleId: "redirect_canonical_loop",
              severity: "P0",
              subjectKey: route.id,
              title: `Redirect–canonical mismatch on ${route.path}`,
              description: `Route redirected to ${route.path} but emits canonical "${route.canonicalUrl}".`,
              evidence: [{ route: route.path, observedValue: route.canonicalUrl, excerpt: route.redirectChain.join(" | "), sourceType: route.sourceType }],
              affectedRoutes: [route.path],
              remediation: "Ensure final URL and <link rel='canonical'> match exactly (including trailing slash).",
              source: "beetle:structural",
            }),
          );
        }
      }

      // 3. Missing <title> or <h1> on indexable routes
      if (!noindex && !route.title) {
        findings.push(
          createFinding({
            ruleId: "missing_title",
            severity: "P1",
            subjectKey: route.id,
            title: `Missing <title> on ${route.path}`,
            description: `Indexable route ${route.path} has no <title> element.`,
            evidence: [{ route: route.path, selector: "title", sourceType: route.sourceType, sourceLocation: route.sourceLocation }],
            affectedRoutes: [route.path],
            remediation: "Add a unique, descriptive <title> tag.",
            source: "beetle:structural",
          }),
        );
      }

      if (!noindex && route.h1s.length === 0) {
        findings.push(
          createFinding({
            ruleId: "missing_h1",
            severity: "P2",
            subjectKey: route.id,
            title: `Missing <h1> on ${route.path}`,
            description: `Indexable route ${route.path} has no <h1> heading.`,
            evidence: [{ route: route.path, selector: "h1", sourceType: route.sourceType, sourceLocation: route.sourceLocation }],
            affectedRoutes: [route.path],
            remediation: "Add one clear, unique <h1> heading per indexable page.",
            source: "beetle:structural",
          }),
        );
      }

      // Collect global H1 / Title collision indexes for indexable routes
      if (!noindex) {
        const h1 = route.h1s[0];
        if (h1) {
          const list = h1Index.get(h1) ?? [];
          list.push(route.path);
          h1Index.set(h1, list);
        }
        if (route.title) {
          const list = titleIndex.get(route.title) ?? [];
          list.push(route.path);
          titleIndex.set(route.title, list);
        }
      }
    }

    // 4. Global duplicate <h1> collisions across distinct indexable routes
    for (const [h1, paths] of h1Index.entries()) {
      if (paths.length > 1) {
        findings.push(
          createFinding({
            ruleId: "duplicate_h1",
            severity: "P2",
            subjectKey: `h1:${h1.toLowerCase()}`,
            title: `Duplicate <h1> across ${paths.length} routes: "${h1.slice(0, 60)}"`,
            description: `${paths.length} indexable routes share the exact same <h1> heading.`,
            evidence: paths.slice(0, 5).map((p) => ({ route: p, selector: "h1", observedValue: h1 })),
            affectedRoutes: paths,
            remediation: "Make each indexable route's <h1> specific to its entity or topic.",
            source: "beetle:structural",
          }),
        );
      }
    }

    // 5. Global duplicate <title> collisions
    for (const [title, paths] of titleIndex.entries()) {
      if (paths.length > 1) {
        findings.push(
          createFinding({
            ruleId: "duplicate_title",
            severity: "P2",
            subjectKey: `title:${title.toLowerCase()}`,
            title: `Duplicate <title> across ${paths.length} routes: "${title.slice(0, 60)}"`,
            description: `${paths.length} indexable routes share the exact same <title>.`,
            evidence: paths.slice(0, 5).map((p) => ({ route: p, selector: "title", observedValue: title })),
            affectedRoutes: paths,
            remediation: "Give each indexable route a distinct <title>.",
            source: "beetle:structural",
          }),
        );
      }
    }

    // 6. Sitemap URL pointing to a noindex route
    if (sitemapUrls.size > 0) {
      const sitemapPaths = new Set<string>();
      for (const u of sitemapUrls) {
        sitemapPaths.add(normalizeRoutePath(u, graph.baseUrl));
      }
      for (const route of graph.routes.values()) {
        if (isNoindex(route.robots) && sitemapPaths.has(route.path)) {
          findings.push(
            createFinding({
              ruleId: "noindex_in_sitemap",
              severity: "P1",
              subjectKey: route.id,
              title: `Noindex route listed in sitemap: ${route.path}`,
              description: `Route ${route.path} emits robots="${route.robots}" but is included in sitemap XML.`,
              evidence: [{ route: route.path, observedValue: route.robots, sourceLocation: route.sourceLocation }],
              affectedRoutes: [route.path],
              remediation: "Remove noindex pages from sitemap XML so Googlebot does not waste crawl budget.",
              source: "beetle:structural",
            }),
          );
        }
      }
    }

    return findings;
  },
};
