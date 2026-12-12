use beetle_qa::baseline::{apply_baseline_diff, load_baseline, save_baseline};
use beetle_qa::comparability::{compare_facts, ComparabilityOutcome};
use beetle_qa::config::{BeetleConfig, DeclarativeFactRule};
use beetle_qa::ingest::assert_safe_url;
use beetle_qa::ir::{FactNode, FindingStatus, GraphContribution, ObservationNode, SiteGraph, SourceType};
use beetle_qa::reporters::{format_agent_manifest, format_markdown, format_sarif};
use beetle_qa::run_beetle;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use tempfile::tempdir;

fn make_fact(val: serde_json::Value, unit: Option<&str>, scope: &[(&str, &str)]) -> FactNode {
    let mut sc = BTreeMap::new();
    for &(k, v) in scope {
        sc.insert(k.to_string(), v.to_string());
    }
    FactNode {
        id: "fact:test".to_string(),
        entity_id: "product:widget".to_string(),
        predicate: "price".to_string(),
        value: val,
        datatype: "currency".to_string(),
        unit: unit.map(|s| s.to_string()),
        scope: sc,
        valid_from: None,
        valid_until: None,
        observation_ids: vec!["obs:1".to_string()],
    }
}

#[test]
fn tier1_fact_comparability_prevents_false_positives() {
    // Same scope, different values => CONTRADICTION
    let r1 = compare_facts(
        &make_fact(serde_json::json!(199.0), Some("USD"), &[("region", "US")]),
        &make_fact(serde_json::json!(249.0), Some("USD"), &[("region", "US")]),
        0.05,
    );
    assert_eq!(r1.outcome, ComparabilityOutcome::Contradiction);

    // Different scopes (2025 vs 2026) => NOT_COMPARABLE
    let r2 = compare_facts(
        &make_fact(serde_json::json!(45.2), None, &[("season", "2025")]),
        &make_fact(serde_json::json!(38.1), None, &[("season", "2026")]),
        0.05,
    );
    assert_eq!(r2.outcome, ComparabilityOutcome::NotComparable);

    // Explicit unit conversion (100 INR_LAKH == 1.0 INR_CR) => CONSISTENT
    let r3 = compare_facts(
        &make_fact(serde_json::json!(100.0), Some("INR_LAKH"), &[("season", "2027")]),
        &make_fact(serde_json::json!(1.0), Some("INR_CR"), &[("season", "2027")]),
        0.05,
    );
    assert_eq!(r3.outcome, ComparabilityOutcome::Consistent);

    // Incompatible units (USD vs kg) => NOT_COMPARABLE
    let r4 = compare_facts(
        &make_fact(serde_json::json!(10.0), Some("USD"), &[]),
        &make_fact(serde_json::json!(10.0), Some("kg"), &[]),
        0.05,
    );
    assert_eq!(r4.outcome, ComparabilityOutcome::NotComparable);

    // Non-overlapping temporal validity => NOT_COMPARABLE
    let mut f_old = make_fact(serde_json::json!(100.0), Some("USD"), &[]);
    f_old.valid_from = Some("2024-01-01".to_string());
    f_old.valid_until = Some("2024-12-31".to_string());
    let mut f_new = make_fact(serde_json::json!(120.0), Some("USD"), &[]);
    f_new.valid_from = Some("2025-01-01".to_string());
    f_new.valid_until = Some("2025-12-31".to_string());
    assert_eq!(
        compare_facts(&f_old, &f_new, 0.05).outcome,
        ComparabilityOutcome::NotComparable
    );
}

#[test]
fn tier1_ssrf_guard_blocks_private_and_metadata_ips() {
    assert!(assert_safe_url("http://169.254.169.254/latest/meta-data/", false).is_err());
    assert!(assert_safe_url("http://127.0.0.1:8787/", false).is_err());
    assert!(assert_safe_url("http://10.0.0.5/admin", false).is_err());
    assert!(assert_safe_url("http://[::1]:3000/", false).is_err());
    assert!(assert_safe_url("file:///etc/passwd", false).is_err());
    assert!(assert_safe_url("http://127.0.0.1:8787/", true).is_ok());
}

