use crate::ir::FactNode;
use chrono::{DateTime, NaiveDate};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComparabilityOutcome {
    Consistent,
    Contradiction,
    NotComparable,
    Inconclusive,
}

#[derive(Debug, Clone)]
pub struct ComparabilityResult {
    pub outcome: ComparabilityOutcome,
    pub reason: String,
}

fn builtin_unit_factor(unit: &str) -> Option<(&'static str, f64)> {
    match unit {
        // Length -> meters
        "m" => Some(("length", 1.0)),
        "km" => Some(("length", 1000.0)),
        "cm" => Some(("length", 0.01)),
        "mm" => Some(("length", 0.001)),
        // Mass -> grams
        "g" => Some(("mass", 1.0)),
        "kg" => Some(("mass", 1000.0)),
        "mg" => Some(("mass", 0.001)),
        // Data sizes -> bytes
        "B" => Some(("bytes", 1.0)),
        "KB" => Some(("bytes", 1_000.0)),
        "MB" => Some(("bytes", 1_000_000.0)),
        "GB" => Some(("bytes", 1_000_000_000.0)),
        "KiB" => Some(("bytes", 1_024.0)),
        "MiB" => Some(("bytes", 1_048_576.0)),
        "GiB" => Some(("bytes", 1_073_741_824.0)),
        // Currencies (same-currency minor/major units only; never guess FX rates!)
        "USD" => Some(("usd", 1.0)),
        "USD_CENTS" => Some(("usd", 0.01)),
        "EUR" => Some(("eur", 1.0)),
        "EUR_CENTS" => Some(("eur", 0.01)),
        "GBP" => Some(("gbp", 1.0)),
        "GBP_PENCE" => Some(("gbp", 0.01)),
        "INR" => Some(("inr", 1.0)),
        "INR_LAKH" => Some(("inr", 100_000.0)),
        "INR_CR" => Some(("inr", 10_000_000.0)),
        // Percentages
        "%" | "PCT" | "PERCENT" => Some(("percent", 1.0)),
        // Time -> seconds
        "s" => Some(("time", 1.0)),
        "ms" => Some(("time", 0.001)),
        "min" => Some(("time", 60.0)),
        "h" => Some(("time", 3600.0)),
        _ => None,
    }
}

fn find_unit_factors(
    ua: &str,
    ub: &str,
    custom: &BTreeMap<String, BTreeMap<String, f64>>,
) -> Option<(f64, f64)> {
    // 1. User-configured unit_conversions from beetle.toml take precedence
    // Outer table key (e.g. `[unit_conversions.KG]`) automatically has factor 1.0!
    for (base_unit, group) in custom {
        let fa = group
            .get(ua)
            .copied()
            .or_else(|| if ua == base_unit { Some(1.0) } else { None });
        let fb = group
            .get(ub)
            .copied()
            .or_else(|| if ub == base_unit { Some(1.0) } else { None });
        if let (Some(a_f), Some(b_f)) = (fa, fb) {
            return Some((a_f, b_f));
        }
    }
    // 2. Built-in deterministic unit groups
    if let (Some((ga, fa)), Some((gb, fb))) = (builtin_unit_factor(ua), builtin_unit_factor(ub)) {
        if ga == gb {
            return Some((fa, fb));
        }
    }
    None
}

fn parse_ts(s: &str) -> Option<i64> {
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Some(dt.timestamp());
    }
    if let Ok(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        return d.and_hms_opt(0, 0, 0).map(|dt| dt.and_utc().timestamp());
    }
    None
}

fn temporal_overlap(a: &FactNode, b: &FactNode) -> bool {
    if a.valid_from.is_none()
        && a.valid_until.is_none()
        && b.valid_from.is_none()
        && b.valid_until.is_none()
    {
        return true;
    }
    let a_start = a.valid_from.as_deref().map(parse_ts).unwrap_or(Some(i64::MIN));
    let a_end = a.valid_until.as_deref().map(parse_ts).unwrap_or(Some(i64::MAX));
    let b_start = b.valid_from.as_deref().map(parse_ts).unwrap_or(Some(i64::MIN));
    let b_end = b.valid_until.as_deref().map(parse_ts).unwrap_or(Some(i64::MAX));
    match (a_start, a_end, b_start, b_end) {
        (Some(as_), Some(ae), Some(bs), Some(be)) => as_ <= be && bs <= ae,
        _ => false,
    }
}

