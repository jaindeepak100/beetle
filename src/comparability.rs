use crate::ir::FactNode;
use chrono::{DateTime, NaiveDate};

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

fn unit_factor(unit: &str) -> Option<(&'static str, f64)> {
    match unit {
        "m" => Some(("length", 1.0)),
        "km" => Some(("length", 1000.0)),
        "cm" => Some(("length", 0.01)),
        "mm" => Some(("length", 0.001)),
        "g" => Some(("mass", 1.0)),
        "kg" => Some(("mass", 1000.0)),
        "mg" => Some(("mass", 0.001)),
        "INR_CR" => Some(("inr", 1.0)),
        "INR_LAKH" => Some(("inr", 0.01)),
        "INR" => Some(("inr", 1e-7)),
        "USD" => Some(("usd", 1.0)),
        "USD_CENTS" => Some(("usd", 0.01)),
        "s" => Some(("time", 1.0)),
        "ms" => Some(("time", 0.001)),
        "min" => Some(("time", 60.0)),
        "h" => Some(("time", 3600.0)),
        _ => None,
    }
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
    let a_start = a
        .valid_from
        .as_deref()
        .map(parse_ts)
        .unwrap_or(Some(i64::MIN));
    let a_end = a
        .valid_until
        .as_deref()
        .map(parse_ts)
        .unwrap_or(Some(i64::MAX));
    let b_start = b
        .valid_from
        .as_deref()
        .map(parse_ts)
        .unwrap_or(Some(i64::MIN));
    let b_end = b
        .valid_until
        .as_deref()
        .map(parse_ts)
        .unwrap_or(Some(i64::MAX));
    match (a_start, a_end, b_start, b_end) {
        (Some(as_), Some(ae), Some(bs), Some(be)) => as_ <= be && bs <= ae,
        _ => false,
    }
}

/// Core Fact Comparability Engine:
/// Never flags different scopes, incompatible units, or non-overlapping timeframes as contradictions.
pub fn compare_facts(a: &FactNode, b: &FactNode, numeric_tolerance: f64) -> ComparabilityResult {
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
                (Some(ua), Some(ub)) => match (unit_factor(ua), unit_factor(ub)) {
                    (Some((ga, fa)), Some((gb, fb))) if ga == gb => {
                        va *= fa;
                        vb *= fb;
                    }
                    _ => {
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
        if diff <= numeric_tolerance {
            return ComparabilityResult {
                outcome: ComparabilityOutcome::Consistent,
                reason: "Comparable numeric facts agree within tolerance".to_string(),
            };
        }
        return ComparabilityResult {
            outcome: ComparabilityOutcome::Contradiction,
            reason: format!("Numeric values differ by {diff:.4} (tolerance {numeric_tolerance})"),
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