#[test]
fn tier1_sitegraph_preserves_conflicting_observations() {
    let mut g = SiteGraph::new("https://example.com");
    g.apply_contributions(vec![GraphContribution {
        observations: vec![
            ObservationNode {
                id: "obs:a".to_string(),
                route_id: Some("route:/a".to_string()),
                source_type: SourceType::Build,
                observed_at: "2026-01-01T00:00:00Z".to_string(),
                selector: None,
                content_hash: "h1".to_string(),
                excerpt: None,
                provenance: "test".to_string(),
                source_location: None,
            },
            ObservationNode {
                id: "obs:b".to_string(),
                route_id: Some("route:/b".to_string()),
                source_type: SourceType::Live,
                observed_at: "2026-01-01T00:00:00Z".to_string(),
                selector: None,
                content_hash: "h2".to_string(),
                excerpt: None,
                provenance: "test".to_string(),
                source_location: None,
            },
        ],
        facts: vec![
            make_fact(serde_json::json!(10.0), Some("USD"), &[]),
            make_fact(serde_json::json!(15.0), Some("USD"), &[]),
        ],
        ..Default::default()
    }]);
    assert_eq!(g.get_facts_by_entity("product:widget").len(), 2);
}

#[test]
fn tier2_controlled_defect_injection_ecommerce_fixture() {
    let tmp = tempdir().unwrap();
    let pub_dir = tmp.path().join("public");
    let write = |rel: &str, html: &str| {
        let full = pub_dir.join(rel);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, html).unwrap();
    };

    let clean_style = "<style>header{display:flex;padding:12px;background:#fff;color:#111;border-bottom:1px solid #ddd;}footer{padding:16px;color:#555;}main{max-width:960px;margin:0 auto;padding:16px;}</style>";

    // Homepage with Organization missing @id
    write(
        "index.html",
        &format!(
            r#"<!doctype html><html lang="en"><head><title>Acme Store</title>{clean_style}<script type="application/ld+json">{{"@context":"https://schema.org","@type":"Organization","name":"Acme Corp"}}</script></head><body><header><nav><a href="/">Home</a><a href="/products/widget">Widget</a></nav></header><main><h1>Acme Store</h1><a href="/products/widget">Buy Widget</a><a href="/compare/widget-vs-gadget">Compare</a></main><footer><a href="/products/widget">Products</a></footer></body></html>"#
        ),
    );

    // Product page: Widget $199 (US), Dataset missing license, duplicate #dup ID, broken internal link, 82th ordinal, $-10.00, unlabeled input, button aria-label mismatch
    write(
        "products/widget/index.html",
        &format!(
            r#"<!doctype html><html lang="en"><head><title>Widget — Acme</title>{clean_style}<script type="application/ld+json">{{"@context":"https://schema.org","@type":"Dataset","name":"Widget Pricing","description":"Comprehensive historical retail pricing dataset for Acme Widget across North America."}}</script><script type="application/ld+json">{{"@context":"https://schema.org","@type":"Organization","name":"Acme Corp"}}</script></head><body><header><nav><a href="/">Home</a><a href="/products/widget">Widget</a></nav></header><main><h1>Acme Widget</h1><div class="price" id="dup">$199.00</div><div id="dup">Ranked 82th in category · Save $-10.00</div><input type="search" placeholder="Filter" /><button aria-label="Toggle color">Dark</button><a href="/does-not-exist-404">Broken Link</a></main><footer><a href="/products/widget">Products</a></footer></body></html>"#
        ),
    );

    // Compare page: Widget $249 (CONTRADICTION!), SportsEvent missing location/startDate, >NaN< leak
    write(
        "compare/widget-vs-gadget/index.html",
        &format!(
            r#"<!doctype html><html lang="en"><head><title>Widget vs Gadget</title>{clean_style}<script type="application/ld+json">{{"@context":"https://schema.org","@type":"SportsEvent","name":"Widget Launch Event"}}</script></head><body><header><nav><a href="/">Home</a><a href="/products/widget">Widget</a></nav></header><main><h1>Widget vs Gadget</h1><div class="price">$249.00</div><p>Total: <span>NaN</span></p></main><footer><a href="/products/widget">Products</a></footer></body></html>"#
        ),
    );

    // Soft-404 route + unstyled .site-nav chrome (with >200 chars inline body CSS!) + "No matching posts" + missing <main>
    write(
        "broken-soft-404/index.html",
        r#"<!doctype html><html lang="en"><head><title>Acme Store</title><style>body{margin:0;padding:0;font-family:sans-serif;background:#ffffff;color:#111111;}div.box{max-width:960px;margin:24px auto;padding:16px;border:1px solid #eeeeee;border-radius:8px;box-shadow:0 2px 6px rgba(0,0,0,0.05);}p{line-height:1.6;margin:12px 0;}</style></head><body><header class="site-nav"><nav><a href="/">Home</a></nav></header><div class="box"><h1>Acme Store</h1><p>No matching posts</p></div></body></html>"#,
    );

    let mut scope_us = BTreeMap::new();
    scope_us.insert("region".to_string(), "US".to_string());

    let mut cfg = BeetleConfig::default();
    cfg.dir = Some(pub_dir.to_string_lossy().to_string());
    cfg.base_url = "https://acme.example.com".to_string();
    cfg.baseline_path = None;
    cfg.homepage_soft_404_title = Some("Acme Store".to_string());
    cfg.check_static_links = true;
    cfg.declarative_facts = vec![DeclarativeFactRule {
        entity_type: "product".to_string(),
        predicate: "price".to_string(),
        value_selector: ".price".to_string(),
        datatype: "currency".to_string(),
        entity_from_path: Some(r"/(?:products|compare)/(widget)".to_string()),
        entity_selector: None,
        unit: Some("USD".to_string()),
        scope: scope_us,
    }];

    let res = run_beetle("fast", &cfg, &[]).unwrap();
    let rules: BTreeSet<&str> = res.report.findings.iter().map(|f| f.rule_id.as_str()).collect();

    assert!(!res.report.passed);
    for expected in [
        "cross_route_fact_contradiction",
        "broken_internal_link",
        "html_duplicate_id",
        "gsc_rich_result_critical",
        "gsc_rich_result_warning",
        "schema_missing_entity_id",
        "template_artifact_leak",
        "homepage_soft_404",
        "unstyled_shared_chrome",
        "ssr_empty_state_leak",
        "broken_english_ordinal",
        "currency_sign_typo",
        "unlabeled_form_control",
        "label_content_name_mismatch",
        "missing_main_landmark",
    ] {
        assert!(rules.contains(expected), "Missing expected defect rule: {expected} (found: {rules:?})");
    }

    // Verify SARIF, Markdown (template-clustered), and compact Agent manifest
    let md = format_markdown(&res.report);
    assert!(md.contains("What is wrong:") && md.contains("What it can hurt:"));
    let sarif: serde_json::Value = serde_json::from_str(&format_sarif(&res.report)).unwrap();
    assert_eq!(sarif["version"], "2.1.0");
    let agent: serde_json::Value = serde_json::from_str(&format_agent_manifest(&res.report)).unwrap();
    assert!(agent["root_cause_clusters"].as_array().unwrap().len() >= 10);

    // Verify 6-state baseline save + diff
    let bl_path = tmp.path().join("beetle-baseline.json");
    save_baseline(&bl_path, &res.report.findings, None).unwrap();
    let loaded = load_baseline(Some(&bl_path)).unwrap();
    let diffed = apply_baseline_diff(res.report.findings.clone(), loaded.as_ref());
    assert!(diffed.iter().all(|f| f.status == FindingStatus::Persisting));
}
