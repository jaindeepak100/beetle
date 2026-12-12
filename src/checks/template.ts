import type { BeetleChecker, CheckerContext, Finding } from "../ir/types.js";
import { createFinding } from "../findings/fingerprint.js";

export const templateChecker: BeetleChecker = {
  name: "beetle:template",
  version: "1.0.0",
  requires: ["routes", "templates"],

  check(ctx: CheckerContext): Finding[] {
    const findings: Finding[] = [];
    const { graph } = ctx;

    // Determine dominant nav & footer signatures across indexable routes
    const navFreq = new Map<string, number>();
    const footerFreq = new Map<string, number>();
    let totalWithFooter = 0;

    for (const r of graph.routes.values()) {
      if (r.navSignature) navFreq.set(r.navSignature, (navFreq.get(r.navSignature) ?? 0) + 1);
      if (r.footerSignature) {
        totalWithFooter++;
        footerFreq.set(r.footerSignature, (footerFreq.get(r.footerSignature) ?? 0) + 1);
      }
    }

    const totalRoutes = graph.routes.size;
    const expectFooter = totalRoutes >= 5 && totalWithFooter / totalRoutes >= 0.7;

    for (const r of graph.routes.values()) {
      const flags = r.textFlags;

      // 1. Homepage soft-404 fallback
      if (flags?.hasSoft404Signal) {
        findings.push(
          createFinding({
            ruleId: "homepage_soft_404",
            severity: "P0",
            subjectKey: r.id,
            title: `Homepage soft-404 detected on ${r.path}`,
            description: `Route ${r.path} rendered the homepage title/H1 instead of its dedicated view.`,
            evidence: [{ route: r.path, observedValue: r.h1s[0] ?? r.title, sourceLocation: r.sourceLocation }],
            affectedRoutes: [r.path],
            remediation: "Return a true 404 or 301 redirect instead of silently serving the homepage.",
            source: "beetle:template",
          }),
        );
      }

      // 2. Unstyled shared chrome
      if (flags?.unstyledChrome) {
        findings.push(
          createFinding({
            ruleId: "unstyled_shared_chrome",
            severity: "P0",
            subjectKey: r.id,
            title: `Unstyled shared navigation chrome on ${r.path}`,
            description: `Route ${r.path} renders <header>/<nav> without any stylesheet or shared chrome CSS.`,
            evidence: [{ route: r.path, sourceLocation: r.sourceLocation }],
            affectedRoutes: [r.path],
            remediation: "Include the shared layout stylesheet in this route's template.",
            source: "beetle:template",
          }),
        );
      }

      // 3. Dropped <footer> chrome drift
      if (expectFooter && !r.footerSignature && !(r.robots && /\bnoindex\b/i.test(r.robots))) {
        findings.push(
          createFinding({
            ruleId: "missing_shared_footer",
            severity: "P2",
            subjectKey: r.id,
            title: `Missing shared <footer> links on ${r.path}`,
            description: `Most routes render a shared footer, but ${r.path} has no <footer> links.`,
            evidence: [{ route: r.path, selector: "footer", sourceLocation: r.sourceLocation }],
            affectedRoutes: [r.path],
            remediation: "Render the shared footer component consistently across all indexable routes.",
            source: "beetle:template",
          }),
        );
      }

      // 4. Template artifact leaks (NaN, undefined, > players<, {{var}})
      if (flags?.templateLeaks.length) {
        findings.push(
          createFinding({
            ruleId: "template_artifact_leak",
            severity: "P0",
            subjectKey: `${r.id}::${flags.templateLeaks.join(",")}`,
            title: `Template leak (${flags.templateLeaks.join(", ")}) on ${r.path}`,
            description: `Rendered HTML on ${r.path} contains unresolved template artifacts: ${flags.templateLeaks.join(", ")}.`,
            evidence: [{ route: r.path, observedValue: flags.templateLeaks, sourceLocation: r.sourceLocation }],
            affectedRoutes: [r.path],
            remediation: "Fix template interpolation and guard null/empty values before rendering.",
            source: "beetle:template",
          }),
        );
      }

      // 4b. Ghost-town SSR empty states ("No matching posts", "No records found", "Request failed")
      if (flags?.ssrEmptyStates?.length && !(r.robots && /\bnoindex\b/i.test(r.robots))) {
        findings.push(
          createFinding({
            ruleId: "ssr_empty_state_leak",
            severity: "P1",
            subjectKey: `${r.id}::empty-state`,
            title: `SSR empty state (${flags.ssrEmptyStates.join(", ")}) on ${r.path}`,
            description: `Indexable route ${r.path} renders empty/error placeholder text in static HTML: ${flags.ssrEmptyStates.join(", ")}.`,
            evidence: [{ route: r.path, observedValue: flags.ssrEmptyStates, sourceLocation: r.sourceLocation }],
            affectedRoutes: [r.path],
            remediation: "Hide empty sections or serve cached SSR data instead of empty placeholders.",
            source: "beetle:template",
          }),
        );
      }

      // 5. Currency sign typos (₹-2.95 or $-10 instead of -₹2.95)
      if (flags?.currencySignBugs.length) {
        findings.push(
          createFinding({
            ruleId: "currency_sign_typo",
            severity: "P2",
            subjectKey: `${r.id}::currency`,
            title: `Malformed negative currency (${flags.currencySignBugs.join(", ")}) on ${r.path}`,
            description: `Negative sign appears after currency symbol on ${r.path}.`,
            evidence: [{ route: r.path, observedValue: flags.currencySignBugs, sourceLocation: r.sourceLocation }],
            affectedRoutes: [r.path],
            remediation: "Format negative currency as -₹X.XX / -$X.XX.",
            source: "beetle:template",
          }),
        );
      }

      // 6. Broken English ordinals (82th, 11st, 23th)
      if (flags?.brokenOrdinals.length) {
        findings.push(
          createFinding({
            ruleId: "broken_english_ordinal",
            severity: "P2",
            subjectKey: `${r.id}::ordinal`,
            title: `Broken English ordinal (${flags.brokenOrdinals.join(", ")}) on ${r.path}`,
            description: `Invalid ordinal suffix detected on ${r.path}.`,
            evidence: [{ route: r.path, observedValue: flags.brokenOrdinals, sourceLocation: r.sourceLocation }],
            affectedRoutes: [r.path],
            remediation: "Use a proper English ordinal formatter (1st, 2nd, 3rd, 11th, 12th, 13th).",
            source: "beetle:template",
          }),
        );
      }

      // 7. Grammar plural bugs (1 matches, 1 items)
      if (flags?.grammarBugs.length) {
        findings.push(
          createFinding({
            ruleId: "grammar_plural_bug",
            severity: "P3",
            subjectKey: `${r.id}::grammar`,
            title: `Singular/plural mismatch (${flags.grammarBugs.join(", ")}) on ${r.path}`,
            description: `Plural noun used with count 1 on ${r.path}.`,
            evidence: [{ route: r.path, observedValue: flags.grammarBugs, sourceLocation: r.sourceLocation }],
            affectedRoutes: [r.path],
            remediation: "Use singular nouns when count === 1.",
            source: "beetle:template",
          }),
        );
      }
    }

    return findings;
  },
};
