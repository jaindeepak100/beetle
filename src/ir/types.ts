import type { CheerioAPI } from "cheerio";

export const IR_VERSION = "1.0" as const;

export type SourceType = "build" | "live" | "browser" | "external";
export type RunMode = "fast" | "visual" | "live";
export type Severity = "P0" | "P1" | "P2" | "P3";
export type DetectionMethod = "deterministic" | "heuristic" | "assisted";
export type FindingStatus =
  | "new"
  | "persisting"
  | "resolved"
  | "changed"
  | "suppressed"
  | "reappeared";

export type TemplateDetectionMethod =
  | "manifest"
  | "metadata"
  | "structural"
  | "component"
  | "url";

export type FactDatatype =
  | "number"
  | "string"
  | "boolean"
  | "date"
  | "currency"
  | "percentage"
  | "json";

export interface SourceLocation {
  kind: "source" | "data" | "artifact" | "route";
  file?: string;
  line?: number;
  column?: number;
  route?: string;
}

export interface RouteNode {
  id: string;
  url: string;
  path: string;
  canonicalUrl?: string;
  title?: string;
  description?: string;
  robots?: string;
  h1s: string[];
  templateId?: string;
  statusCode?: number;
  redirectChain?: string[];
  outgoingLinks: string[];
  incomingLinks: string[];
  entityIds: string[];
  navSignature?: string;
  footerSignature?: string;
  wordCount: number;
  domNodeCount: number;
  imageCount: number;
  missingImageAltCount: number;
  tableRowCounts: number[];
  jsonLdBlocks: unknown[];
  jsonLdErrors: string[];
  contentHash: string;
  sourceType: SourceType;
  sourceLocation?: SourceLocation;
  rawExcerpt?: string;
  numericTokens?: number[];
  textFlags?: {
    hasSoft404Signal: boolean;
    templateLeaks: string[];
    ssrEmptyStates: string[];
    brokenOrdinals: string[];
    currencySignBugs: string[];
    grammarBugs: string[];
    unstyledChrome: boolean;
    hasMainLandmark: boolean;
    skippedHeadingLevels: string[];
    unlabeledFormControls: number;
    labelNameMismatches: string[];
    inlineHexColors: string[];
  };
}

export interface TemplateNode {
  id: string;
  detectionMethod: TemplateDetectionMethod;
  structuralSignature: string;
  routeIds: string[];
  confidence: number;
}

export interface EntityNode {
  id: string;
  type: string;
  externalIds: Record<string, string>;
  names: string[];
  aliases: string[];
  factIds: string[];
  relationshipIds: string[];
}

export interface FactNode {
  id: string;
  entityId: string;
  predicate: string;
  value: unknown;
  datatype: FactDatatype;
  unit?: string;
  scope: Record<string, string>;
  validFrom?: string;
  validUntil?: string;
  observationIds: string[];
}

export interface RelationshipNode {
  id: string;
  sourceEntityId: string;
  predicate: string;
  targetEntityId: string;
  observationIds: string[];
}

export interface ObservationNode {
  id: string;
  routeId?: string;
  sourceType: SourceType;
  observedAt: string;
  selector?: string;
  contentHash: string;
  excerpt?: string;
  provenance: string;
  sourceLocation?: SourceLocation;
  authority?: number;
}

export interface GraphContribution {
  routes?: Partial<RouteNode>[];
  templates?: TemplateNode[];
  entities?: Partial<EntityNode>[];
  facts?: Omit<FactNode, "id">[];
  relationships?: Omit<RelationshipNode, "id">[];
  observations?: ObservationNode[];
}

export interface Evidence {
  route?: string;
  selector?: string;
  excerpt?: string;
  observedValue?: unknown;
  sourceType?: SourceType;
  sourceLocation?: SourceLocation;
  observationId?: string;
}

export interface Finding {
  id: string;
  fingerprint: string;
  ruleId: string;
  severity: Severity;
  detectionMethod: DetectionMethod;
  confidence?: number;
  status: FindingStatus;
  title: string;
  description: string;
  evidence: Evidence[];
  affectedRoutes: string[];
  entityIds?: string[];
  templateIds?: string[];
  remediation?: string;
  source: string;
}

export interface PagePayload {
  routeId: string;
  url: string;
  path: string;
  html: string;
  contentHash: string;
  sourceType: SourceType;
  statusCode?: number;
  redirectChain?: string[];
  sourceLocation?: SourceLocation;
}

export interface ExtractionContext {
  page: PagePayload;
  $: CheerioAPI;
  baseUrl: string;
  config: BeetleConfig;
}

export interface BeetleExtractor {
  name: string;
  version: string;
  supports: SourceType[];
  extract(ctx: ExtractionContext): Promise<GraphContribution[]> | GraphContribution[];
}

