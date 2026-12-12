import type { BeetleChecker, CheckerContext, Finding } from "../ir/types.js";
import { createFinding } from "../findings/fingerprint.js";

function asTypes(block: Record<string, unknown>): string[] {
  const t = block["@type"];
  if (typeof t === "string") return [t];
  if (Array.isArray(t)) return t.filter((x): x is string => typeof x === "string");
  return [];
}

function hasNonEmpty(obj: Record<string, unknown>, key: string): boolean {
  const v = obj[key];
  if (v === undefined || v === null) return false;
  if (typeof v === "string") return v.trim().length > 0;
  if (Array.isArray(v)) return v.length > 0;
  if (typeof v === "object") return Object.keys(v as Record<string, unknown>).length > 0;
  return true;
}

/**
 * Built-in Structured Data & Google Search Console Rich Result Pre-Flight Checker.
 * Catches GSC P0 critical rejections (Event/SportsEvent, Dataset, VideoObject, BreadcrumbList, FAQPage, Product)
 * and P3 non-critical enhancement warnings before deployment.
 */
export const gscSchemaChecker: BeetleChecker = {
  name: "beetle:gsc-schema",
  version: "1.0.0",
  requires: ["routes"],

  check(ctx: CheckerContext): Finding[] {
    const findings: Finding[] = [];

    for (const route of ctx.graph.routes.values()) {
      // 1. Invalid JSON-LD syntax
      for (const err of route.jsonLdErrors) {
        findings.push(
          createFinding({
            ruleId: "invalid_json_ld",
            severity: "P0",
            subjectKey: `${route.id}::jsonld-parse`,
            title: `Invalid JSON-LD syntax on ${route.path}`,
            description: `Failed to parse <script type="application/ld+json">: ${err}`,
            evidence: [{ route: route.path, selector: 'script[type="application/ld+json"]', excerpt: err, sourceLocation: route.sourceLocation }],
            affectedRoutes: [route.path],
            remediation: "Fix JSON syntax inside the JSON-LD script block.",
            source: "beetle:gsc-schema",
          }),
        );
      }

      // 2. GSC Rich Result profile checks
      for (let idx = 0; idx < route.jsonLdBlocks.length; idx++) {
        const raw = route.jsonLdBlocks[idx];
        if (!raw || typeof raw !== "object" || Array.isArray(raw)) continue;
        const obj = raw as Record<string, unknown>;
        const types = asTypes(obj);

        for (const schemaType of types) {
          const missingCritical: string[] = [];
          const missingRecommended: string[] = [];

          if (schemaType === "Event" || schemaType === "SportsEvent") {
            for (const req of ["name", "startDate", "location"]) {
              if (!hasNonEmpty(obj, req)) missingCritical.push(req);
            }
            for (const rec of ["endDate", "eventStatus", "image", "performer"]) {
              if (!hasNonEmpty(obj, rec)) missingRecommended.push(rec);
            }
          } else if (schemaType === "Dataset") {
            if (!hasNonEmpty(obj, "name")) missingCritical.push("name");
            const desc = typeof obj["description"] === "string" ? obj["description"].trim() : "";
            if (desc.length < 50) missingCritical.push("description (>=50 chars)");
            for (const rec of ["url", "creator", "license"]) {
              if (!hasNonEmpty(obj, rec)) missingRecommended.push(rec);
            }
          } else if (schemaType === "Article" || schemaType === "NewsArticle" || schemaType === "BlogPosting") {
            for (const req of ["headline", "author", "datePublished"]) {
              if (!hasNonEmpty(obj, req)) missingCritical.push(req);
            }
            for (const rec of ["dateModified", "image", "publisher"]) {
              if (!hasNonEmpty(obj, rec)) missingRecommended.push(rec);
            }
          } else if (schemaType === "Product") {
            if (!hasNonEmpty(obj, "name")) missingCritical.push("name");
            if (!hasNonEmpty(obj, "offers") && !hasNonEmpty(obj, "review") && !hasNonEmpty(obj, "aggregateRating")) {
              missingCritical.push("offers|review|aggregateRating");
            }
            for (const rec of ["image", "description"]) {
              if (!hasNonEmpty(obj, rec)) missingRecommended.push(rec);
            }
          } else if (schemaType === "VideoObject") {
            for (const req of ["name", "description", "thumbnailUrl", "uploadDate"]) {
              if (!hasNonEmpty(obj, req)) missingCritical.push(req);
            }
          } else if (schemaType === "BreadcrumbList") {
            if (!hasNonEmpty(obj, "itemListElement")) missingCritical.push("itemListElement");
          } else if (schemaType === "FAQPage") {
            if (!hasNonEmpty(obj, "mainEntity")) missingCritical.push("mainEntity");
          } else if (schemaType === "Recipe") {
            for (const req of ["name", "image"]) {
              if (!hasNonEmpty(obj, req)) missingCritical.push(req);
            }
          }

          if (missingCritical.length) {
            findings.push(
              createFinding({
                ruleId: "gsc_rich_result_critical",
                severity: "P0",
                subjectKey: `${route.id}::${schemaType}::${idx}`,
                title: `GSC critical ${schemaType} fields missing on ${route.path}: ${missingCritical.join(", ")}`,
                description: `Google Search Console will reject this ${schemaType} rich result due to missing required properties: ${missingCritical.join(", ")}.`,
                evidence: [{ route: route.path, selector: 'script[type="application/ld+json"]', observedValue: missingCritical, sourceLocation: route.sourceLocation }],
                affectedRoutes: [route.path],
                remediation: `Add required ${schemaType} properties (${missingCritical.join(", ")}) to the JSON-LD block.`,
                source: "beetle:gsc-schema",
              }),
            );
          }

          if (missingRecommended.length) {
            findings.push(
              createFinding({
                ruleId: "gsc_rich_result_warning",
                severity: "P3",
                subjectKey: `${route.id}::${schemaType}::warn::${idx}`,
                title: `GSC recommended ${schemaType} fields missing on ${route.path}: ${missingRecommended.join(", ")}`,
                description: `Google Search Console flags non-critical warnings for missing ${schemaType} properties: ${missingRecommended.join(", ")}.`,
                evidence: [{ route: route.path, selector: 'script[type="application/ld+json"]', observedValue: missingRecommended, sourceLocation: route.sourceLocation }],
                affectedRoutes: [route.path],
                remediation: `Populate ${missingRecommended.join(", ")} in the ${schemaType} JSON-LD block.`,
                source: "beetle:gsc-schema",
              }),
            );
          }
        }
      }
    }

    return findings;
  },
};
