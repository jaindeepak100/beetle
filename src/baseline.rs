use crate::config::GatePolicy;
use crate::ir::{Finding, FindingStatus, Severity, IR_VERSION};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BaselineEntry {
    pub fingerprint: String,
    pub rule_id: String,
    pub severity: Severity,
    pub title: String,
    pub affected_routes: Vec<String>,
    pub first_seen_at: String,
    pub last_seen_at: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub suppressed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suppress_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_at: Option<String>,
}

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BaselineFile {
    pub schema_version: String,
    pub ir_version: String,
    pub updated_at: String,
    pub entries: BTreeMap<String, BaselineEntry>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GateReport {
    pub ir_version: String,
    pub base_url: String,
    pub mode: String,
    pub timestamp: String,
    pub duration_ms: u128,
    pub routes_scanned: usize,
    pub templates_detected: usize,
    pub entities_indexed: usize,
    pub facts_indexed: usize,
    pub observations_indexed: usize,
    pub passed: bool,
    pub failure_reasons: Vec<String>,
    pub counts_by_severity: BTreeMap<Severity, usize>,
    pub counts_by_status: BTreeMap<FindingStatus, usize>,
    pub findings: Vec<Finding>,
}

pub fn load_baseline(path: Option<&Path>) -> Result<Option<BaselineFile>, String> {
    let Some(p) = path else { return Ok(None) };
    if !p.exists() {
        return Ok(None);
    }
    let raw = fs::read_to_string(p).map_err(|e| format!("Failed reading baseline {}: {e}", p.display()))?;
    let parsed: BaselineFile =
        serde_json::from_str(&raw).map_err(|e| format!("Invalid baseline JSON {}: {e}", p.display()))?;
    Ok(Some(parsed))
}

pub fn save_baseline(
    path: &Path,
    findings: &[Finding],
    existing: Option<&BaselineFile>,
) -> Result<BaselineFile, String> {
    let now = Utc::now().to_rfc3339();
    let mut entries = BTreeMap::new();

    let active_fps: BTreeSet<&str> = findings
        .iter()
        .filter(|f| f.status != FindingStatus::Resolved)
        .map(|f| f.fingerprint.as_str())
        .collect();

    if let Some(ex) = existing {
        for (fp, e) in &ex.entries {
            if !active_fps.contains(fp.as_str()) {
                let mut retained = e.clone();
                if !retained.suppressed && retained.resolved_at.is_none() {
                    retained.resolved_at = Some(now.clone());
                }
                entries.insert(fp.clone(), retained);
            }
        }
    }

    for f in findings {
        if f.status == FindingStatus::Resolved {
            continue;
        }
        let prev = existing.and_then(|ex| ex.entries.get(&f.fingerprint));
        entries.insert(
            f.fingerprint.clone(),
            BaselineEntry {
                fingerprint: f.fingerprint.clone(),
                rule_id: f.rule_id.clone(),
                severity: f.severity,
                title: f.title.clone(),
                affected_routes: f.affected_routes.clone(),
                first_seen_at: prev.map(|p| p.first_seen_at.clone()).unwrap_or_else(|| now.clone()),
                last_seen_at: now.clone(),
                suppressed: prev.map(|p| p.suppressed).unwrap_or(false),
                suppress_reason: prev.and_then(|p| p.suppress_reason.clone()),
                resolved_at: None,
            },
        );
    }

    let file = BaselineFile {
        schema_version: "1.0".to_string(),
        ir_version: IR_VERSION.to_string(),
        updated_at: now,
        entries,
    };

    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = fs::create_dir_all(parent);
        }
    }
    let json = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
    fs::write(path, format!("{json}\n")).map_err(|e| format!("Failed writing baseline: {e}"))?;
    Ok(file)
}