export interface ComparabilityResult {
  outcome: "CONSISTENT" | "CONTRADICTION" | "NOT_COMPARABLE" | "INCONCLUSIVE";
  reason: string;
  normalizedA?: unknown;
  normalizedB?: unknown;
}

export interface CheckerContext {
  graph: SiteGraphView;
  config: BeetleConfig;
  sitemapUrls: Set<string>;
  compareFacts: (a: FactNode, b: FactNode) => ComparabilityResult;
}

export interface BeetleChecker {
  name: string;
  version: string;
  requires: string[];
  check(ctx: CheckerContext): Promise<Finding[]> | Finding[];
}

export interface AdapterContext {
  mode: RunMode;
  targetDir?: string;
  baseUrl: string;
  graph: SiteGraphView;
  config: BeetleConfig;
  signal?: AbortSignal;
}

export interface AdapterResult {
  adapter: string;
  version: string;
  findings: Finding[];
  skipped?: boolean;
  skipReason?: string;
  durationMs: number;
}

export interface BeetleAdapter {
  name: string;
  version: string;
  capabilities: string[];
  modes: RunMode[];
  run(ctx: AdapterContext): Promise<AdapterResult>;
}

export interface SiteGraphView {
  readonly irVersion: string;
  readonly baseUrl: string;
  readonly routes: ReadonlyMap<string, RouteNode>;
  readonly templates: ReadonlyMap<string, TemplateNode>;
  readonly entities: ReadonlyMap<string, EntityNode>;
  readonly facts: ReadonlyMap<string, FactNode>;
  readonly relationships: ReadonlyMap<string, RelationshipNode>;
  readonly observations: ReadonlyMap<string, ObservationNode>;
  getFactsByEntity(entityId: string): FactNode[];
  getFactsByEntityPredicate(entityId: string, predicate: string): FactNode[];
  getRoutesByTemplate(templateId: string): RouteNode[];
  getRelationshipsForEntity(entityId: string): RelationshipNode[];
}

export interface GatePolicy {
  failOn: Severity[];
  failOnNewFindings: boolean;
  failOnRegression: boolean;
  failOnRules?: string[];
  ignoreRules?: string[];
  maxNewBySeverity?: Partial<Record<Severity, number>>;
}

export interface DeclarativeFactRule {
  entitySelector?: string;
  entityFromPath?: RegExp;
  entityType: string;
  predicate: string;
  valueSelector: string;
  datatype: FactDatatype;
  unit?: string;
  scope?: Record<string, string>;
}

export interface BeetleConfig {
  dir?: string;
  baseUrl: string;
  baselinePath?: string;
  cacheDir?: string;
  maxPages?: number;
  concurrency?: number;
  allowLocalhost?: boolean;
  numericTolerance?: number;
  unitConversions?: Record<string, Record<string, number>>;
  sourceAuthority?: Record<string, number>;
  templateManifest?: Record<string, string>;
  homepageSoft404Title?: string;
  expectedChromeRoutes?: RegExp;
  extractors?: BeetleExtractor[];
  checkers?: BeetleChecker[];
  adapters?: BeetleAdapter[];
  declarativeFacts?: DeclarativeFactRule[];
  enabledAdapters?: {
    linkinator?: boolean;
    htmlValidate?: boolean;
    playwrightVisual?: boolean;
    lighthouse?: boolean;
    librecrawl?: boolean;
    librecrawlUrl?: string;
    librecrawlJsonPath?: string;
  };
  visual?: {
    maxSamplesPerTemplate?: number;
    pinnedRoutes?: string[];
    viewports?: { name: string; width: number; height: number }[];
  };
  gate: GatePolicy;
}

export interface BaselineEntry {
  fingerprint: string;
  ruleId: string;
  severity: Severity;
  title: string;
  affectedRoutes: string[];
  firstSeenAt: string;
  lastSeenAt: string;
  suppressed?: boolean;
  suppressReason?: string;
}

export interface BaselineFile {
  schemaVersion: "1.0";
  irVersion: string;
  updatedAt: string;
  entries: Record<string, BaselineEntry>;
}

export interface GateReport {
  irVersion: string;
  baseUrl: string;
  mode: RunMode;
  timestamp: string;
  routesScanned: number;
  templatesDetected: number;
  entitiesIndexed: number;
  factsIndexed: number;
  observationsIndexed: number;
  passed: boolean;
  failureReasons: string[];
  countsBySeverity: Record<Severity, number>;
  countsByStatus: Record<FindingStatus, number>;
  adapterSummaries: {
    adapter: string;
    version: string;
    findings: number;
    skipped?: boolean;
    skipReason?: string;
    durationMs: number;
  }[];
  findings: Finding[];
}
