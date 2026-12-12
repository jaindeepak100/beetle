import type { Finding, FindingStatus, GatePolicy, Severity } from "../ir/types.js";

const SEV_ORDER: Record<Severity, number> = { P0: 0, P1: 1, P2: 2, P3: 3 };

export function sortFindingsDeterministically(findings: Finding[]): Finding[] {
  return [...findings].sort((a, b) => {
    const s = SEV_ORDER[a.severity] - SEV_ORDER[b.severity];
    if (s !== 0) return s;
    const r = a.ruleId.localeCompare(b.ruleId);
    if (r !== 0) return r;
    const u = (a.affectedRoutes[0] ?? "").localeCompare(b.affectedRoutes[0] ?? "");
    if (u !== 0) return u;
    return a.fingerprint.localeCompare(b.fingerprint);
  });
}

export function evaluateGatePolicy(
  findings: Finding[],
  policy: GatePolicy,
  hasBaseline: boolean,
): {
  passed: boolean;
  failureReasons: string[];
  countsBySeverity: Record<Severity, number>;
  countsByStatus: Record<FindingStatus, number>;
} {
  const ignoreSet = new Set(policy.ignoreRules ?? []);
  const active = findings.filter(
    (f) => f.status !== "suppressed" && f.status !== "resolved" && !ignoreSet.has(f.ruleId),
  );

  const countsBySeverity: Record<Severity, number> = { P0: 0, P1: 0, P2: 0, P3: 0 };
  const countsByStatus: Record<FindingStatus, number> = {
    new: 0,
    persisting: 0,
    resolved: 0,
    changed: 0,
    suppressed: 0,
    reappeared: 0,
  };

  for (const f of findings) {
    countsByStatus[f.status]++;
  }
  for (const f of active) {
    countsBySeverity[f.severity]++;
  }

  const failureReasons: string[] = [];

  // 1. Explicit severity failOn policy
  for (const sev of policy.failOn) {
    if (countsBySeverity[sev] > 0) {
      failureReasons.push(`${countsBySeverity[sev]} active ${sev} finding(s) violate gate.failOn`);
    }
  }

  // 2. Explicit ruleId failOnRules
  if (policy.failOnRules?.length) {
    for (const ruleId of policy.failOnRules) {
      const n = active.filter((f) => f.ruleId === ruleId).length;
      if (n > 0) {
        failureReasons.push(`${n} active finding(s) for blocked rule "${ruleId}"`);
      }
    }
  }

  // 3. Regression / New findings policy (only applies when baseline exists)
  if (hasBaseline && (policy.failOnNewFindings || policy.failOnRegression)) {
    const newFindings = active.filter((f) => f.status === "new" || f.status === "reappeared");
    if (policy.failOnNewFindings && newFindings.length > 0) {
      failureReasons.push(`${newFindings.length} new finding(s) introduced since baseline`);
    } else if (policy.failOnRegression) {
      const sevReg = newFindings.filter((f) => f.severity === "P0" || f.severity === "P1");
      if (sevReg.length > 0) {
        failureReasons.push(`${sevReg.length} new P0/P1 regression(s) introduced since baseline`);
      }
    }
  }

  // 4. Optional per-severity cap on new findings
  if (hasBaseline && policy.maxNewBySeverity) {
    for (const [sev, maxAllowed] of Object.entries(policy.maxNewBySeverity)) {
      if (maxAllowed === undefined) continue;
      const count = active.filter(
        (f) => f.severity === sev && (f.status === "new" || f.status === "reappeared"),
      ).length;
      if (count > maxAllowed) {
        failureReasons.push(`${count} new ${sev} finding(s) exceed maxNewBySeverity (${maxAllowed})`);
      }
    }
  }

  return {
    passed: failureReasons.length === 0,
    failureReasons,
    countsBySeverity,
    countsByStatus,
  };
}
