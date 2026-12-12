import type { BeetleConfig, ComparabilityResult, FactNode } from "../ir/types.js";

/** Built-in deterministic unit conversion multipliers (to base unit). */
const DEFAULT_UNIT_CONVERSIONS: Record<string, Record<string, number>> = {
  // Length -> meters
  m: { km: 1000, cm: 0.01, mm: 0.001, m: 1 },
  // Mass -> grams
  g: { kg: 1000, mg: 0.001, g: 1 },
  // INR -> INR_CR (crore)
  INR_CR: { INR_CR: 1, INR_LAKH: 0.01, INR: 1e-7 },
  // USD -> USD
  USD: { USD: 1, USD_CENTS: 0.01 },
  // Time -> seconds
  s: { s: 1, ms: 0.001, min: 60, h: 3600 },
};

function findCommonUnitFactor(
  unitA: string,
  unitB: string,
  custom?: Record<string, Record<string, number>>,
): { factorA: number; factorB: number } | null {
  const tables = [custom ?? {}, DEFAULT_UNIT_CONVERSIONS];
  for (const table of tables) {
    for (const group of Object.values(table)) {
      if (unitA in group && unitB in group) {
        return { factorA: group[unitA]!, factorB: group[unitB]! };
      }
    }
  }
  return null;
}

function scopesMatch(a: Record<string, string>, b: Record<string, string>): boolean {
  const keysA = Object.keys(a).sort();
  const keysB = Object.keys(b).sort();
  if (keysA.length !== keysB.length) return false;
  for (let i = 0; i < keysA.length; i++) {
    const k = keysA[i]!;
    if (k !== keysB[i] || a[k] !== b[k]) return false;
  }
  return true;
}

function temporalOverlap(a: FactNode, b: FactNode): boolean {
  if (!a.validFrom && !a.validUntil && !b.validFrom && !b.validUntil) return true;
  const aStart = a.validFrom ? Date.parse(a.validFrom) : -Infinity;
  const aEnd = a.validUntil ? Date.parse(a.validUntil) : Infinity;
  const bStart = b.validFrom ? Date.parse(b.validFrom) : -Infinity;
  const bEnd = b.validUntil ? Date.parse(b.validUntil) : Infinity;
  if (Number.isNaN(aStart) || Number.isNaN(aEnd) || Number.isNaN(bStart) || Number.isNaN(bEnd)) {
    return false;
  }
  return aStart <= bEnd && bStart <= aEnd;
}

/**
 * Core Fact Comparability Engine:
 * Determines whether two facts are genuinely comparable BEFORE flagging a contradiction.
 * Unknown or different scopes/units/timeframes are NEVER treated as contradictions.
 */
export function compareFacts(
  a: FactNode,
  b: FactNode,
  config: Pick<BeetleConfig, "numericTolerance" | "unitConversions"> = {},
): ComparabilityResult {
  // 1. Entity identity
  if (a.entityId !== b.entityId) {
    return { outcome: "NOT_COMPARABLE", reason: `Different entities (${a.entityId} vs ${b.entityId})` };
  }

  // 2. Predicate compatibility
  if (a.predicate !== b.predicate) {
    return { outcome: "NOT_COMPARABLE", reason: `Different predicates (${a.predicate} vs ${b.predicate})` };
  }

  // 3. Scope compatibility (generic dimensions like season, region, format, currency)
  if (!scopesMatch(a.scope ?? {}, b.scope ?? {})) {
    return {
      outcome: "NOT_COMPARABLE",
      reason: `Scope mismatch (${JSON.stringify(a.scope)} vs ${JSON.stringify(b.scope)})`,
    };
  }

  // 4. Temporal validity overlap
  if (!temporalOverlap(a, b)) {
    return {
      outcome: "NOT_COMPARABLE",
      reason: `Non-overlapping temporal validity (${a.validFrom ?? "*"}..${a.validUntil ?? "*"} vs ${b.validFrom ?? "*"}..${b.validUntil ?? "*"})`,
    };
  }

  // 5. Evidence sufficiency
  if (a.value === undefined || a.value === null || b.value === undefined || b.value === null) {
    return { outcome: "INCONCLUSIVE", reason: "One or both facts have null/undefined values" };
  }

  // 6. Unit compatibility & explicit conversion
  const isNumA = typeof a.value === "number" && Number.isFinite(a.value);
  const isNumB = typeof b.value === "number" && Number.isFinite(b.value);

  if (isNumA && isNumB) {
    let valA = a.value as number;
    let valB = b.value as number;

    if ((a.unit ?? "") !== (b.unit ?? "")) {
      if (!a.unit || !b.unit) {
        return {
          outcome: "NOT_COMPARABLE",
          reason: `Missing unit on one fact (${a.unit ?? "none"} vs ${b.unit ?? "none"})`,
        };
      }
      const conv = findCommonUnitFactor(a.unit, b.unit, config.unitConversions);
      if (!conv) {
        return {
          outcome: "NOT_COMPARABLE",
          reason: `Incompatible units (${a.unit} vs ${b.unit})`,
        };
      }
      valA = valA * conv.factorA;
      valB = valB * conv.factorB;
    }

    const tol = config.numericTolerance ?? 0.05;
    if (Math.abs(valA - valB) <= tol) {
      return { outcome: "CONSISTENT", reason: "Comparable numeric facts agree within tolerance", normalizedA: valA, normalizedB: valB };
    }
    return {
      outcome: "CONTRADICTION",
      reason: `Numeric values differ by ${Math.abs(valA - valB).toFixed(4)} (tolerance ${tol})`,
      normalizedA: valA,
      normalizedB: valB,
    };
  }

  // Non-numeric comparison (string/boolean/date)
  if ((a.unit ?? "") !== (b.unit ?? "")) {
    return { outcome: "NOT_COMPARABLE", reason: `Unit mismatch (${a.unit} vs ${b.unit})` };
  }

  const normA = typeof a.value === "string" ? a.value.trim().toLowerCase() : JSON.stringify(a.value);
  const normB = typeof b.value === "string" ? b.value.trim().toLowerCase() : JSON.stringify(b.value);
  if (normA === normB) {
    return { outcome: "CONSISTENT", reason: "Comparable values match", normalizedA: normA, normalizedB: normB };
  }
  return {
    outcome: "CONTRADICTION",
    reason: `Conflicting values: "${String(a.value)}" vs "${String(b.value)}"`,
    normalizedA: normA,
    normalizedB: normB,
  };
}
