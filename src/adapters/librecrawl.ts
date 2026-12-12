import fs from "node:fs";
import type { AdapterContext, AdapterResult, BeetleAdapter, Finding } from "../ir/types.js";
import { assertSafeUrl } from "../ingestion/ssrf.js";
import { createFinding } from "../findings/fingerprint.js";

export interface LibreCrawlRow {
  url?: string;
  status_code?: number;
  status?: number;
  title?: string;
  meta_description?: string;
  h1?: string;
  canonical?: string;
  redirect_url?: string;
  redirect_chain?: string[];
  response_time?: number;
  response_time_ms?: number;
  depth?: number;
  is_orphan?: boolean;
  word_count?: number;
}

/**
 * First-class, opt-out LibreCrawl adapter (`enabledAdapters.librecrawl !== false`).
 * Connects automatically to a local LibreCrawl REST API (`http://127.0.0.1:5000` or
 * `LIBRECRAWL_URL` / `enabledAdapters.librecrawlUrl`) or ingests a LibreCrawl JSON export
 * (`enabledAdapters.librecrawlJsonPath`), normalizing HTTP errors, redirect chains,
 * canonical mismatches, missing meta tags, slow pages, and orphan URLs into Beetle findings.
 */
export const librecrawlAdapter: BeetleAdapter = {
  name: "librecrawl",
  version: "1.1.0",
  capabilities: ["live-http-crawl", "status-codes", "redirects", "canonicals", "meta", "orphans", "latency"],
  modes: ["live"],

  async run(ctx: AdapterContext): Promise<AdapterResult> {
    const start = Date.now();

    // First-class opt-out: enabled by default in `live` mode unless explicitly set to `false`
    if (ctx.config.enabledAdapters?.librecrawl === false) {
      return {
        adapter: "librecrawl",
        version: "1.1.0",
        findings: [],
        skipped: true,
        skipReason: "opted out in config (enabledAdapters.librecrawl = false)",
        durationMs: Date.now() - start,
      };
    }

    const jsonPath = ctx.config.enabledAdapters?.librecrawlJsonPath;
    const apiUrl =
      ctx.config.enabledAdapters?.librecrawlUrl ??
      process.env["LIBRECRAWL_URL"] ??
      "http://127.0.0.1:5000/api/v1/export/json";

    let rows: LibreCrawlRow[] = [];
    let lcIssues: LibreCrawlIssue[] = [];

    if (jsonPath && fs.existsSync(jsonPath)) {
      const parsed = JSON.parse(fs.readFileSync(jsonPath, "utf8")) as unknown;
      rows = extractRows(parsed);
      lcIssues = extractIssues(parsed);
    } else {
      try {
        await assertSafeUrl(apiUrl, { allowLocalhost: true });
        const res = await fetch(apiUrl, { signal: AbortSignal.timeout(8_000) });
        if (!res.ok) {
          return {
            adapter: "librecrawl",
            version: "1.2.0",
            findings: [],
            skipped: true,
            skipReason: `LibreCrawl API at ${apiUrl} returned HTTP ${res.status} (set enabledAdapters.librecrawl = false to opt out)`,
            durationMs: Date.now() - start,
          };
        }
        const parsed = (await res.json()) as unknown;
        rows = extractRows(parsed);
        lcIssues = extractIssues(parsed);
      } catch {
        return {
          adapter: "librecrawl",
          version: "1.2.0",
          findings: [],
          skipped: true,
          skipReason: `no local LibreCrawl server detected at ${apiUrl} (start LibreCrawl or pass librecrawlJsonPath; set enabledAdapters.librecrawl = false to opt out)`,
          durationMs: Date.now() - start,
        };
      }
    }

    const findings: Finding[] = [];
    for (const row of rows) {
      const url = (row.url ?? "").trim();
      if (!url) continue;
      const status = row.status_code ?? row.status ?? 200;

      // 1. Rate-limiting (HTTP 429) vs true broken HTTP 4xx / 5xx status
      if (status === 429) {
        findings.push(
          createFinding({
            ruleId: "librecrawl_rate_limited",
            severity: "P2",
            subjectKey: `librecrawl:429:${url}`,
            title: `Crawler rate-limited (HTTP 429) on ${url}`,
            description: `Origin/CDN returned HTTP 429 Too Many Requests during live crawl of ${url}.`,
            evidence: [{ route: url, observedValue: 429, sourceType: "external" }],
            affectedRoutes: [url],
            remediation: "Lower crawl concurrency / increase delay, or verify CDN rate-limit rules don't throttle legitimate search bots.",
            source: "adapter:librecrawl",
          }),
        );
        continue;
      }

      if (status >= 400) {
        findings.push(
          createFinding({
            ruleId: "librecrawl_http_error",
            severity: "P0",
            subjectKey: `librecrawl:http:${url}`,
            title: `HTTP ${status} error on ${url}`,
            description: `LibreCrawl live HTTP crawl received status ${status} for ${url}.`,
            evidence: [{ route: url, observedValue: status, sourceType: "external" }],
            affectedRoutes: [url],
            remediation: "Restore the route handler, return a clean 301 redirect to the canonical page, or remove all internal links and sitemap entries pointing here.",
            source: "adapter:librecrawl",
          }),
        );
        continue;
      }

      const isAssetUrl = /\.(?:svg|png|jpe?g|webp|gif|ico|css|js|mjs|json|xml|woff2?|ttf|pdf)(?:\?|$)/i.test(url);

      // 2. Redirect chains (>= 2 hops)
      if (row.redirect_chain && row.redirect_chain.length >= 2) {
        findings.push(
          createFinding({
            ruleId: "librecrawl_redirect_chain",
            severity: "P2",
            subjectKey: `librecrawl:redir:${url}`,
            title: `Multi-hop redirect chain (${row.redirect_chain.length} hops) from ${url}`,
            description: `URL ${url} bounces through ${row.redirect_chain.length} redirects: ${row.redirect_chain.join(" -> ")}.`,
            evidence: [{ route: url, observedValue: row.redirect_chain, sourceType: "external" }],
            affectedRoutes: [url],
            remediation: "Point internal links and redirects directly to the final canonical destination URL.",
            source: "adapter:librecrawl",
          }),
        );
      }

      // 3. Missing meta description on 200 OK HTML pages only (skip static image/CSS/JS assets)
      if (status === 200 && !isAssetUrl && row.meta_description !== undefined && row.meta_description.trim() === "") {
        findings.push(
          createFinding({
            ruleId: "librecrawl_missing_meta_description",
            severity: "P3",
            subjectKey: `librecrawl:meta-desc:${url}`,
            title: `Missing meta description on ${url}`,
            description: `LibreCrawl observed an empty or missing <meta name="description"> tag on ${url}.`,
            evidence: [{ route: url, selector: 'meta[name="description"]', sourceType: "external" }],
            affectedRoutes: [url],
            remediation: "Add a concise 120–155 character meta description summarizing the page's unique value.",
            source: "adapter:librecrawl",
          }),
        );
      }

      // 4. Slow server response time (> 1500ms TTFB; LibreCrawl reports response_time in ms)
      const latencyMs =
        row.response_time_ms ??
        (row.response_time !== undefined
          ? row.response_time > 50 ? row.response_time : row.response_time * 1000
          : undefined);
      if (latencyMs !== undefined && latencyMs > 1500) {
        findings.push(
          createFinding({
            ruleId: "librecrawl_slow_response",
            severity: "P2",
            subjectKey: `librecrawl:slow:${url}`,
            title: `Slow server response (${Math.round(latencyMs)}ms) on ${url}`,
            description: `Live HTTP response time for ${url} was ${Math.round(latencyMs)}ms (> 1500ms budget).`,
            evidence: [{ route: url, observedValue: Math.round(latencyMs), sourceType: "external" }],
            affectedRoutes: [url],
            remediation: "Add edge caching (Cache-Control s-maxage) or optimize origin/Worker rendering.",
            source: "adapter:librecrawl",
          }),
        );
      }

      // 5. Orphan page detected by crawl graph
      if (row.is_orphan) {
        findings.push(
          createFinding({
            ruleId: "librecrawl_orphan_page",
            severity: "P2",
            subjectKey: `librecrawl:orphan:${url}`,
            title: `Orphan page with zero internal links: ${url}`,
            description: `LibreCrawl found ${url} in sitemaps/seeds with zero incoming internal links from the rest of the site.`,
            evidence: [{ route: url, sourceType: "external" }],
            affectedRoutes: [url],
            remediation: "Link to this page from a relevant hub/index page so search engines and users can discover it.",
            source: "adapter:librecrawl",
          }),
        );
      }
    }

    // 6. Normalize LibreCrawl's native `issues[]` analyzer output
    const isLocalOrigin = (u: string) => /^https?:\/\/(?:127\.0\.0\.1|localhost)(?::\d+)?/i.test(u);
    for (const iss of lcIssues) {
      const url = (iss.url ?? "").trim();
      const issueName = (iss.issue ?? "").trim();
      if (!url || !issueName) continue;
      // Skip expected localhost-vs-prod canonical warnings and already-handled 429/slow rows
      if (isLocalOrigin(url) && issueName === "Canonical URL Different") continue;
      if (issueName.includes("429") || issueName === "Moderate Response Time") continue;
      if (/\.(?:svg|png|jpe?g|webp|gif|ico|css|js|json|xml)(?:\?|$)/i.test(url)) continue;

      const slug = issueName.toLowerCase().replace(/[^a-z0-9]+/g, "_").replace(/^_|_$/g, "");
      findings.push(
        createFinding({
          ruleId: `librecrawl_${slug}`,
          severity: mapLibreCrawlIssueSeverity(iss.type, issueName),
          subjectKey: `librecrawl:iss:${slug}:${url}`,
          title: `${issueName} on ${url}`,
          description: iss.details ?? `LibreCrawl (${iss.category ?? "SEO"}) flagged ${issueName} on ${url}.`,
          evidence: [{ route: url, excerpt: iss.details, sourceType: "external" }],
          affectedRoutes: [url],
          source: "adapter:librecrawl",
        }),
      );
    }

    return {
      adapter: "librecrawl",
      version: "1.2.0",
      findings,
      durationMs: Date.now() - start,
    };
  },
};

