use crate::baseline::GateReport;
use crate::ir::{DetectionMethod, Finding, FindingStatus, Severity};
use crate::rules::rule_spec;
use crate::BEETLE_VERSION;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

fn rule_meta(rule_id: &str) -> (&'static str, &'static str) {
    let spec = rule_spec(rule_id);
    (spec.category, spec.impact)
}

/// Template-Clustered Root-Cause Markdown Report:
/// Groups failures by Category -> (RuleId, TemplateId) so 1,000 identical template errors
/// become 1 crisp root-cause bullet with What is wrong, What it can hurt, and How to fix.
pub fn format_markdown(report: &GateReport) -> String {
    let status = if report.passed { "PASS" } else { "FAIL" };
    let mechanical_count = *report.counts_by_method.get("deterministic").unwrap_or(&0);
    let judgment_count = *report.counts_by_method.get("heuristic").unwrap_or(&0)
        + *report.counts_by_method.get("assisted").unwrap_or(&0);

    let mut lines = vec![
        format!("# Beetle Website Integrity Report — {} [{status}]", report.base_url),
        String::new(),
        format!(
            "**Scan Summary:** Mode `{}` ({}ms) · **{}** routes · **{}** templates · **{}** entities · **{}** facts · **{}** observations",
            report.mode,
            report.duration_ms,
            report.routes_scanned,
            report.templates_detected,
            report.entities_indexed,
            report.facts_indexed,
            report.observations_indexed
        ),
        format!(
            "**Severity Breakdown:** P0 (Blocker)={} · P1 (High)={} · P2 (Medium)={} · P3 (Low)={} _(new={}, persisting={}, changed={}, resolved={}, reappeared={})_",
            report.counts_by_severity.get(&Severity::P0).unwrap_or(&0),
            report.counts_by_severity.get(&Severity::P1).unwrap_or(&0),
            report.counts_by_severity.get(&Severity::P2).unwrap_or(&0),
            report.counts_by_severity.get(&Severity::P3).unwrap_or(&0),
            report.counts_by_status.get(&FindingStatus::New).unwrap_or(&0),
            report.counts_by_status.get(&FindingStatus::Persisting).unwrap_or(&0),
            report.counts_by_status.get(&FindingStatus::Changed).unwrap_or(&0),
            report.counts_by_status.get(&FindingStatus::Resolved).unwrap_or(&0),
            report.counts_by_status.get(&FindingStatus::Reappeared).unwrap_or(&0),
        ),
        format!(
            "**Verification Split:** Mechanical (Deterministic)={mechanical_count} · Judgment (Heuristic/Assisted)={judgment_count}"
        ),
    ];

    if !report.failure_reasons.is_empty() {
        lines.push(String::new());
        lines.push("## Why the Gate Failed".to_string());
        for r in &report.failure_reasons {
            lines.push(format!("- **Blocked:** {r}"));
        }
    }

    let actionable: Vec<&Finding> = report
        .findings
        .iter()
        .filter(|f| f.status != FindingStatus::Suppressed && f.status != FindingStatus::Resolved)
        .collect();

    if actionable.is_empty() {
        lines.push(String::new());
        lines.push("## Issues Found".to_string());
        lines.push("No active integrity issues found — your site is clean across every checked layer.".to_string());
        return format!("{}\n", lines.join("\n"));
    }

    let render_section = |lines: &mut Vec<String>, heading: &str, subset: &[&Finding]| {
        if subset.is_empty() {
            return;
        }
        let mut by_cat: BTreeMap<&str, BTreeMap<(String, String), Vec<&Finding>>> = BTreeMap::new();
        for f in subset {
            let (cat, _) = rule_meta(&f.rule_id);
            let tmpl = f
                .template_ids
                .first()
                .cloned()
                .unwrap_or_else(|| "sitewide".to_string());
            by_cat
                .entry(cat)
                .or_default()
                .entry((f.rule_id.clone(), tmpl))
                .or_default()
                .push(f);
        }

        let cluster_total: usize = by_cat.values().map(|m| m.len()).sum();
        lines.push(String::new());
        lines.push(format!(
            "## {heading} ({cluster_total} cluster(s) across {} finding(s))",
            subset.len()
        ));

        for (cat, clusters) in by_cat {
            let total: usize = clusters.values().map(|v| v.len()).sum();
            lines.push(String::new());
            lines.push(format!("### {cat} ({total})"));
            for ((rule_id, tmpl), items) in clusters {
                let first = items[0];
                let (_, impact) = rule_meta(&rule_id);
                let all_routes: Vec<String> = items
                    .iter()
                    .flat_map(|i| i.affected_routes.iter().cloned())
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect();
                let preview = all_routes.iter().take(4).cloned().collect::<Vec<_>>().join(", ");
                let more = if all_routes.len() > 4 {
                    format!(" (+{} more)", all_routes.len() - 4)
                } else {
                    String::new()
                };

                lines.push(format!(
                    "- **[{:?}] `{rule_id}`** on `{tmpl}` — **{} node(s) affected** _({})_",
                    first.severity,
                    items.len(),
                    first.source
                ));
                lines.push(format!("  - **What is wrong:** {}", first.title));
                lines.push(format!("  - **What it can hurt:** {impact}"));
                lines.push(format!("  - **Sample routes:** {preview}{more}"));
                if let Some(rem) = &first.remediation {
                    lines.push(format!("  - **How to fix:** {rem}"));
                }
            }
        }
    };

    let mechanical: Vec<&Finding> = actionable
        .iter()
        .copied()
        .filter(|f| f.detection_method == DetectionMethod::Deterministic)
        .collect();
    let judgment: Vec<&Finding> = actionable
        .iter()
        .copied()
        .filter(|f| f.detection_method != DetectionMethod::Deterministic)
        .collect();

    render_section(&mut lines, "Mechanical Violations — Hard CI Checks", &mechanical);
    render_section(&mut lines, "Judgment & Heuristic Warnings — Human Review", &judgment);

    format!("{}\n", lines.join("\n"))
}

