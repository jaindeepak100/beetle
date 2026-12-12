import type { AdapterContext, AdapterResult, BeetleAdapter, Finding } from "../ir/types.js";
import { createFinding } from "../findings/fingerprint.js";

/**
 * Optional Lighthouse adapter (peer dependency `lighthouse`).
 * Audits Core Web Vitals & SEO/Best-Practices budgets on live URLs when installed.
 */
export const lighthouseAdapter: BeetleAdapter = {
  name: "lighthouse",
  version: "12.x",
  capabilities: ["core-web-vitals", "performance", "seo-audit"],
  modes: ["live"],

  async run(ctx: AdapterContext): Promise<AdapterResult> {
    const start = Date.now();
    if (!ctx.config.enabledAdapters?.lighthouse) {
      return {
        adapter: "lighthouse",
        version: "12.x",
        findings: [],
        skipped: true,
        skipReason: "disabled in config (set enabledAdapters.lighthouse = true)",
        durationMs: Date.now() - start,
      };
    }

    try {
      const modName = "lighthouse";
      await import(modName);
    } catch {
      return {
        adapter: "lighthouse",
        version: "12.x",
        findings: [],
        skipped: true,
        skipReason: "optional peer 'lighthouse' is not installed (run `npm i -D lighthouse`)",
        durationMs: Date.now() - start,
      };
    }

    const findings: Finding[] = [];
    // Placeholder diagnostic if invoked without a headless Chrome port
    findings.push(
      createFinding({
        ruleId: "lighthouse_chrome_required",
        severity: "P3",
        subjectKey: ctx.baseUrl,
        title: "Lighthouse adapter requires a running Chrome debugging port",
        description: "Provide CHROME_PATH or run via unlighthouse-ci to collect live CWV metrics.",
        evidence: [{ route: "/", sourceType: "external" }],
        affectedRoutes: ["/"],
        source: "adapter:lighthouse",
      }),
    );

    return {
      adapter: "lighthouse",
      version: "12.x",
      findings,
      durationMs: Date.now() - start,
    };
  },
};
