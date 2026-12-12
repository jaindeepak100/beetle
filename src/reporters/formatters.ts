import type { Finding, GateReport, Severity } from "../ir/types.js";

function sarifLevel(sev: Severity): "error" | "warning" | "note" {
  if (sev === "P0" || sev === "P1") return "error";
  if (sev === "P2") return "warning";
  return "note";
}

interface RuleHumanMeta {
  category: string;
  impact: string;
}

const RULE_META: Record<string, RuleHumanMeta> = {
  cross_route_fact_contradiction: {
    category: "Data & Factual Consistency",
    impact: "Visitors and AI answer engines see conflicting numbers or facts for the same entity on different pages, directly eroding trust and authority.",
  },
  cricrizz_intra_page_gap_mismatch: {
    category: "Data & Factual Consistency",
    impact: "Badges/summaries contradict the numbers right below them on the same page, making the product look broken or unverified.",
  },
  cricrizz_origin_contradiction: {
    category: "Data & Factual Consistency",
    impact: "Conflicting domain classifications confuse readers and corrupt downstream search filters and comparisons.",
  },
  missing_entity_reference: {
    category: "Data & Factual Consistency",
    impact: "Pages reference entities that don't exist in your data graph, creating dead-end user journeys and broken internal graphs.",
  },
  sibling_fallback_stat_leak: {
    category: "Data & Factual Consistency",
    impact: "A hardcoded fallback number is leaking across multiple cards/pages, destroying analytical credibility across the entire template.",
  },
  gsc_rich_result_critical: {
    category: "Google Rich Results & Structured Data",
    impact: "Google Search Console will reject this page's Rich Result and send critical error alerts, costing you rich snippets and CTR.",
  },
  gsc_rich_result_warning: {
    category: "Google Rich Results & Structured Data",
    impact: "Google Search Console flags yellow enhancement warnings, limiting how prominently your page appears in search results.",
  },
  invalid_json_ld: {
    category: "Google Rich Results & Structured Data",
    impact: "Search engines cannot parse your structured data at all, disqualifying the page from Rich Results and Knowledge Graph signals.",
  },
  schema_missing_entity_id: {
    category: "Google Rich Results & Structured Data",
    impact: "Without a stable @id URI, Google's Knowledge Graph treats repeated Organization/WebSite declarations on different pages as separate entities, weakening brand authority.",
  },
  nav_set_divergence: {
    category: "Template, Layout & Visual Integrity",
    impact: "Pages with a different header navigation confuse visitors and break sitewide internal link equity flow.",
  },
  missing_main_landmark: {
    category: "Accessibility & Semantic Structure",
    impact: "Screen readers and keyboard users cannot skip directly to main content, hurting accessibility compliance and semantic parsing.",
  },
  skipped_heading_levels: {
    category: "Accessibility & Semantic Structure",
    impact: "Jumping heading levels (e.g., H1 straight to H3) breaks document outline navigation for assistive tech and weakens topical hierarchy.",
  },
  unlabeled_form_control: {
    category: "Accessibility & Semantic Structure",
    impact: "Screen readers cannot announce what search boxes or filter dropdowns do, blocking keyboard/assistive users from using core tools.",
  },
  label_content_name_mismatch: {
    category: "Accessibility & Semantic Structure",
    impact: "Violates WCAG 2.5.3 (Label in Name) — voice-control users saying the visible button text cannot activate the control.",
  },
  color_token_sprawl: {
    category: "Template, Layout & Visual Integrity",
    impact: "Dozens of uncoordinated hex colors across templates make pages look visually inconsistent and harder to maintain across light/dark themes.",
  },
  http_error_status: {
    category: "Broken Links & Live Crawl Health",
    impact: "Users hit dead 4xx/5xx pages and search engines drop these URLs from the index while wasting crawl budget.",
  },
  broken_link: {
    category: "Broken Links & Live Crawl Health",
    impact: "Broken internal links frustrate visitors, leak internal PageRank, and signal poor site maintenance to search crawlers.",
  },
  librecrawl_http_error: {
    category: "Broken Links & Live Crawl Health",
    impact: "Live production URLs are failing for real visitors and crawlers, directly hurting search rankings and conversion.",
  },
  librecrawl_rate_limited: {
    category: "Broken Links & Live Crawl Health",
    impact: "Aggressive CDN/WAF rate limiting (HTTP 429) can throttle legitimate crawlers and slow down indexation of new programmatic pages.",
  },
  librecrawl_redirect_chain: {
    category: "Broken Links & Live Crawl Health",
    impact: "Multi-hop redirects add latency on every click and dilute link equity passed to the destination page.",
  },
  librecrawl_slow_response: {
    category: "Broken Links & Live Crawl Health",
    impact: "Slow server response times hurt Core Web Vitals (TTFB/LCP), increase bounce rates, and suppress organic rankings.",
  },
  librecrawl_orphan_page: {
    category: "SEO Structure & Metadata",
    impact: "Orphan pages receive zero internal link authority and are rarely crawled or ranked by Google.",
  },
  librecrawl_missing_meta_description: {
    category: "SEO Structure & Metadata",
    impact: "Google is forced to auto-generate snippets from random page text, lowering click-through rate (CTR) in search results.",
  },
  redirect_canonical_loop: {
    category: "SEO Structure & Metadata",
    impact: "Conflicting redirects and canonical tags trap Googlebot in a loop and prevent the canonical URL from consolidating ranking signals.",
  },
  duplicate_h1: {
    category: "SEO Structure & Metadata",
    impact: "Multiple pages competing with the exact same <h1> cause keyword cannibalization and confuse search engines about which URL to rank.",
  },
  duplicate_title: {
    category: "SEO Structure & Metadata",
    impact: "Duplicate <title> tags cause pages to cannibalize each other in Google search results and reduce CTR.",
  },
  missing_title: {
    category: "SEO Structure & Metadata",
    impact: "Pages without a <title> rank poorly and display ugly raw URLs in search results and browser tabs.",
  },
  missing_h1: {
    category: "SEO Structure & Metadata",
    impact: "Weakens primary topical hierarchy for both search engines and screen-reader accessibility.",
  },
  noindex_in_sitemap: {
    category: "SEO Structure & Metadata",
    impact: "Submitting noindex URLs in your sitemap sends contradictory signals to Googlebot and triggers GSC coverage warnings.",
  },
  homepage_soft_404: {
    category: "Template, Layout & Visual Integrity",
    impact: "Invalid URLs silently rendering your homepage create massive duplicate-content soft-404s that suppress rankings across your whole domain.",
  },
  unstyled_shared_chrome: {
    category: "Template, Layout & Visual Integrity",
    impact: "Navigation and footer render as raw unstyled HTML links, making the website look broken to first-time visitors.",
  },
  missing_shared_footer: {
    category: "Template, Layout & Visual Integrity",
    impact: "Inconsistent site chrome breaks navigation continuity and starves core hub pages of sitewide internal links.",
  },
  template_artifact_leak: {
    category: "Template, Layout & Visual Integrity",
    impact: "Raw template bugs (NaN, undefined, empty cells) immediately expose unfinished engineering and destroy user trust.",
  },
  ssr_empty_state_leak: {
    category: "Template, Layout & Visual Integrity",
    impact: "Users and search crawlers see empty 'No matching posts' / 'No records found' ghost-town pages, driving immediate bounces.",
  },
  computed_contrast_invisible: {
    category: "Template, Layout & Visual Integrity",
    impact: "Headings or text are invisible against their background (e.g., white on white), hiding key content from every human visitor.",
  },
  computed_contrast_low: {
    category: "Template, Layout & Visual Integrity",
    impact: "Low-contrast text is hard to read on laptops and mobile screens outdoors, failing WCAG accessibility standards.",
  },
  responsive_horizontal_overflow: {
    category: "Template, Layout & Visual Integrity",
    impact: "Page content spills off-screen on mobile devices, causing awkward horizontal scrolling and failing mobile usability.",
  },
  broken_rendered_image: {
    category: "Template, Layout & Visual Integrity",
    impact: "Broken image icons degrade visual polish and hurt perceived brand quality.",
  },
  browser_uncaught_js_error: {
    category: "Template, Layout & Visual Integrity",
    impact: "Runtime JavaScript crashes break interactive widgets (search, filters, buttons) for live users.",
  },
  broken_english_ordinal: {
    category: "Copy & Formatting Polish",
    impact: "Glitches like '82th' make automated data pages look sloppy and reduce editorial credibility.",
  },
  currency_sign_typo: {
    category: "Copy & Formatting Polish",
    impact: "Malformed negative numbers like '₹-2.95' look amateurish on financial or valuation tables.",
  },
  grammar_plural_bug: {
    category: "Copy & Formatting Polish",
    impact: "Copy like '1 matches' or '1 wickets' signals unpolished programmatic templates.",
  },
};

