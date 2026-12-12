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

    // Determine dominant <nav> link set for sitewide nav-set-divergence check
    let dominantNav = "";
    let dominantNavCount = 0;
    for (const [sig, cnt] of navFreq.entries()) {
      if (cnt > dominantNavCount) {
        dominantNav = sig;
        dominantNavCount = cnt;
      }
    }
    const dominantNavLinks = dominantNav ? new Set(dominantNav.split("|").filter(Boolean)) : new Set<string>();
    const checkNavDivergence = totalRoutes >= 5 && dominantNavLinks.size >= 3 && dominantNavCount / totalRoutes >= 0.5;
    const allSiteColors = new Set<string>();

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

      // 8. Site-wide navigation set divergence (missing primary nav links present on rest of site)
      if (checkNavDivergence && r.navSignature && !(r.robots && /\bnoindex\b/i.test(r.robots))) {
        const pageLinks = new Set(r.navSignature.split("|").filter(Boolean));
        const missingLinks = [...dominantNavLinks].filter((l) => !pageLinks.has(l));
        if (missingLinks.length >= 2) {
          findings.push(
            createFinding({
              ruleId: "nav_set_divergence",
              severity: "P2",
              subjectKey: `${r.id}::nav-div`,
              title: `Navigation diverges from sitewide header on ${r.path} (missing ${missingLinks.join(", ")})`,
              description: `Route ${r.path} is missing ${missingLinks.length} primary navigation links present across the rest of the site.`,
              evidence: [{ route: r.path, selector: "nav", observedValue: missingLinks, sourceLocation: r.sourceLocation }],
              affectedRoutes: [r.path],
              remediation: "Render the shared sitewide navigation component on this route.",
              source: "beetle:template",
            }),
          );
        }
      }

      // 9. Missing <main> landmark
      if (flags && flags.hasMainLandmark === false && !(r.robots && /\bnoindex\b/i.test(r.robots))) {
        findings.push(
          createFinding({
            ruleId: "missing_main_landmark",
            severity: "P2",
            subjectKey: `${r.id}::no-main`,
            title: `Missing <main> landmark on ${r.path}`,
            description: `Page ${r.path} has no <main> or role="main" landmark.`,
            evidence: [{ route: r.path, selector: "body", sourceLocation: r.sourceLocation }],
            affectedRoutes: [r.path],
            remediation: "Wrap primary page content inside a semantic <main> element.",
            source: "beetle:template",
          }),
        );
      }

      // 10. Skipped heading levels (e.g. h1 -> h3)
      if (flags?.skippedHeadingLevels?.length) {
        findings.push(
          createFinding({
            ruleId: "skipped_heading_levels",
            severity: "P3",
            subjectKey: `${r.id}::heading-skip`,
            title: `Skipped heading level (${flags.skippedHeadingLevels.join(", ")}) on ${r.path}`,
            description: `Heading hierarchy jumps levels on ${r.path}: ${flags.skippedHeadingLevels.join(", ")}.`,
            evidence: [{ route: r.path, observedValue: flags.skippedHeadingLevels, sourceLocation: r.sourceLocation }],
            affectedRoutes: [r.path],
            remediation: "Use sequential heading levels (h1 -> h2 -> h3) without skipping.",
            source: "beetle:template",
          }),
        );
      }

      // 11. Unlabeled form controls (<input>/<select>/<textarea>)
      if (flags && flags.unlabeledFormControls > 0) {
        findings.push(
          createFinding({
            ruleId: "unlabeled_form_control",
            severity: "P2",
            subjectKey: `${r.id}::form-labels`,
            title: `${flags.unlabeledFormControls} form input/select control(s) missing accessible label on ${r.path}`,
            description: `Route ${r.path} contains ${flags.unlabeledFormControls} form control(s) without <label> or aria-label.`,
            evidence: [{ route: r.path, observedValue: flags.unlabeledFormControls, sourceLocation: r.sourceLocation }],
            affectedRoutes: [r.path],
            remediation: "Associate a <label for='...'> or add aria-label to every interactive input/select.",
            source: "beetle:template",
          }),
        );
      }

      // 12. WCAG 2.5.3 label-content-name mismatch (visible text not in aria-label)
      if (flags?.labelNameMismatches?.length) {
        findings.push(
          createFinding({
            ruleId: "label_content_name_mismatch",
            severity: "P2",
            subjectKey: `${r.id}::label-name`,
            title: `Visible button/link text mismatches aria-label on ${r.path}`,
            description: `Accessible name does not contain visible label: ${flags.labelNameMismatches.slice(0, 2).join("; ")}.`,
            evidence: [{ route: r.path, observedValue: flags.labelNameMismatches, sourceLocation: r.sourceLocation }],
            affectedRoutes: [r.path],
            remediation: "Remove redundant aria-label or ensure it includes the visible button/link text.",
            source: "beetle:template",
          }),
        );
      }

      if (flags?.inlineHexColors?.length) {
        for (const c of flags.inlineHexColors) allSiteColors.add(c);
      }
    }

    // 13. Sitewide design-token color sprawl check
    if (allSiteColors.size > 40) {
      findings.push(
        createFinding({
          ruleId: "color_token_sprawl",
          severity: "P3",
          detectionMethod: "heuristic",
          subjectKey: "sitewide::color-sprawl",
          title: `Design-token color sprawl: ${allSiteColors.size} distinct hex colors across inline styles`,
          description: `${allSiteColors.size} unique hex colors appear across site templates (> 40 threshold), indicating inconsistent styling tokens.`,
          evidence: [{ route: "/", observedValue: [...allSiteColors].slice(0, 15) }],
          affectedRoutes: ["/"],
          remediation: "Consolidate page colors onto shared CSS custom properties (--brand, --bg, --surface, --ink, --muted).",
          source: "beetle:template",
        }),
      );
    }

    return findings;
  },
};
