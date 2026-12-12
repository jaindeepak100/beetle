import { LinkChecker } from "linkinator";
import type { AdapterContext, AdapterResult, BeetleAdapter, Finding } from "../ir/types.js";
import { createFinding } from "../findings/fingerprint.js";

/**
 * First-class ESM adapter wrapping `linkinator`.
 * Checks broken internal links & anchors against local static builds or live URLs.
 */
export const linkinatorAdapter: BeetleAdapter = {
  name: "linkinator",
  version: "6.x",
  capabilities: ["broken-links", "status-codes", "anchors"],
  modes: ["fast", "live"],

  async run(ctx: AdapterContext): Promise<AdapterResult> {
    const start = Date.now();
    if (!ctx.config.enabledAdapters?.linkinator) {
      return {
        adapter: "linkinator",
        version: "6.x",
        findings: [],
        skipped: true,
        skipReason: "disabled in config (set enabledAdapters.linkinator = true)",
        durationMs: Date.now() - start,
      };
    }

    const target = ctx.mode === "live" ? ctx.baseUrl : ctx.targetDir;
    if (!target) {
      return {
        adapter: "linkinator",
        version: "6.x",
        findings: [],
        skipped: true,
        skipReason: "no target directory or URL provided",
        durationMs: Date.now() - start,
      };
    }

    const checker = new LinkChecker();
    const result = await checker.check({
      path: target,
      recurse: true,
      timeout: 10_000,
      concurrency: ctx.config.concurrency ?? 20,
      // In fast/static mode, skip external internet URLs (keep linkinator's local http://localhost server!)
      linksToSkip:
        ctx.mode === "fast"
          ? async (link) =>
              /^https?:\/\//i.test(link) &&
              !/^https?:\/\/(?:localhost|127\.0\.0\.1)(?::\d+)?\//i.test(link)
          : undefined,
    });

    const findings: Finding[] = [];
    for (const link of result.links) {
      if (link.state !== "BROKEN") continue;
      const parent = link.parent ?? "/";
      findings.push(
        createFinding({
          ruleId: "broken_link",
          severity: link.status === 404 || (link.status ?? 0) >= 500 ? "P0" : "P1",
          subjectKey: `${parent}::${link.url}`,
          title: `Broken link (${link.status ?? "ERR"}): ${link.url}`,
          description: `Link to "${link.url}" from "${parent}" returned status ${link.status ?? "network error"}.`,
          evidence: [
            {
              route: parent,
              observedValue: { target: link.url, status: link.status },
              sourceType: ctx.mode === "live" ? "live" : "build",
            },
          ],
          affectedRoutes: [parent],
          remediation: "Fix the broken href target or restore the missing route/asset.",
          source: "adapter:linkinator",
        }),
      );
    }

    return {
      adapter: "linkinator",
      version: "6.x",
      findings,
      durationMs: Date.now() - start,
    };
  },
};
