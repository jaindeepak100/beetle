use crate::baseline::GateReport;
use crate::ir::{Finding, FindingStatus, Severity};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

fn rule_meta(rule_id: &str) -> (&'static str, &'static str) {
    match rule_id {
        "cross_route_fact_contradiction" => (
            "Data & Factual Consistency",
            "Visitors and AI answer engines see conflicting numbers or facts for the same entity on different pages, directly eroding trust and authority.",
        ),
        "missing_entity_reference" => (
            "Data & Factual Consistency",
            "Pages reference entities missing from your SiteGraph, creating dead-end user journeys.",
        ),
        "sibling_fallback_stat_leak" => (
            "Data & Factual Consistency",
            "A hardcoded fallback number is leaking across multiple cards/pages, destroying analytical credibility across the template.",
        ),
        "gsc_rich_result_critical" => (
            "Google Rich Results & Structured Data",
            "Google Search Console will reject this page's Rich Result and send critical error alerts, costing you rich snippets and CTR.",
        ),
        "gsc_rich_result_warning" => (
            "Google Rich Results & Structured Data",
            "Google Search Console flags yellow enhancement warnings, limiting how prominently your page appears in search results.",
        ),
        "invalid_json_ld" => (
            "Google Rich Results & Structured Data",
            "Search engines cannot parse your structured data at all, disqualifying the page from Rich Results.",
        ),
        "schema_missing_entity_id" => (
            "Google Rich Results & Structured Data",
            "Without a stable @id URI, Google's Knowledge Graph treats repeated Organization/WebSite declarations on different pages as separate entities, weakening brand authority.",
        ),
        "broken_internal_link" | "http_error_status" | "broken_fragment_anchor" | "broken_static_asset" => (
            "Broken Links, Anchors & Static Assets",
            "Broken internal links, missing #fragment targets, missing static assets, and 4xx/5xx pages frustrate visitors, leak internal PageRank, and waste search crawl budget.",
        ),
        "broken_runtime_image" | "failed_runtime_asset" | "failed_webfont_load" => (
            "Runtime Assets, CDNs & Webfonts",
            "Failed external CDN requests, broken @font-face loads, and unloaded images (naturalWidth === 0) break page rendering in real browsers.",
        ),
        "html_duplicate_id" => (
            "HTML & Markup Quality",
            "Duplicate HTML id attributes break DOM queries, fragment anchor navigation, and screen-reader label bindings.",
        ),
        "redirect_canonical_loop" | "duplicate_h1" | "duplicate_title" | "missing_title" | "missing_h1" | "noindex_in_sitemap" | "robots_blocks_sitemap_url" | "title_too_long" | "missing_meta_description" | "description_too_long" | "missing_open_graph" => (
            "SEO Structure, Crawlability & Metadata",
            "Conflicting canonicals, robots/sitemap contradictions, duplicate or missing meta tags, and missing OpenGraph cards hurt SERP rankings and social CTR.",
        ),
        "orphan_route" | "excessive_click_depth" => (
            "Internal Link Topology & Discovery",
            "Orphan pages and deeply buried routes receive minimal internal PageRank and are frequently ignored by search engine crawlers.",
        ),
        "llms_txt_malformed" | "llms_txt_broken_link" | "llms_txt_noindex_link" => (
            "AI Discovery & llms.txt Parity",
            "Malformed or stale /llms.txt manifests send AI crawlers and coding agents to dead or noindex URLs, degrading LLM citations.",
        ),
        "missing_security_headers" => (
            "HTTP Security Headers",
            "Missing HSTS, X-Content-Type-Options, or clickjacking protection weakens transport and browser security posture.",
        ),
        "homepage_soft_404" | "unstyled_shared_chrome" | "missing_shared_footer" | "nav_set_divergence" | "template_artifact_leak" | "ssr_empty_state_leak" | "thin_content_page" | "color_token_sprawl" | "computed_style_outlier" => (
            "Template, Layout & Visual Integrity",
            "Broken templates, thin/empty shells, unstyled nav bars, computed-style outliers, or soft-404 fallbacks immediately erode visitor trust.",
        ),
        "dead_interactive_control" => (
            "Runtime Interactivity & Dead Controls",
            "Visible buttons, tabs, or toggles that trigger zero DOM, URL, or network state changes trap users in broken workflows.",
        ),
        "high_layout_shift" => (
            "Layout Stability (CLS)",
            "Cumulative Layout Shift (CLS) causes buttons and text to jump while loading, hurting Core Web Vitals rankings and causing mis-clicks.",
        ),
        "responsive_horizontal_overflow" | "responsive_text_clipping" | "responsive_element_overlap" => (
            "Responsive Layout & Viewport Integrity",
            "Horizontal overflow, clipped text, or overlapping controls across desktop/tablet/mobile viewports break usability on smaller screens.",
        ),
        "missing_main_landmark" | "skipped_heading_levels" | "unlabeled_form_control" | "label_content_name_mismatch" => (
            "Accessibility & Semantic Structure",
            "Missing landmarks, unlabeled controls, or WCAG 2.5.3 label mismatches block keyboard, voice, and screen-reader users.",
        ),
        "broken_english_ordinal" | "currency_sign_typo" | "grammar_plural_bug" => (
            "Copy & Formatting Polish",
            "Glitches like '82th', '$-2.95', or '1 items' make automated data pages look unpolished.",
        ),
        _ => (
            "General Site Integrity",
            "Degrades overall website reliability, crawlability, or user experience.",
        ),
    }
}

/// Template-Clustered Root-Cause Markdown Report:
/// Groups failures by Category -> (RuleId, TemplateId) so 1,000 identical template errors
/// become 1 crisp root-cause bullet with What is wrong, What it can hurt, and How to fix.
pub fn format_markdown(report: &GateReport) -> String {
    let status = if report.passed { "PASS" } else { "FAIL" };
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

    // Group by Category -> (rule_id, template_cluster)
    let mut by_cat: BTreeMap<&str, BTreeMap<(String, String), Vec<&Finding>>> = BTreeMap::new();
    for f in &actionable {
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

    lines.push(String::new());
    lines.push(format!(
        "## Template-Clustered Root Causes ({} cluster(s) across {} finding(s))",
        by_cat.values().map(|m| m.len()).sum::<usize>(),
        actionable.len()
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

    format!("{}\n", lines.join("\n"))
}

pub fn format_json(report: &GateReport) -> String {
    serde_json::to_string_pretty(report).unwrap_or_else(|_| "{}".to_string()) + "\n"
}

#[derive(Serialize)]
struct AgentCluster {
    rule_id: String,
    severity: Severity,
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
                template,
                source_template,
                affected_count: items.len(),
                sample_routes,
                example_title: first.title.clone(),
                remediation: first.remediation.clone(),
            }
        })
        .collect();

    let payload = serde_json::json!({
        "tool": "beetle",
        "passed": report.passed,
        "duration_ms": report.duration_ms,
        "routes_scanned": report.routes_scanned,
        "failure_reasons": report.failure_reasons,
        "root_cause_clusters": root_causes,
    });
    serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_string()) + "\n"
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
                    "version": "0.2.1",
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