pub fn format_json(report: &GateReport) -> String {
    serde_json::to_string_pretty(report).unwrap_or_else(|_| "{}".to_string()) + "\n"
}

#[derive(Serialize)]
struct AgentCluster {
    rule_id: String,
    severity: Severity,
    detection_method: DetectionMethod,
    template: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    source_template: Option<String>,
    affected_count: usize,
    sample_routes: Vec<String>,
    example_title: String,
    remediation: Option<String>,
}

/// Resolve a Beetle template ID (e.g. `tmpl:products/:slug`) to a source file path
/// using explicit `beetle.toml` `[source_map]` first, then common Next.js/Astro/SvelteKit conventions.
pub fn resolve_source_template(
    template_id: &str,
    source_map: &BTreeMap<String, String>,
) -> Option<String> {
    if let Some(mapped) = source_map.get(template_id) {
        return Some(mapped.clone());
    }
    let clean = template_id.strip_prefix("tmpl:")?;
    let candidates: Vec<String> = if clean == "home" {
        vec![
            "app/page.tsx",
            "src/app/page.tsx",
            "pages/index.tsx",
            "src/pages/index.tsx",
            "src/pages/index.astro",
            "src/routes/+page.svelte",
        ]
        .into_iter()
        .map(String::from)
        .collect()
    } else if let Some(prefix) = clean.strip_suffix("/:slug") {
        vec![
            format!("app/{prefix}/[slug]/page.tsx"),
            format!("src/app/{prefix}/[slug]/page.tsx"),
            format!("pages/{prefix}/[slug].tsx"),
            format!("src/pages/{prefix}/[slug].tsx"),
            format!("src/pages/{prefix}/[slug].astro"),
            format!("src/routes/{prefix}/[slug]/+page.svelte"),
        ]
    } else {
        vec![
            format!("app/{clean}/page.tsx"),
            format!("src/app/{clean}/page.tsx"),
            format!("pages/{clean}.tsx"),
            format!("src/pages/{clean}.tsx"),
            format!("src/pages/{clean}.astro"),
            format!("src/routes/{clean}/+page.svelte"),
        ]
    };
    candidates
        .into_iter()
        .find(|p| std::path::Path::new(p).exists())
}

/// Compact, token-efficient JSON fix manifest specifically designed for AI coding agents.
pub fn format_agent_manifest(report: &GateReport) -> String {
    format_agent_manifest_with_source_map(report, &BTreeMap::new())
}

