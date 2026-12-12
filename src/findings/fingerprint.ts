import crypto from "node:crypto";
import type { DetectionMethod, Evidence, Finding, Severity } from "../ir/types.js";

export interface CreateFindingInput {
  ruleId: string;
  severity: Severity;
  detectionMethod?: DetectionMethod;
  confidence?: number;
  subjectKey: string; // stable identity (e.g. entityId:predicate or routeId)
  title: string;
  description: string;
  evidence: Evidence[];
  affectedRoutes: string[];
  entityIds?: string[];
  templateIds?: string[];
  remediation?: string;
  source: string;
}

export function buildFingerprint(ruleId: string, subjectKey: string): string {
  return crypto
    .createHash("sha256")
    .update(`${ruleId}::${subjectKey}`)
    .digest("hex")
    .slice(0, 16);
}

export function createFinding(input: CreateFindingInput): Finding {
  const fingerprint = buildFingerprint(input.ruleId, input.subjectKey);
  return {
    id: `fnd:${fingerprint}`,
    fingerprint,
    ruleId: input.ruleId,
    severity: input.severity,
    detectionMethod: input.detectionMethod ?? "deterministic",
    confidence: input.confidence,
    status: "new",
    title: input.title,
    description: input.description,
    evidence: input.evidence,
    affectedRoutes: [...new Set(input.affectedRoutes)].sort(),
    entityIds: input.entityIds?.length ? [...new Set(input.entityIds)].sort() : undefined,
    templateIds: input.templateIds?.length ? [...new Set(input.templateIds)].sort() : undefined,
    remediation: input.remediation,
    source: input.source,
  };
}
