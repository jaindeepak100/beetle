import fs from "node:fs";
import path from "node:path";
import { HtmlValidate } from "html-validate";
import type { AdapterContext, AdapterResult, BeetleAdapter, Finding } from "../ir/types.js";
import { createFinding } from "../findings/fingerprint.js";

/**
 * First-class ESM adapter wrapping `html-validate`.
 * Catches malformed HTML, duplicate IDs, unclosed tags, and invalid nesting statically.
 */
export const htmlValidateAdapter: BeetleAdapter = {
  name: "html-validate",
  version: "9.x",
  capabilities: ["html-syntax", "duplicate-ids", "markup-validity"],
  modes: ["fast"],

  async run(ctx: AdapterContext): Promise<AdapterResult> {
    const start = Date.now();
    if (!ctx.config.enabledAdapters?.htmlValidate || !ctx.targetDir) {
      return {
        adapter: "html-validate",
        version: "9.x",
        findings: [],
        skipped: true,
        skipReason: !ctx.targetDir ? "no targetDir" : "disabled in config (set enabledAdapters.htmlValidate = true)",
        durationMs: Date.now() - start,
      };
    }

    const validator = new HtmlValidate({
      extends: ["html-validate:recommended"],
      rules: {
        // Focus on real structural defects, not noisy stylistic preferences
        "no-inline-style": "off",
        "no-trailing-whitespace": "off",
        "prefer-native-element": "off",
        "require-sri": "off",
        "void-style": "off",
        "attr-quotes": "off",
        "long-title": "off",
        "no-raw-characters": "off",
        "doctype-style": "off",
        "no-implicit-close": "off",
      },
    });

    const findings: Finding[] = [];
    const absRoot = path.resolve(ctx.targetDir);
    // Validate up to 60 representative routes (or all if <= 60) for fast execution
    const routes = [...ctx.graph.routes.values()].slice(0, 60);

    for (const route of routes) {
      const relFile = route.sourceLocation?.file;
      if (!relFile) continue;
      const fullPath = path.join(absRoot, relFile);
      if (!fs.existsSync(fullPath)) continue;

      const html = fs.readFileSync(fullPath, "utf8");
      const report = await validator.validateString(html, relFile);
      for (const res of report.results) {
        const errors = res.messages.filter((m) => m.severity === 2).slice(0, 5);
        for (const msg of errors) {
          findings.push(
            createFinding({
              ruleId: `html_validate_${msg.ruleId.replace(/[^a-z0-9]+/gi, "_")}`,
              severity: msg.ruleId === "no-dup-id" || msg.ruleId === "close-order" ? "P1" : "P2",
              subjectKey: `${route.id}::${msg.ruleId}::${msg.line}`,
              title: `HTML ${msg.ruleId} on ${route.path}: ${msg.message}`,
              description: `html-validate reported ${msg.ruleId} at ${relFile}:${msg.line}:${msg.column} — ${msg.message}`,
              evidence: [
                {
                  route: route.path,
                  observedValue: msg.message,
                  sourceType: "build",
                  sourceLocation: {
                    kind: "artifact",
                    file: relFile,
                    line: msg.line,
                    column: msg.column,
                    route: route.path,
                  },
                },
              ],
              affectedRoutes: [route.path],
              remediation: `Fix HTML markup violation "${msg.ruleId}" in ${relFile}.`,
              source: "adapter:html-validate",
            }),
          );
        }
      }
    }

    return {
      adapter: "html-validate",
      version: "9.x",
      findings,
      durationMs: Date.now() - start,
    };
  },
};