pub fn format_agent_manifest_with_source_map(
    report: &GateReport,
    source_map: &BTreeMap<String, String>,
) -> String {
    let mut clusters: BTreeMap<(String, String), Vec<&Finding>> = BTreeMap::new();
    for f in &report.findings {
        if f.status == FindingStatus::Suppressed || f.status == FindingStatus::Resolved {
            continue;
        }
        let tmpl = f
            .template_ids
            .first()
            .cloned()
            .unwrap_or_else(|| "sitewide".to_string());
        clusters.entry((f.rule_id.clone(), tmpl)).or_default().push(f);
    }

    let root_causes: Vec<AgentCluster> = clusters
        .into_iter()
        .map(|((rule_id, template), items)| {
            let first = items[0];
            let sample_routes: Vec<String> = items
                .iter()
                .flat_map(|i| i.affected_routes.iter().cloned())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .take(5)
                .collect();
            let source_template = resolve_source_template(&template, source_map);
            AgentCluster {
                rule_id,
                severity: first.severity,
                detection_method: first.detection_method,
                template,
                source_template,
                affected_count: items.len(),
                sample_routes,
                example_title: first.title.clone(),
                remediation: first.remediation.clone(),
            }
        })
        .collect();

    let mechanical_count = *report.counts_by_method.get("deterministic").unwrap_or(&0);
    let judgment_count = *report.counts_by_method.get("heuristic").unwrap_or(&0)
        + *report.counts_by_method.get("assisted").unwrap_or(&0);

    let payload = serde_json::json!({
        "tool": "beetle",
        "passed": report.passed,
        "duration_ms": report.duration_ms,
        "routes_scanned": report.routes_scanned,
        "mechanical_count": mechanical_count,
        "judgment_count": judgment_count,
        "failure_reasons": report.failure_reasons,
        "root_cause_clusters": root_causes,
    });
    serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_string()) + "\n"
}

/// Token-efficient, action-oriented output format designed for AI coding agents (`--format llm`).
pub fn format_llm(report: &GateReport, source_map: &BTreeMap<String, String>) -> String {
    let mut out = String::new();
    let status = if report.passed { "PASS" } else { "FAIL" };
    let p0 = *report.counts_by_severity.get(&Severity::P0).unwrap_or(&0);
    let p1 = *report.counts_by_severity.get(&Severity::P1).unwrap_or(&0);
    let p2 = *report.counts_by_severity.get(&Severity::P2).unwrap_or(&0);
    let p3 = *report.counts_by_severity.get(&Severity::P3).unwrap_or(&0);

    let active: Vec<&Finding> = report
        .findings
        .iter()
        .filter(|f| f.status != FindingStatus::Resolved && f.status != FindingStatus::Suppressed)
        .collect();

    out.push_str(&format!(
        "BEETLE status={status} routes={} duration_ms={} active={} (P0={p0} P1={p1} P2={p2} P3={p3})\n",
        report.routes_scanned,
        report.duration_ms,
        active.len()
    ));
    if !report.failure_reasons.is_empty() {
        out.push_str(&format!("GATE_FAIL: {}\n", report.failure_reasons.join("; ")));
    }
    if active.is_empty() {
        out.push_str("OK: 0 active issues.\n");
        return out;
    }

    // Group compactly by (severity_rank, rule_id)
    let mut groups: BTreeMap<(u8, String), Vec<&Finding>> = BTreeMap::new();
    for f in active {
        let rank = match f.severity {
            Severity::P0 => 0,
            Severity::P1 => 1,
            Severity::P2 => 2,
            Severity::P3 => 3,
        };
        groups.entry((rank, f.rule_id.clone())).or_default().push(f);
    }

    for ((_, rule_id), items) in groups {
        let first = items[0];
        let method = match first.detection_method {
            crate::ir::DetectionMethod::Deterministic => "deterministic",
            crate::ir::DetectionMethod::Heuristic => "heuristic",
            crate::ir::DetectionMethod::Assisted => "assisted",
        };
        out.push_str(&format!(
            "\n[{:?}] {} (count={}, method={})\n",
            first.severity,
            rule_id,
            items.len(),
            method
        ));
        if let Some(rem) = &first.remediation {
            out.push_str(&format!("  fix: {rem}\n"));
        }
        for f in items.iter().take(8) {
            let route = f
                .affected_routes
                .first()
                .map(|s| s.as_str())
                .unwrap_or("(site)");
            let tmpl_src = f
                .template_ids
                .first()
                .and_then(|t| source_map.get(t))
                .map(|s| format!(" src={s}"))
                .unwrap_or_default();
            out.push_str(&format!("  - {route}: {}{tmpl_src}\n", f.title));
        }
        if items.len() > 8 {
            out.push_str(&format!("  - (+{} more)\n", items.len() - 8));
        }
    }

    out
}