export interface LibreCrawlIssue {
  url?: string;
  type?: string;
  category?: string;
  issue?: string;
  details?: string;
}

function mapLibreCrawlIssueSeverity(type?: string, issue?: string): "P0" | "P1" | "P2" | "P3" {
  const t = (type ?? "").toLowerCase();
  const name = (issue ?? "").toLowerCase();
  if (name.includes("broken internal") || name.includes("5xx") || name.includes("404")) return "P0";
  if (name.includes("no structured data") || name.includes("missing meta description")) return "P2";
  if (t === "error") return "P1";
  if (t === "warning") return "P2";
  return "P3";
}

function extractIssues(parsed: unknown): LibreCrawlIssue[] {
  if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) {
    const obj = parsed as Record<string, unknown>;
    if (Array.isArray(obj["issues"])) return obj["issues"] as LibreCrawlIssue[];
  }
  return [];
}

function extractRows(parsed: unknown): LibreCrawlRow[] {
  if (Array.isArray(parsed)) return parsed as LibreCrawlRow[];
  if (parsed && typeof parsed === "object") {
    const obj = parsed as Record<string, unknown>;
    for (const key of ["urls", "pages", "results", "data"]) {
      if (Array.isArray(obj[key])) return obj[key] as LibreCrawlRow[];
    }
  }
  return [];
}