/// Core Fact Comparability Engine:
/// Supports custom unit_conversions from beetle.toml and both absolute + relative (%) tolerances.
pub fn compare_facts_with_config(
    a: &FactNode,
    b: &FactNode,
    numeric_tolerance: f64,
    relative_tolerance_pct: f64,
    custom_units: &BTreeMap<String, BTreeMap<String, f64>>,
) -> ComparabilityResult {
    if a.entity_id != b.entity_id {
        return ComparabilityResult {
            outcome: ComparabilityOutcome::NotComparable,
            reason: format!("Different entities ({} vs {})", a.entity_id, b.entity_id),
        };
    }
    if a.predicate != b.predicate {
        return ComparabilityResult {
            outcome: ComparabilityOutcome::NotComparable,
            reason: format!("Different predicates ({} vs {})", a.predicate, b.predicate),
        };
    }
    if a.scope != b.scope {
        return ComparabilityResult {
            outcome: ComparabilityOutcome::NotComparable,
            reason: format!("Scope mismatch ({:?} vs {:?})", a.scope, b.scope),
        };
    }
    if !temporal_overlap(a, b) {
        return ComparabilityResult {
            outcome: ComparabilityOutcome::NotComparable,
            reason: "Non-overlapping temporal validity".to_string(),
        };
    }
    if a.value.is_null() || b.value.is_null() {
        return ComparabilityResult {
            outcome: ComparabilityOutcome::Inconclusive,
            reason: "Null fact value".to_string(),
        };
    }

    if let (Some(mut va), Some(mut vb)) = (a.value.as_f64(), b.value.as_f64()) {
        if a.unit != b.unit {
            match (a.unit.as_deref(), b.unit.as_deref()) {
                (Some(ua), Some(ub)) => match find_unit_factors(ua, ub, custom_units) {
                    Some((fa, fb)) => {
                        va *= fa;
                        vb *= fb;
                    }
                    None => {
                        return ComparabilityResult {
                            outcome: ComparabilityOutcome::NotComparable,
                            reason: format!("Incompatible units ({ua} vs {ub})"),
                        };
                    }
                },
                _ => {
                    return ComparabilityResult {
                        outcome: ComparabilityOutcome::NotComparable,
                        reason: "Missing unit on one numeric fact".to_string(),
                    };
                }
            }
        }
        let diff = (va - vb).abs();
        let rel_tol = if relative_tolerance_pct > 0.0 {
            va.abs().max(vb.abs()) * (relative_tolerance_pct / 100.0)
        } else {
            0.0
        };
        let eff_tol = numeric_tolerance.max(rel_tol);
        if diff <= eff_tol {
            return ComparabilityResult {
                outcome: ComparabilityOutcome::Consistent,
                reason: "Comparable numeric facts agree within tolerance".to_string(),
            };
        }
        return ComparabilityResult {
            outcome: ComparabilityOutcome::Contradiction,
            reason: format!("Numeric values differ by {diff:.4} (tolerance {eff_tol:.4})"),
        };
    }

    if a.unit != b.unit {
        return ComparabilityResult {
            outcome: ComparabilityOutcome::NotComparable,
            reason: "Unit mismatch on non-numeric facts".to_string(),
        };
    }

    let na = match a.value.as_str() {
        Some(s) => s.trim().to_lowercase(),
        None => a.value.to_string(),
    };
    let nb = match b.value.as_str() {
        Some(s) => s.trim().to_lowercase(),
        None => b.value.to_string(),
    };
    if na == nb {
        ComparabilityResult {
            outcome: ComparabilityOutcome::Consistent,
            reason: "Comparable values match".to_string(),
        }
    } else {
        ComparabilityResult {
            outcome: ComparabilityOutcome::Contradiction,
            reason: format!("Conflicting values: \"{}\" vs \"{}\"", a.value, b.value),
        }
    }
}

pub fn compare_facts(a: &FactNode, b: &FactNode, numeric_tolerance: f64) -> ComparabilityResult {
    compare_facts_with_config(a, b, numeric_tolerance, 0.0, &BTreeMap::new())
}