pub fn format_sarif(report: &GateReport) -> String {
    let mut rules_map = BTreeMap::new();
    let mut results = Vec::new();

    for f in &report.findings {
        if f.status == FindingStatus::Suppressed || f.status == FindingStatus::Resolved {
            continue;
        }
        rules_map.entry(f.rule_id.clone()).or_insert_with(|| {
            let (category, canonical_desc) = rule_meta(&f.rule_id);
            serde_json::json!({
                "id": f.rule_id,
                "name": f.rule_id,
                "shortDescription": { "text": format!("{category}: {canonical_desc}") }
            })
        });
        let level = match f.severity {
            Severity::P0 | Severity::P1 => "error",
            Severity::P2 => "warning",
            Severity::P3 => "note",
        };
        let locs: Vec<serde_json::Value> = f
            .evidence
            .iter()
            .filter_map(|e| e.source_location.as_ref())
            .filter_map(|loc| {
                loc.file.as_ref().map(|file| {
                    serde_json::json!({
                        "physicalLocation": {
                            "artifactLocation": { "uri": file }
                        }
                    })
                })
            })
            .take(3)
            .collect();

        let mut res = serde_json::json!({
            "ruleId": f.rule_id,
            "level": level,
            "message": { "text": format!("{} — {}", f.title, f.description) },
            "partialFingerprints": { "primaryLocationLineHash": f.fingerprint },
        });
        if !locs.is_empty() {
            res["locations"] = serde_json::Value::Array(locs);
        }
        results.push(res);
    }

    let sarif = serde_json::json!({
        "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
        "version": "2.1.0",
        "runs": [{
            "tool": {
                "driver": {
                    "name": "Beetle Website Integrity Engine",
                    "version": BEETLE_VERSION,
                    "informationUri": "https://github.com/jaindeepak100/beetle",
                    "rules": rules_map.into_values().collect::<Vec<_>>(),
                }
            },
            "results": results,
        }]
    });
    serde_json::to_string_pretty(&sarif).unwrap_or_else(|_| "{}".to_string()) + "\n"
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// JUnit XML report for GitLab CI, Jenkins, Azure DevOps, and CircleCI test-result dashboards.
pub fn format_junit(report: &GateReport) -> String {
    let active: Vec<&Finding> = report
        .findings
        .iter()
        .filter(|f| f.status != FindingStatus::Suppressed && f.status != FindingStatus::Resolved)
        .collect();
    let time_sec = format!("{:.3}", report.duration_ms as f64 / 1000.0);
    let total_tests = active.len().max(1);
    let failures = active.len();

    let mut out = String::new();
    out.push_str(r#"<?xml version="1.0" encoding="UTF-8"?>"#);
    out.push('\n');
    out.push_str(&format!(
        r#"<testsuites name="Beetle Website Integrity Engine" tests="{total_tests}" failures="{failures}" time="{time_sec}">"#
    ));
    out.push('\n');
    out.push_str(&format!(
        r#"  <testsuite name="{}" tests="{total_tests}" failures="{failures}" time="{time_sec}">"#,
        xml_escape(&report.base_url)
    ));
    out.push('\n');

    if active.is_empty() {
        out.push_str(&format!(
            r#"    <testcase classname="beetle.gate" name="site_integrity_pass" time="{time_sec}"/>"#
        ));
        out.push('\n');
    } else {
        for f in active {
            let routes = f.affected_routes.join(", ");
            let rem = f.remediation.as_deref().unwrap_or("");
            out.push_str(&format!(
                r#"    <testcase classname="beetle.{}" name="{}">"#,
                xml_escape(&f.rule_id),
                xml_escape(&f.title)
            ));
            out.push('\n');
            out.push_str(&format!(
                r#"      <failure type="{:?}" message="{}">Routes: {}&#10;Details: {}&#10;Remediation: {}</failure>"#,
                f.severity,
                xml_escape(&f.title),
                xml_escape(&routes),
                xml_escape(&f.description),
                xml_escape(rem)
            ));
            out.push('\n');
            out.push_str("    </testcase>\n");
        }
    }

    out.push_str("  </testsuite>\n</testsuites>\n");
    out
}
