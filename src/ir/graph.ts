import crypto from "node:crypto";
import {
  IR_VERSION,
  type EntityNode,
  type FactNode,
  type GraphContribution,
  type ObservationNode,
  type RelationshipNode,
  type RouteNode,
  type SiteGraphView,
  type TemplateNode,
} from "./types.js";

function stableHash(parts: unknown[]): string {
  return crypto
    .createHash("sha256")
    .update(JSON.stringify(parts))
    .digest("hex")
    .slice(0, 16);
}

export function normalizeRoutePath(urlOrPath: string, baseUrl: string): string {
  try {
    const u = new URL(urlOrPath, baseUrl);
    let p = u.pathname || "/";
    if (p.length > 1 && p.endsWith("/")) {
      p = p.slice(0, -1);
    }
    return p;
  } catch {
    const clean = urlOrPath.split("?")[0]?.split("#")[0] ?? "/";
    if (clean.length > 1 && clean.endsWith("/")) return clean.slice(0, -1);
    return clean || "/";
  }
}

export function canonicalScopeKey(scope: Record<string, string>): string {
  return Object.keys(scope)
    .sort()
    .map((k) => `${k}=${scope[k]}`)
    .join("&");
}

export class SiteGraph implements SiteGraphView {
  readonly irVersion = IR_VERSION;
  readonly baseUrl: string;

  readonly routes = new Map<string, RouteNode>();
  readonly templates = new Map<string, TemplateNode>();
  readonly entities = new Map<string, EntityNode>();
  readonly facts = new Map<string, FactNode>();
  readonly relationships = new Map<string, RelationshipNode>();
  readonly observations = new Map<string, ObservationNode>();

  // Indexes for fast checker lookups
  private readonly factsByEntity = new Map<string, Set<string>>();
  private readonly factsByEntityPred = new Map<string, Set<string>>();
  private readonly routesByTemplate = new Map<string, Set<string>>();
  private readonly relsByEntity = new Map<string, Set<string>>();

  constructor(baseUrl: string) {
    this.baseUrl = baseUrl.replace(/\/+$/, "");
  }