function getRuleMeta(ruleId: string, source: string): RuleHumanMeta {
  if (RULE_META[ruleId]) return RULE_META[ruleId]!;
  if (ruleId.startsWith("html_validate_") || source === "adapter:html-validate") {
    return {
      category: "HTML & Markup Quality",
      impact: "Invalid HTML markup can cause unpredictable browser rendering, broken DOM scripts, or accessibility parser issues.",
    };
  }
  return {
    category: "General Site Integrity",
    impact: "Degrades overall website reliability, crawlability, or user experience.",
  };
}

/**
 * Human-friendly categorized Markdown report explaining:
 *  - Grouped by category (Data Consistency, GSC Rich Results, Broken Links, Template/UX, SEO, HTML)
 *  - What is wrong (plain English + affected routes)
 *  - What it can hurt on your website
 *  - How to fix it
 */
export function formatMarkdownReport(report: GateReport): string {
  const statusBadge = report.passed ? "PASS" : "FAIL";
  const lines: string[] = [
    `# Beetle Website Integrity Report — ${report.baseUrl} [${statusBadge}]`,
    "",
    `**Scan Summary:** Mode \`${report.mode}\` · **${report.routesScanned}** routes · **${report.templatesDetected}** templates · **${report.entitiesIndexed}** entities · **${report.factsIndexed}** facts · **${report.observationsIndexed}** observations`,
    `**Severity Breakdown:** P0 (Blocker)=${report.countsBySeverity.P0} · P1 (High)=${report.countsBySeverity.P1} · P2 (Medium)=${report.countsBySeverity.P2} · P3 (Low)=${report.countsBySeverity.P3} _(new=${report.countsByStatus.new}, persisting=${report.countsByStatus.persisting}, changed=${report.countsByStatus.changed})_`,
  ];

  if (report.failureReasons.length) {
    lines.push("", "## Why the Gate Failed");
    for (const reason of report.failureReasons) {
      lines.push(`- **Blocked:** ${reason}`);
    }
  }

  if (report.adapterSummaries.length) {
    lines.push("", "## Connected QA Adapters");
    for (const a of report.adapterSummaries) {
      const note = a.skipped
        ? `skipped — ${a.skipReason ?? "unavailable"}`
        : `${a.findings} issue(s) found (${a.durationMs}ms)`;
      lines.push(`- **${a.adapter}** (v${a.version}): ${note}`);
    }
  }

  const actionable = report.findings.filter(
    (f) => f.status !== "suppressed" && f.status !== "resolved",
  );

  if (actionable.length === 0) {
    lines.push("", "## Issues Found", "No active integrity issues found — your site is clean across every checked layer.");
    return `${lines.join("\n")}\n`;
  }

  // Group findings by human Category -> RuleId so massive sites stay scannable!
  const byCategory = new Map<string, Map<string, Finding[]>>();
  for (const f of actionable) {
    const meta = getRuleMeta(f.ruleId, f.source);
    let ruleMap = byCategory.get(meta.category);
    if (!ruleMap) {
      ruleMap = new Map();
      byCategory.set(meta.category, ruleMap);
    }
    const list = ruleMap.get(f.ruleId) ?? [];
    list.push(f);
    ruleMap.set(f.ruleId, list);
  }

  lines.push("", `## Issues Found by Category (${actionable.length} total)`);

  for (const [category, ruleMap] of byCategory.entries()) {
    const catCount = [...ruleMap.values()].reduce((s, arr) => s + arr.length, 0);
    lines.push("", `### ${category} (${catCount})`);

    for (const [ruleId, items] of ruleMap.entries()) {
      const first = items[0]!;
      const meta = getRuleMeta(ruleId, first.source);
      const allRoutes = [...new Set(items.flatMap((i) => i.affectedRoutes))];
      const routePreview = allRoutes.slice(0, 4).join(", ");
      const moreRoutes = allRoutes.length > 4 ? ` (+${allRoutes.length - 4} more)` : "";

      lines.push(
        `- **[${first.severity}] \`${ruleId}\`** — **${items.length} instance(s)** _(${first.source})_`,
        `  - **What is wrong:** ${first.title}${items.length > 1 ? ` (and ${items.length - 1} similar)` : ""}`,
        `  - **What it can hurt:** ${meta.impact}`,
        `  - **Affected routes:** ${routePreview || "(sitewide)"}${moreRoutes}`,
      );
      if (first.remediation) {
        lines.push(`  - **How to fix:** ${first.remediation}`);
      }
    }
  }

  return `${lines.join("\n")}\n`;
}

