import type { BeetleChecker, CheckerContext, Evidence, FactNode, Finding } from "../ir/types.js";
import { createFinding } from "../findings/fingerprint.js";

function factToEvidence(fact: FactNode, ctx: CheckerContext): Evidence[] {
  const out: Evidence[] = [];
  for (const oid of fact.observationIds.slice(0, 3)) {
    const obs = ctx.graph.observations.get(oid);
    out.push({
      route: obs?.routeId?.replace(/^route:/, ""),
      selector: obs?.selector,
      excerpt: obs?.excerpt,
      observedValue: fact.unit ? `${String(fact.value)} ${fact.unit}` : fact.value,
      sourceType: obs?.sourceType,
      sourceLocation: obs?.sourceLocation,
      observationId: oid,
    });
  }
  return out;
}

export const entityAndNumericalChecker: BeetleChecker = {
  name: "beetle:entity-numerical",
  version: "1.0.0",
  requires: ["entities", "facts", "routes"],

  check(ctx: CheckerContext): Finding[] {
    const findings: Finding[] = [];
    const { graph, compareFacts } = ctx;

    // 1. Cross-route comparable fact contradiction detection
    for (const entity of graph.entities.values()) {
      const facts = graph.getFactsByEntity(entity.id);
      const byPredicate = new Map<string, FactNode[]>();
      for (const f of facts) {
        const list = byPredicate.get(f.predicate) ?? [];
        list.push(f);
        byPredicate.set(f.predicate, list);
      }

      for (const [predicate, group] of byPredicate.entries()) {
        if (group.length < 2) continue;

        const reportedPairs = new Set<string>();
        for (let i = 0; i < group.length; i++) {
          for (let j = i + 1; j < group.length; j++) {
            const a = group[i]!;
            const b = group[j]!;
            const res = compareFacts(a, b);
            if (res.outcome !== "CONTRADICTION") continue;

            const pairKey = [a.id, b.id].sort().join("::");
            if (reportedPairs.has(pairKey)) continue;
            reportedPairs.add(pairKey);

            const evA = factToEvidence(a, ctx);
            const evB = factToEvidence(b, ctx);
            const routes = [
              ...evA.map((e) => e.route).filter((x): x is string => Boolean(x)),
              ...evB.map((e) => e.route).filter((x): x is string => Boolean(x)),
            ];

            findings.push(
              createFinding({
                ruleId: "cross_route_fact_contradiction",
                severity: "P0",
                detectionMethod: "deterministic",
                subjectKey: `${entity.id}::${predicate}::${JSON.stringify(a.scope)}`,
                title: `Conflicting ${predicate} for ${entity.id}: ${String(a.value)}${a.unit ? ` ${a.unit}` : ""} vs ${String(b.value)}${b.unit ? ` ${b.unit}` : ""}`,
                description: `${res.reason}. Both observations share compatible entity, predicate, scope, and validity.`,
                evidence: [...evA, ...evB],
                affectedRoutes: routes,
                entityIds: [entity.id],
                remediation: "Unify all routes and JSON artifacts onto a single versioned data snapshot.",
                source: "beetle:entity-numerical",
              }),
            );
          }
        }
      }
    }

    // 2. Broken entity relationship references (target entity missing from graph)
    for (const rel of graph.relationships.values()) {
      if (!graph.entities.has(rel.targetEntityId)) {
        const routes = rel.observationIds
          .map((oid) => graph.observations.get(oid)?.routeId?.replace(/^route:/, ""))
          .filter((x): x is string => Boolean(x));
        findings.push(
          createFinding({
            ruleId: "missing_entity_reference",
            severity: "P1",
            subjectKey: `${rel.sourceEntityId}::${rel.predicate}::${rel.targetEntityId}`,
            title: `Missing referenced entity ${rel.targetEntityId} from ${rel.sourceEntityId}`,
            description: `Relationship (${rel.sourceEntityId} --${rel.predicate}--> ${rel.targetEntityId}) points to an entity not present in SiteGraph.`,
            evidence: [{ route: routes[0], observedValue: rel.targetEntityId }],
            affectedRoutes: routes,
            entityIds: [rel.sourceEntityId, rel.targetEntityId],
            remediation: "Ensure referenced entity exists or fix the entity identifier.",
            source: "beetle:entity-numerical",
          }),
        );
      }
    }

    // 3. Sibling-card / template-wide statistical entropy leak (e.g. identical fallback float like 132.0 repeating across >30% of routes in a template)
    for (const tmpl of graph.templates.values()) {
      const routes = graph.getRoutesByTemplate(tmpl.id);
      if (routes.length < 8) continue;

      const floatCounts = new Map<number, string[]>();
      for (const r of routes) {
        const uniqueNums = new Set(r.numericTokens ?? []);
        for (const n of uniqueNums) {
          // Ignore round integers / common years / percentages like 100.0
          if (Number.isInteger(n) || (n >= 2000 && n <= 2035)) continue;
          const list = floatCounts.get(n) ?? [];
          list.push(r.path);
          floatCounts.set(n, list);
        }
      }

      for (const [val, paths] of floatCounts.entries()) {
        const ratio = paths.length / routes.length;
        if (paths.length >= 5 && ratio >= 0.35) {
          findings.push(
            createFinding({
              ruleId: "sibling_fallback_stat_leak",
              severity: "P2",
              detectionMethod: "heuristic",
              confidence: Number(Math.min(0.95, ratio).toFixed(2)),
              subjectKey: `${tmpl.id}::float:${val}`,
              title: `Repeated non-integer value ${val} across ${paths.length}/${routes.length} routes in ${tmpl.id}`,
              description: `The exact decimal value ${val} appears on ${(ratio * 100).toFixed(0)}% of pages using template ${tmpl.id}, indicating a likely fallback/default stat leak.`,
              evidence: paths.slice(0, 5).map((p) => ({ route: p, observedValue: val })),
              affectedRoutes: paths,
              templateIds: [tmpl.id],
              remediation: "Verify whether a hardcoded fallback number is leaking into rendered cards/pages.",
              source: "beetle:entity-numerical",
            }),
          );
        }
      }
    }

    return findings;
  },
};