  applyContributions(contributions: GraphContribution[]): void {
    for (const c of contributions) {
      if (c.observations) {
        for (const obs of c.observations) {
          if (!obs.id) continue;
          if (!this.observations.has(obs.id)) {
            this.observations.set(obs.id, obs);
          }
        }
      }

      if (c.routes) {
        for (const r of c.routes) {
          if (!r.id) continue;
          const existing = this.routes.get(r.id);
          if (!existing) {
            const node: RouteNode = {
              id: r.id,
              url: r.url ?? `${this.baseUrl}${r.path ?? "/"}`,
              path: r.path ?? "/",
              canonicalUrl: r.canonicalUrl,
              title: r.title,
              description: r.description,
              robots: r.robots,
              h1s: r.h1s ? [...r.h1s] : [],
              templateId: r.templateId,
              statusCode: r.statusCode,
              redirectChain: r.redirectChain ? [...r.redirectChain] : undefined,
              outgoingLinks: r.outgoingLinks ? [...new Set(r.outgoingLinks)] : [],
              incomingLinks: r.incomingLinks ? [...new Set(r.incomingLinks)] : [],
              entityIds: r.entityIds ? [...new Set(r.entityIds)] : [],
              navSignature: r.navSignature,
              footerSignature: r.footerSignature,
              wordCount: r.wordCount ?? 0,
              domNodeCount: r.domNodeCount ?? 0,
              imageCount: r.imageCount ?? 0,
              missingImageAltCount: r.missingImageAltCount ?? 0,
              tableRowCounts: r.tableRowCounts ? [...r.tableRowCounts] : [],
              jsonLdBlocks: r.jsonLdBlocks ? [...r.jsonLdBlocks] : [],
              jsonLdErrors: r.jsonLdErrors ? [...r.jsonLdErrors] : [],
              contentHash: r.contentHash ?? "",
              sourceType: r.sourceType ?? "build",
              sourceLocation: r.sourceLocation,
              rawExcerpt: r.rawExcerpt,
              numericTokens: r.numericTokens ? [...r.numericTokens] : undefined,
              textFlags: r.textFlags,
            };
            this.routes.set(node.id, node);
            if (node.templateId) {
              this.indexRouteTemplate(node.id, node.templateId);
            }
          } else {
            if (r.canonicalUrl && !existing.canonicalUrl) existing.canonicalUrl = r.canonicalUrl;
            if (r.title && !existing.title) existing.title = r.title;
            if (r.description && !existing.description) existing.description = r.description;
            if (r.robots && !existing.robots) existing.robots = r.robots;
            if (r.h1s?.length) existing.h1s = [...new Set([...existing.h1s, ...r.h1s])];
            if (r.templateId && !existing.templateId) {
              existing.templateId = r.templateId;
              this.indexRouteTemplate(existing.id, r.templateId);
            }
            if (r.outgoingLinks?.length) {
              existing.outgoingLinks = [...new Set([...existing.outgoingLinks, ...r.outgoingLinks])];
            }
            if (r.entityIds?.length) {
              existing.entityIds = [...new Set([...existing.entityIds, ...r.entityIds])];
            }
            if (r.jsonLdBlocks?.length) {
              existing.jsonLdBlocks.push(...r.jsonLdBlocks);
            }
            if (r.jsonLdErrors?.length) {
              existing.jsonLdErrors.push(...r.jsonLdErrors);
            }
            if (r.navSignature && !existing.navSignature) existing.navSignature = r.navSignature;
            if (r.footerSignature && !existing.footerSignature) existing.footerSignature = r.footerSignature;
            if (r.textFlags) existing.textFlags = r.textFlags;
            if (r.numericTokens?.length) {
              existing.numericTokens = [...(existing.numericTokens ?? []), ...r.numericTokens];
            }
          }
        }
      }

      if (c.templates) {
        for (const t of c.templates) {
          const existing = this.templates.get(t.id);
          if (!existing) {
            this.templates.set(t.id, { ...t, routeIds: [...new Set(t.routeIds)] });
          } else {
            existing.routeIds = [...new Set([...existing.routeIds, ...t.routeIds])];
          }
          for (const rid of t.routeIds) {
            this.indexRouteTemplate(rid, t.id);
          }
        }
      }

      if (c.entities) {
        for (const e of c.entities) {
          if (!e.id) continue;
          const existing = this.entities.get(e.id);
          if (!existing) {
            this.entities.set(e.id, {
              id: e.id,
              type: e.type ?? "entity",
              externalIds: { ...(e.externalIds ?? {}) },
              names: e.names ? [...new Set(e.names)] : [],
              aliases: e.aliases ? [...new Set(e.aliases)] : [],
              factIds: [],
              relationshipIds: [],
            });
          } else {
            if (e.names?.length) existing.names = [...new Set([...existing.names, ...e.names])];
            if (e.aliases?.length) existing.aliases = [...new Set([...existing.aliases, ...e.aliases])];
            if (e.externalIds) Object.assign(existing.externalIds, e.externalIds);
          }
        }
      }

      if (c.facts) {
        for (const f of c.facts) {
          if (!f.entityId || !f.predicate) continue;
          // Ensure entity exists
          if (!this.entities.has(f.entityId)) {
            this.entities.set(f.entityId, {
              id: f.entityId,
              type: f.entityId.includes(":") ? (f.entityId.split(":")[0] ?? "entity") : "entity",
              externalIds: {},
              names: [],
              aliases: [],
              factIds: [],
              relationshipIds: [],
            });
          }
          // Fact ID includes value + scope + unit + validity so conflicting values NEVER overwrite each other!
          const factId = `fact:${stableHash([
            f.entityId,
            f.predicate,
            f.value,
            f.datatype,
            f.unit ?? "",
            canonicalScopeKey(f.scope ?? {}),
            f.validFrom ?? "",
            f.validUntil ?? "",
          ])}`;

          const existing = this.facts.get(factId);
          if (!existing) {
            const node: FactNode = {
              id: factId,
              entityId: f.entityId,
              predicate: f.predicate,
              value: f.value,
              datatype: f.datatype,
              unit: f.unit,
              scope: { ...(f.scope ?? {}) },
              validFrom: f.validFrom,
              validUntil: f.validUntil,
              observationIds: [...new Set(f.observationIds)],
            };
            this.facts.set(factId, node);
            this.indexFact(node);
            const ent = this.entities.get(f.entityId);
            if (ent && !ent.factIds.includes(factId)) ent.factIds.push(factId);
          } else {
            existing.observationIds = [
              ...new Set([...existing.observationIds, ...f.observationIds]),
            ];
          }
        }
      }

      if (c.relationships) {
        for (const rel of c.relationships) {
          if (!rel.sourceEntityId || !rel.predicate || !rel.targetEntityId) continue;
          const relId = `rel:${stableHash([
            rel.sourceEntityId,
            rel.predicate,
            rel.targetEntityId,
          ])}`;
          const existing = this.relationships.get(relId);
          if (!existing) {
            const node: RelationshipNode = {
              id: relId,
              sourceEntityId: rel.sourceEntityId,
              predicate: rel.predicate,
              targetEntityId: rel.targetEntityId,
              observationIds: [...new Set(rel.observationIds)],
            };
            this.relationships.set(relId, node);
            this.indexRelationship(node);
          } else {
            existing.observationIds = [
              ...new Set([...existing.observationIds, ...rel.observationIds]),
            ];
          }
        }
      }
    }
  }