export function formatJsonReport(report: GateReport): string {
  return `${JSON.stringify(report, null, 2)}\n`;
}

/**
 * Generates SARIF v2.1.0 for GitHub Code Scanning PR annotations.
 * Never invents line numbers — only includes physicalLocation when Beetle has a real file mapping.
 */
export function formatSarifReport(report: GateReport): string {
  const rulesMap = new Map<string, { id: string; name: string; shortDescription: { text: string } }>();
  const results = report.findings
    .filter((f) => f.status !== "suppressed" && f.status !== "resolved")
    .map((f: Finding) => {
      if (!rulesMap.has(f.ruleId)) {
        rulesMap.set(f.ruleId, {
          id: f.ruleId,
          name: f.ruleId,
          shortDescription: { text: f.title },
        });
      }

      const locations = f.evidence
        .filter((e) => e.sourceLocation?.file)
        .slice(0, 3)
        .map((e) => {
          const loc = e.sourceLocation!;
          const physicalLocation: Record<string, unknown> = {
            artifactLocation: { uri: loc.file },
          };
          if (loc.line !== undefined) {
            physicalLocation["region"] = {
              startLine: loc.line,
              ...(loc.column !== undefined ? { startColumn: loc.column } : {}),
            };
          }
          return { physicalLocation };
        });

      return {
        ruleId: f.ruleId,
        level: sarifLevel(f.severity),
        message: { text: `${f.title} — ${f.description}` },
        partialFingerprints: { primaryLocationLineHash: f.fingerprint },
        ...(locations.length ? { locations } : {}),
      };
    });

  const sarif = {
    $schema: "https://json.schemastore.org/sarif-2.1.0.json",
    version: "2.1.0",
    runs: [
      {
        tool: {
          driver: {
            name: "Beetle Website Integrity Engine",
            version: "0.1.0",
            informationUri: "https://github.com/beetle-qa/beetle",
            rules: [...rulesMap.values()],
          },
        },
        results,
      },
    ],
  };

  return `${JSON.stringify(sarif, null, 2)}\n`;
}