pub fn apply_baseline_diff(findings: Vec<Finding>, baseline: Option<&BaselineFile>) -> Vec<Finding> {
    let Some(base) = baseline else {
        return findings
            .into_iter()
            .map(|mut f| {
                f.status = FindingStatus::New;
                f
            })
            .collect();
    };

    let mut current_fps = BTreeSet::new();
    let mut out: Vec<Finding> = findings
        .into_iter()
        .map(|mut f| {
            current_fps.insert(f.fingerprint.clone());
            if let Some(prev) = base.entries.get(&f.fingerprint) {
                if prev.suppressed {
                    f.status = FindingStatus::Suppressed;
                } else if prev.resolved_at.is_some() {
                    f.status = FindingStatus::Reappeared;
                } else if prev.severity != f.severity || prev.affected_routes != f.affected_routes {
                    f.status = FindingStatus::Changed;
                } else {
                    f.status = FindingStatus::Persisting;
                }
            } else {
                f.status = FindingStatus::New;
            }
            f
        })
        .collect();

    // Emit Resolved entries for previously-active baseline findings that are now fixed
    for (fp, prev) in &base.entries {
        if !prev.suppressed && prev.resolved_at.is_none() && !current_fps.contains(fp) {
            out.push(Finding {
                id: format!("fnd:{fp}"),
                fingerprint: fp.clone(),
                rule_id: prev.rule_id.clone(),
                severity: prev.severity,
                detection_method: crate::ir::DetectionMethod::Deterministic,
                confidence: None,
                status: FindingStatus::Resolved,
                title: prev.title.clone(),
                description: format!("Resolved since baseline: {}", prev.title),
                evidence: Vec::new(),
                affected_routes: prev.affected_routes.clone(),
                entity_ids: Vec::new(),
                template_ids: Vec::new(),
                remediation: None,
                source: "beetle:baseline".to_string(),
            });
        }
    }

    out
}

pub fn sort_findings_deterministically(findings: &mut [Finding]) {
    findings.sort_by(|a, b| {
        a.severity
            .cmp(&b.severity)
            .then_with(|| a.rule_id.cmp(&b.rule_id))
            .then_with(|| {
                a.affected_routes
                    .first()
                    .cmp(&b.affected_routes.first())
            })
            .then_with(|| a.fingerprint.cmp(&b.fingerprint))
    });
}

pub fn evaluate_gate(
    findings: &[Finding],
    policy: &GatePolicy,
    has_baseline: bool,
) -> (bool, Vec<String>, BTreeMap<Severity, usize>, BTreeMap<FindingStatus, usize>) {
    let ignore: BTreeSet<&str> = policy.ignore_rules.iter().map(|s| s.as_str()).collect();
    let mut by_sev = BTreeMap::from([
        (Severity::P0, 0usize),
        (Severity::P1, 0),
        (Severity::P2, 0),
        (Severity::P3, 0),
    ]);
    let mut by_status = BTreeMap::from([
        (FindingStatus::New, 0usize),
        (FindingStatus::Persisting, 0),
        (FindingStatus::Resolved, 0),
        (FindingStatus::Changed, 0),
        (FindingStatus::Suppressed, 0),
        (FindingStatus::Reappeared, 0),
    ]);

    let mut active = Vec::new();
    for f in findings {
        *by_status.entry(f.status).or_insert(0) += 1;
        if f.status != FindingStatus::Suppressed
            && f.status != FindingStatus::Resolved
            && !ignore.contains(f.rule_id.as_str())
        {
            *by_sev.entry(f.severity).or_insert(0) += 1;
            active.push(f);
        }
    }

    let mut reasons = Vec::new();
    for sev in &policy.fail_on {
        let count = *by_sev.get(sev).unwrap_or(&0);
        if count > 0 {
            reasons.push(format!("{count} active {sev:?} finding(s) violate gate.fail_on"));
        }
    }

    if has_baseline {
        let new_findings: Vec<&&Finding> = active
            .iter()
            .filter(|f| f.status == FindingStatus::New || f.status == FindingStatus::Reappeared)
            .collect();
        if policy.fail_on_new_findings && !new_findings.is_empty() {
            reasons.push(format!("{} new finding(s) introduced since baseline", new_findings.len()));
        } else if policy.fail_on_regression {
            let reg = new_findings
                .iter()
                .filter(|f| f.severity == Severity::P0 || f.severity == Severity::P1)
                .count();
            if reg > 0 {
                reasons.push(format!("{reg} new P0/P1 regression(s) introduced since baseline"));
            }
        }
    }

    (reasons.is_empty(), reasons, by_sev, by_status)
}