  /** Recompute incomingLinks across all routes once ingestion completes. */
  finalizeLinks(): void {
    const byPath = new Map<string, RouteNode>();
    for (const r of this.routes.values()) {
      byPath.set(r.path, r);
      r.incomingLinks = [];
    }
    for (const r of this.routes.values()) {
      for (const href of r.outgoingLinks) {
        const targetPath = normalizeRoutePath(href, this.baseUrl);
        const target = byPath.get(targetPath);
        if (target && target.id !== r.id && !target.incomingLinks.includes(r.id)) {
          target.incomingLinks.push(r.id);
        }
      }
    }
  }

  private indexRouteTemplate(routeId: string, templateId: string): void {
    let set = this.routesByTemplate.get(templateId);
    if (!set) {
      set = new Set();
      this.routesByTemplate.set(templateId, set);
    }
    set.add(routeId);
  }

  private indexFact(fact: FactNode): void {
    let eSet = this.factsByEntity.get(fact.entityId);
    if (!eSet) {
      eSet = new Set();
      this.factsByEntity.set(fact.entityId, eSet);
    }
    eSet.add(fact.id);

    const epKey = `${fact.entityId}::${fact.predicate}`;
    let epSet = this.factsByEntityPred.get(epKey);
    if (!epSet) {
      epSet = new Set();
      this.factsByEntityPred.set(epKey, epSet);
    }
    epSet.add(fact.id);
  }

  private indexRelationship(rel: RelationshipNode): void {
    for (const eid of [rel.sourceEntityId, rel.targetEntityId]) {
      let set = this.relsByEntity.get(eid);
      if (!set) {
        set = new Set();
        this.relsByEntity.set(eid, set);
      }
      set.add(rel.id);
    }
  }

  getFactsByEntity(entityId: string): FactNode[] {
    const ids = this.factsByEntity.get(entityId);
    if (!ids) return [];
    const out: FactNode[] = [];
    for (const id of ids) {
      const f = this.facts.get(id);
      if (f) out.push(f);
    }
    return out;
  }

  getFactsByEntityPredicate(entityId: string, predicate: string): FactNode[] {
    const ids = this.factsByEntityPred.get(`${entityId}::${predicate}`);
    if (!ids) return [];
    const out: FactNode[] = [];
    for (const id of ids) {
      const f = this.facts.get(id);
      if (f) out.push(f);
    }
    return out;
  }

  getRoutesByTemplate(templateId: string): RouteNode[] {
    const ids = this.routesByTemplate.get(templateId);
    if (!ids) return [];
    const out: RouteNode[] = [];
    for (const id of ids) {
      const r = this.routes.get(id);
      if (r) out.push(r);
    }
    return out;
  }

  getRelationshipsForEntity(entityId: string): RelationshipNode[] {
    const ids = this.relsByEntity.get(entityId);
    if (!ids) return [];
    const out: RelationshipNode[] = [];
    for (const id of ids) {
      const rel = this.relationships.get(id);
      if (rel) out.push(rel);
    }
    return out;
  }

  /** Deterministic JSON serialization for snapshots & debugging. */
  toJSON(): Record<string, unknown> {
    const sortEntries = <T>(m: Map<string, T>) =>
      [...m.entries()].sort(([a], [b]) => a.localeCompare(b)).map(([, v]) => v);
    return {
      irVersion: this.irVersion,
      baseUrl: this.baseUrl,
      routes: sortEntries(this.routes),
      templates: sortEntries(this.templates),
      entities: sortEntries(this.entities),
      facts: sortEntries(this.facts),
      relationships: sortEntries(this.relationships),
      observations: sortEntries(this.observations),
    };
  }
}
