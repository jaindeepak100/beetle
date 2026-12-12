import fs from "node:fs";
import path from "node:path";
import {
  IR_VERSION,
  type BaselineEntry,
  type BaselineFile,
  type Finding,
} from "../ir/types.js";

export function loadBaseline(baselinePath?: string): BaselineFile | null {
  if (!baselinePath || !fs.existsSync(baselinePath)) return null;
  const raw = fs.readFileSync(baselinePath, "utf8");
  const parsed = JSON.parse(raw) as BaselineFile;
  if (!parsed || typeof parsed !== "object" || !parsed.entries) {
    throw new Error(`Invalid Beetle baseline file at ${baselinePath}`);
  }
  return parsed;
}

export function saveBaseline(baselinePath: string, findings: Finding[], existing?: BaselineFile | null): BaselineFile {
  const now = new Date().toISOString();
  const entries: Record<string, BaselineEntry> = {};

  // Preserve suppressed entries explicitly so baseline never silently drops suppressions
  if (existing) {
    for (const [fp, entry] of Object.entries(existing.entries)) {
      if (entry.suppressed) {
        entries[fp] = entry;
      }
    }
  }

  for (const f of findings) {
    if (f.status === "resolved") continue;
    const prev = existing?.entries[f.fingerprint];
    entries[f.fingerprint] = {
      fingerprint: f.fingerprint,
      ruleId: f.ruleId,
      severity: f.severity,
      title: f.title,
      affectedRoutes: [...f.affectedRoutes].sort(),
      firstSeenAt: prev?.firstSeenAt ?? now,
      lastSeenAt: now,
      suppressed: prev?.suppressed,
      suppressReason: prev?.suppressReason,
    };
  }

  // Deterministic key order for clean git diffs
  const sortedEntries: Record<string, BaselineEntry> = {};
  for (const k of Object.keys(entries).sort()) {
    sortedEntries[k] = entries[k]!;
  }

  const file: BaselineFile = {
    schemaVersion: "1.0",
    irVersion: IR_VERSION,
    updatedAt: now,
    entries: sortedEntries,
  };

  fs.mkdirSync(path.dirname(path.resolve(baselinePath)), { recursive: true });
  fs.writeFileSync(baselinePath, `${JSON.stringify(file, null, 2)}\n`, "utf8");
  return file;
}

/**
 * Computes 6-state baseline statuses:
 * NEW | PERSISTING | RESOLVED | CHANGED | SUPPRESSED | REAPPEARED
 */
export function applyBaselineDiff(
  findings: Finding[],
  baseline: BaselineFile | null,
): { findings: Finding[]; resolvedCount: number } {
  if (!baseline) {
    return {
      findings: findings.map((f) => ({ ...f, status: "new" as const })),
      resolvedCount: 0,
    };
  }

  const seenFingerprints = new Set<string>();
  const annotated: Finding[] = findings.map((f) => {
    seenFingerprints.add(f.fingerprint);
    const prev = baseline.entries[f.fingerprint];
    if (!prev) {
      return { ...f, status: "new" as const };
    }
    if (prev.suppressed) {
      return { ...f, status: "suppressed" as const };
    }
    const routesChanged =
      JSON.stringify([...prev.affectedRoutes].sort()) !==
      JSON.stringify([...f.affectedRoutes].sort());
    if (prev.severity !== f.severity || routesChanged) {
      return { ...f, status: "changed" as const };
    }
    return { ...f, status: "persisting" as const };
  });

  let resolvedCount = 0;
  for (const [fp, prev] of Object.entries(baseline.entries)) {
    if (!seenFingerprints.has(fp) && !prev.suppressed) {
      resolvedCount++;
    }
  }

  return { findings: annotated, resolvedCount };
}
