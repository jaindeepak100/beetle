use beetle_site::baseline::{
    apply_baseline_diff, compute_baseline_growth, load_baseline, save_baseline,
};
use beetle_site::comparability::{compare_facts, compare_facts_with_config, ComparabilityOutcome};
use beetle_site::config::{BeetleConfig, DeclarativeFactRule, InvariantRule, JsonFeedRule};
use beetle_site::derive_origin_from_url;
use beetle_site::diff::run_beetle_diff;
use beetle_site::ingest::{
    assert_safe_url, render_with_external_cmd, resolve_and_validate_url, split_command_args,
    RobotsRules,
};
use beetle_site::ir::{FactNode, FindingStatus, GraphContribution, ObservationNode, SiteGraph, SourceType};
use beetle_site::mcp::{handle_mcp_request, handle_mcp_request_with_cache, McpSessionCache};
use beetle_site::reporters::{
    format_agent_manifest, format_agent_manifest_with_source_map, format_junit, format_markdown,
    format_sarif,
};
use beetle_site::run_beetle;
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


#[test]
fn tier1_custom_unit_conversions_and_relative_tolerance() {
    let empty_custom = BTreeMap::new();

    // Built-in EUR <-> EUR_CENTS and GB <-> MB
    let eur = compare_facts_with_config(
        &make_fact(serde_json::json!(19.99), Some("EUR"), &[]),
        &make_fact(serde_json::json!(1999.0), Some("EUR_CENTS"), &[]),
        0.05,
        0.0,
        &empty_custom,
    );
    assert_eq!(eur.outcome, ComparabilityOutcome::Consistent);

    let data = compare_facts_with_config(
        &make_fact(serde_json::json!(2.0), Some("GB"), &[]),
        &make_fact(serde_json::json!(2000.0), Some("MB"), &[]),
        0.05,
        0.0,
        &empty_custom,
    );
    assert_eq!(data.outcome, ComparabilityOutcome::Consistent);

    // User-configured custom unit conversion (KG <-> G)
    let mut custom = BTreeMap::new();
    let mut kg_group = BTreeMap::new();
    kg_group.insert("KG".to_string(), 1.0);
    kg_group.insert("G".to_string(), 0.001);
    custom.insert("KG".to_string(), kg_group);

    let weight = compare_facts_with_config(
        &make_fact(serde_json::json!(1.5), Some("KG"), &[]),
        &make_fact(serde_json::json!(1500.0), Some("G"), &[]),
        0.05,
        0.0,
        &custom,
    );
    assert_eq!(weight.outcome, ComparabilityOutcome::Consistent);

    // Relative tolerance (0.5% allows 1000 vs 1004, rejects 1000 vs 1010)
    let rel_ok = compare_facts_with_config(
        &make_fact(serde_json::json!(1000.0), Some("USD"), &[]),
        &make_fact(serde_json::json!(1004.0), Some("USD"), &[]),
        0.05,
        0.5,
        &empty_custom,
    );
    assert_eq!(rel_ok.outcome, ComparabilityOutcome::Consistent);

    let rel_fail = compare_facts_with_config(
        &make_fact(serde_json::json!(1000.0), Some("USD"), &[]),
        &make_fact(serde_json::json!(1010.0), Some("USD"), &[]),
        0.05,
        0.5,
        &empty_custom,
    );
    assert_eq!(rel_fail.outcome, ComparabilityOutcome::Contradiction);
}

#[test]
fn tier2_zero_config_json_ld_auto_hydration_catches_price_drift() {
    let tmp = tempdir().unwrap();
    let pub_dir = tmp.path().join("public");
    fs::create_dir_all(pub_dir.join("products/pro-plan")).unwrap();
    fs::create_dir_all(pub_dir.join("pricing")).unwrap();

    fs::write(
        pub_dir.join("products/pro-plan/index.html"),
        r#"<!doctype html><html lang="en"><head><title>Pro Plan</title><script type="application/ld+json">{"@context":"https://schema.org","@type":"Product","name":"Pro Plan","sku":"pro-plan","offers":{"@type":"Offer","price":"199","priceCurrency":"USD"}}</script></head><body><main><h1>Pro Plan</h1></main></body></html>"#,
    )
    .unwrap();

    fs::write(
        pub_dir.join("pricing/index.html"),
        r#"<!doctype html><html lang="en"><head><title>Pricing</title><script type="application/ld+json">{"@context":"https://schema.org","@type":"Product","name":"Pro Plan","sku":"pro-plan","offers":{"@type":"Offer","price":"249","priceCurrency":"USD"}}</script></head><body><main><h1>Pricing</h1></main></body></html>"#,
    )
    .unwrap();

    // ZERO declarative_facts config!
    let mut cfg = BeetleConfig::default();
    cfg.dir = Some(pub_dir.to_string_lossy().to_string());
    cfg.base_url = "https://saas.example.com".to_string();
    cfg.baseline_path = None;

    let res = run_beetle("fast", &cfg, &[]).unwrap();
    assert!(res.report.entities_indexed >= 1, "Expected zero-config JSON-LD entity indexing");
    assert!(res.report.facts_indexed >= 2, "Expected zero-config JSON-LD fact indexing");
    assert!(
        res.report
            .findings
            .iter()
            .any(|f| f.rule_id == "cross_route_fact_contradiction"),
        "Expected zero-config cross-route Product price contradiction"
    );
}

#[test]
fn tier2_broken_fragment_anchors_and_static_assets_and_sarif_canonical_desc() {
    let tmp = tempdir().unwrap();
    let pub_dir = tmp.path().join("public");
    fs::create_dir_all(pub_dir.join("docs/api/v1")).unwrap();

    fs::write(
        pub_dir.join("index.html"),
        r##"<!doctype html><html lang="en"><head><title>Home</title><link rel="stylesheet" href="/assets/missing.css"></head><body><main><h1 id="top">Home</h1><img src="/img/missing-logo.png" alt="Logo"><a href="#does-not-exist">Bad local anchor</a><a href="/docs/api/v1#bad-section">Bad cross anchor</a></main></body></html>"##,
    )
    .unwrap();

    fs::write(
        pub_dir.join("docs/api/v1/index.html"),
        r##"<!doctype html><html lang="en"><head><title>API v1</title></head><body><main><h1 id="overview">API v1</h1><a href="#overview">Valid anchor</a></main></body></html>"##,
    )
    .unwrap();

    let mut cfg = BeetleConfig::default();
    cfg.dir = Some(pub_dir.to_string_lossy().to_string());
    cfg.base_url = "https://docs.example.com".to_string();
    cfg.baseline_path = None;
    cfg.check_static_links = true;

    let res = run_beetle("fast", &cfg, &[]).unwrap();
    let rules: BTreeSet<&str> = res.report.findings.iter().map(|f| f.rule_id.as_str()).collect();
    assert!(rules.contains("broken_fragment_anchor"), "Expected broken_fragment_anchor");
    assert!(rules.contains("broken_static_asset"), "Expected broken_static_asset");

    // Verify deep template clustering preserves /docs/api/:slug (not lumped with /docs/:slug)
    assert!(
        res.graph.templates.contains_key("tmpl:docs/api/:slug"),
        "Expected depth-aware template id tmpl:docs/api/:slug, got {:?}",
        res.graph.templates.keys().collect::<Vec<_>>()
    );

    // Verify SARIF shortDescription uses canonical reusable rule description, not a page-specific title
    let sarif: serde_json::Value = serde_json::from_str(&format_sarif(&res.report)).unwrap();
    let sarif_rules = sarif["runs"][0]["tool"]["driver"]["rules"].as_array().unwrap();
    let anchor_rule = sarif_rules
        .iter()
        .find(|r| r["id"] == "broken_fragment_anchor")
        .unwrap();
    let desc = anchor_rule["shortDescription"]["text"].as_str().unwrap();
    assert!(
        !desc.contains("#does-not-exist") && desc.contains("Broken Links, Anchors & Static Assets"),
        "Expected reusable canonical SARIF rule description, got: {desc}"
    );
}

#[test]
fn tier2_true_six_state_baseline_resolved_and_reappeared() {
    let tmp = tempdir().unwrap();
    let pub_dir = tmp.path().join("public");
    fs::create_dir_all(&pub_dir).unwrap();
    let bl_path = tmp.path().join("beetle-baseline.json");

    let mut cfg = BeetleConfig::default();
    cfg.dir = Some(pub_dir.to_string_lossy().to_string());
    cfg.base_url = "https://base.example.com".to_string();
    cfg.baseline_path = None;

    // Step 1: Broken page (missing <title>) -> New -> Save baseline
    fs::write(
        pub_dir.join("index.html"),
        r#"<!doctype html><html lang="en"><head></head><body><main><h1>Hello</h1></main></body></html>"#,
    )
    .unwrap();
    let r1 = run_beetle("fast", &cfg, &[]).unwrap();
    assert!(r1.report.findings.iter().any(|f| f.rule_id == "missing_title" && f.status == FindingStatus::New));
    let bl1 = save_baseline(&bl_path, &r1.report.findings, None).unwrap();

    // Step 2: Fix <title> -> Diff shows Resolved -> Save baseline retains resolved_at
    fs::write(
        pub_dir.join("index.html"),
        r#"<!doctype html><html lang="en"><head><title>Fixed Title</title></head><body><main><h1>Hello</h1></main></body></html>"#,
    )
    .unwrap();
    cfg.baseline_path = Some(bl_path.to_string_lossy().to_string());
    let r2 = run_beetle("fast", &cfg, &[]).unwrap();
    assert!(
        r2.report.findings.iter().any(|f| f.rule_id == "missing_title" && f.status == FindingStatus::Resolved),
        "Expected missing_title to be marked Resolved"
    );
    assert_eq!(*r2.report.counts_by_status.get(&FindingStatus::Resolved).unwrap_or(&0), 1);
    save_baseline(&bl_path, &r2.report.findings, Some(&bl1)).unwrap();

    // Step 3: Re-introduce missing <title> -> Diff marks it Reappeared!
    fs::write(
        pub_dir.join("index.html"),
        r#"<!doctype html><html lang="en"><head></head><body><main><h1>Hello</h1></main></body></html>"#,
    )
    .unwrap();
    let r3 = run_beetle("fast", &cfg, &[]).unwrap();
    assert!(
        r3.report.findings.iter().any(|f| f.rule_id == "missing_title" && f.status == FindingStatus::Reappeared),
        "Expected missing_title to be marked Reappeared after returning"
    );
}

#[test]
fn tier2_mcp_stdio_protocol_tools_list_and_call() {
    let tmp = tempdir().unwrap();
    let pub_dir = tmp.path().join("public");
    fs::create_dir_all(&pub_dir).unwrap();
    fs::write(
        pub_dir.join("index.html"),
        r#"<!doctype html><html lang="en"><head><title>MCP Test</title><script type="application/ld+json">{"@context":"https://schema.org","@type":"Product","name":"Starter","sku":"starter","offers":{"@type":"Offer","price":"49","priceCurrency":"USD"}}</script></head><body><main><h1>Starter</h1></main></body></html>"#,
    )
    .unwrap();

    let init = handle_mcp_request(&serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize"})).unwrap();
    assert_eq!(init["result"]["serverInfo"]["name"], "beetle");

    let list = handle_mcp_request(&serde_json::json!({"jsonrpc":"2.0","id":2,"method":"tools/list"})).unwrap();
    let tools = list["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 5);

    let call = handle_mcp_request(&serde_json::json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "tools/call",
        "params": {
            "name": "beetle_graph",
            "arguments": { "dir": pub_dir.to_string_lossy() }
        }
    }))
    .unwrap();
    let text = call["result"]["content"][0]["text"].as_str().unwrap();
    let parsed: serde_json::Value = serde_json::from_str(text).unwrap();
    assert_eq!(parsed["entities"], 1);
    assert_eq!(parsed["facts"], 1);
}


#[test]
fn tier1_dns_pinning_and_external_csr_render_cmd() {
    // DNS-pinned SSRF guard returns a validated SocketAddr for localhost when allowed
    let (_u, pinned) = resolve_and_validate_url("http://localhost:8787/", true).unwrap();
    assert!(pinned.is_some(), "Expected pinned SocketAddr for localhost");
    assert!(resolve_and_validate_url("http://169.254.169.254/latest/meta-data/", false).is_err());

    // --render-cmd enforces SSRF guard before spawning external renderer
    assert!(
        render_with_external_cmd("cat", "http://169.254.169.254/latest/meta-data/", "https://example.com", false)
            .is_err()
    );

    // --render-cmd executes external renderer, returns SourceType::Browser payload
    let tmp = tempdir().unwrap();
    let script = tmp.path().join("mock-render.sh");
    fs::write(
        &script,
        "#!/bin/sh\necho '<!doctype html><html><head><title>Hydrated SPA</title></head><body><main><h1>Hydrated SPA</h1></main></body></html>'\n",
    )
    .unwrap();
    let cmd = format!("/bin/sh {}", script.display());
    let payload = render_with_external_cmd(&cmd, "http://127.0.0.1:8787/app", "http://127.0.0.1:8787", true).unwrap();
    assert_eq!(payload.source_type, SourceType::Browser);
    assert!(payload.html.contains("<h1>Hydrated SPA</h1>"));
    assert_eq!(payload.path, "/app");
}


#[test]
fn tier2_orphan_click_depth_meta_og_and_robots_sitemap_parity() {
    let tmp = tempdir().unwrap();
    let pub_dir = tmp.path().join("public");
    fs::create_dir_all(pub_dir.join("l1")).unwrap();
    fs::create_dir_all(pub_dir.join("l2")).unwrap();
    fs::create_dir_all(pub_dir.join("l3")).unwrap();
    fs::create_dir_all(pub_dir.join("l4")).unwrap();
    fs::create_dir_all(pub_dir.join("orphan")).unwrap();
    fs::create_dir_all(pub_dir.join("private")).unwrap();

    // Homepage -> /l1 -> /l2 -> /l3 -> /l4 (depth 4!); /orphan has zero incoming links!
    fs::write(
        pub_dir.join("index.html"),
        r#"<!doctype html><html lang="en"><head><title>Home — A Deliberately Overly Long Page Title That Exceeds Sixty Five Characters Easily</title><meta property="og:title" content="Home"><meta property="og:image" content="https://seo.example.com/og.png"></head><body><main><h1>Home</h1><a href="/l1">Level 1</a></main></body></html>"#,
    ).unwrap();
    fs::write(
        pub_dir.join("l1/index.html"),
        r#"<!doctype html><html lang="en"><head><title>L1</title><meta name="description" content="Level 1 page"><meta property="og:title" content="L1"><meta property="og:image" content="https://seo.example.com/og.png"></head><body><main><h1>L1</h1><a href="/l2">Level 2</a></main></body></html>"#,
    ).unwrap();
    fs::write(
        pub_dir.join("l2/index.html"),
        r#"<!doctype html><html lang="en"><head><title>L2</title><meta name="description" content="Level 2 page"><meta property="og:title" content="L2"><meta property="og:image" content="https://seo.example.com/og.png"></head><body><main><h1>L2</h1><a href="/l3">Level 3</a></main></body></html>"#,
    ).unwrap();
    fs::write(
        pub_dir.join("l3/index.html"),
        r#"<!doctype html><html lang="en"><head><title>L3</title><meta name="description" content="Level 3 page"><meta property="og:title" content="L3"><meta property="og:image" content="https://seo.example.com/og.png"></head><body><main><h1>L3</h1><a href="/l4">Level 4</a></main></body></html>"#,
    ).unwrap();
    fs::write(
        pub_dir.join("l4/index.html"),
        r#"<!doctype html><html lang="en"><head><title>L4</title><meta name="description" content="Level 4 page"></head><body><main><h1>L4</h1></main></body></html>"#,
    ).unwrap();
    fs::write(
        pub_dir.join("orphan/index.html"),
        r#"<!doctype html><html lang="en"><head><title>Orphan</title><meta name="description" content="Orphan page"></head><body><main><h1>Orphan</h1></main></body></html>"#,
    ).unwrap();
    fs::write(
        pub_dir.join("private/index.html"),
        r#"<!doctype html><html lang="en"><head><title>Private</title><meta name="description" content="Private page"></head><body><main><h1>Private</h1></main></body></html>"#,
    ).unwrap();

    fs::write(pub_dir.join("robots.txt"), "User-agent: *\nDisallow: /private\n").unwrap();
    fs::write(
        pub_dir.join("sitemap.xml"),
        r#"<?xml version="1.0"?><urlset><url><loc>https://seo.example.com/private</loc></url></urlset>"#,
    ).unwrap();

    let mut cfg = BeetleConfig::default();
    cfg.dir = Some(pub_dir.to_string_lossy().to_string());
    cfg.base_url = "https://seo.example.com".to_string();
    cfg.baseline_path = None;

    let res = run_beetle("fast", &cfg, &[]).unwrap();
    let rules: BTreeSet<&str> = res.report.findings.iter().map(|f| f.rule_id.as_str()).collect();
    for expected in [
        "orphan_route",
        "excessive_click_depth",
        "title_too_long",
        "missing_meta_description",
        "missing_open_graph",
        "robots_blocks_sitemap_url",
    ] {
        assert!(rules.contains(expected), "Missing expected SEO/topology rule: {expected} (found: {rules:?})");
    }
}


#[test]
fn tier1_robots_rfc9309_precedence_and_quoted_cmd_and_origin_derivation() {
    // RFC 9309: Disallow: / + Allow: /blog/ must NOT block /blog/post
    let rules = RobotsRules::parse(
        "User-agent: *\nDisallow: /\nAllow: /blog/\nDisallow: /*?sort=\nAllow: /exact$\n",
    );
    assert!(rules.blocked_by("/private").is_some());
    assert!(rules.blocked_by("/blog/hello").is_none());
    assert!(rules.blocked_by("/shop?sort=asc").is_some());
    assert!(rules.blocked_by("/exact").is_none());
    assert!(rules.blocked_by("/exact/sub").is_some());

    // Quoted paths in --render-cmd
    let args = split_command_args(r#"node "/Users/dev/my project/render.mjs" --headless"#);
    assert_eq!(args, vec!["node", "/Users/dev/my project/render.mjs", "--headless"]);

    // Auto-derive base_url origin for live --crawl
    assert_eq!(
        derive_origin_from_url("https://mysite.com/docs/intro?a=1"),
        Some("https://mysite.com".to_string())
    );
    assert_eq!(
        derive_origin_from_url("http://localhost:3000/pricing"),
        Some("http://localhost:3000".to_string())
    );
}

#[test]
fn tier2_json_ld_scopes_and_source_map_and_mcp_annotations_cache() {
    let tmp = tempdir().unwrap();
    let pub_dir = tmp.path().join("public");
    fs::create_dir_all(pub_dir.join("us/pro")).unwrap();
    fs::create_dir_all(pub_dir.join("ca/pro")).unwrap();

    // Same GTIN & currency (USD), but different areaServed (US vs CA) => NOT_COMPARABLE (zero false positives!)
    fs::write(
        pub_dir.join("us/pro/index.html"),
        r#"<!doctype html><html lang="en-US"><head><title>Pro US</title><meta name="description" content="US"><script type="application/ld+json">{"@context":"https://schema.org","@type":"Product","name":"Pro Plan","gtin13":"0012345678905","offers":{"@type":"Offer","price":"99","priceCurrency":"USD","areaServed":"US","priceValidUntil":"2026-12-31"}}</script></head><body><main><h1>Pro US</h1></main></body></html>"#,
    ).unwrap();
    fs::write(
        pub_dir.join("ca/pro/index.html"),
        r#"<!doctype html><html lang="en-CA"><head><title>Pro CA</title><meta name="description" content="CA"><script type="application/ld+json">{"@context":"https://schema.org","@type":"Product","name":"Pro Plan","gtin13":"0012345678905","offers":{"@type":"Offer","price":"129","priceCurrency":"USD","areaServed":"CA","priceValidUntil":"2026-12-31"}}</script></head><body><main><h1>Pro CA</h1></main></body></html>"#,
    ).unwrap();

    let mut cfg = BeetleConfig::default();
    cfg.dir = Some(pub_dir.to_string_lossy().to_string());
    cfg.base_url = "https://global.example.com".to_string();
    cfg.baseline_path = None;
    cfg.source_map
        .insert("tmpl:us/:slug".to_string(), "src/app/[region]/[plan]/page.tsx".to_string());

    let res = run_beetle("fast", &cfg, &[]).unwrap();
    assert!(
        !res.report
            .findings
            .iter()
            .any(|f| f.rule_id == "cross_route_fact_contradiction"),
        "Scoped US vs CA offers must not trigger a false contradiction"
    );

    // Verify source_template appears in --agent manifest
    let agent: serde_json::Value =
        serde_json::from_str(&format_agent_manifest_with_source_map(&res.report, &cfg.source_map))
            .unwrap();
    let clusters = agent["root_cause_clusters"].as_array().unwrap();
    assert!(
        clusters
            .iter()
            .any(|c| c["source_template"] == "src/app/[region]/[plan]/page.tsx"),
        "Expected source_template in agent manifest clusters: {clusters:?}"
    );

    // Verify MCP tools/list has readOnlyHint: true and McpSessionCache serves consecutive calls
    let mut cache = McpSessionCache::new();
    let list = handle_mcp_request_with_cache(
        &serde_json::json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
        &mut cache,
    )
    .unwrap();
    for tool in list["result"]["tools"].as_array().unwrap() {
        assert_eq!(tool["annotations"]["readOnlyHint"], true);
    }

    let gate_call = handle_mcp_request_with_cache(
        &serde_json::json!({
            "jsonrpc":"2.0","id":2,"method":"tools/call",
            "params":{"name":"beetle_gate","arguments":{"dir": pub_dir.to_string_lossy()}}
        }),
        &mut cache,
    )
    .unwrap();
    assert!(gate_call["result"]["isError"].is_null());

    // Second call (beetle_graph) hits session cache without re-scanning
    let graph_call = handle_mcp_request_with_cache(
        &serde_json::json!({
            "jsonrpc":"2.0","id":3,"method":"tools/call",
            "params":{"name":"beetle_graph","arguments":{"dir": pub_dir.to_string_lossy()}}
        }),
        &mut cache,
    )
    .unwrap();
    let g_json: serde_json::Value =
        serde_json::from_str(graph_call["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(g_json["entities"], 1);
}


#[test]
fn tier2_llms_txt_parity_json_feed_drift_and_junit_xml() {
    let tmp = tempdir().unwrap();
    let pub_dir = tmp.path().join("public");
    fs::create_dir_all(pub_dir.join("products/pro-plan")).unwrap();
    fs::create_dir_all(pub_dir.join("draft")).unwrap();
    fs::create_dir_all(pub_dir.join("data")).unwrap();

    // HTML Product page says $199 USD
    fs::write(
        pub_dir.join("products/pro-plan/index.html"),
        r#"<!doctype html><html lang="en"><head><title>Pro Plan</title><meta name="description" content="Pro Plan"><script type="application/ld+json">{"@context":"https://schema.org","@type":"Product","@id":"pro-plan","name":"Pro Plan","offers":{"@type":"Offer","price":"199","priceCurrency":"USD"}}</script></head><body><main><h1>Pro Plan</h1></main></body></html>"#,
    ).unwrap();

    // Noindex draft page linked from llms.txt
    fs::write(
        pub_dir.join("draft/index.html"),
        r#"<!doctype html><html lang="en"><head><title>Draft</title><meta name="robots" content="noindex, nofollow"></head><body><main><h1>Draft</h1></main></body></html>"#,
    ).unwrap();

    // Static JSON feed says $249 USD (HTML <-> JSON drift!)
    fs::write(
        pub_dir.join("data/products.json"),
        r#"{"products":[{"sku":"pro-plan","price":249}]}"#,
    ).unwrap();

    // Malformed llms.txt (missing `# Title`) linking to a broken route + a noindex route
    fs::write(
        pub_dir.join("llms.txt"),
        "Acme Docs\n- [Pro Plan](https://acme.example.com/products/pro-plan)\n- [Broken](https://acme.example.com/missing-page)\n- [Draft](https://acme.example.com/draft)\n",
    ).unwrap();

    let mut cfg = BeetleConfig::default();
    cfg.dir = Some(pub_dir.to_string_lossy().to_string());
    cfg.base_url = "https://acme.example.com".to_string();
    cfg.baseline_path = None;
    cfg.json_feeds = vec![JsonFeedRule {
        path: "data/products.json".to_string(),
        items_key: Some("products".to_string()),
        entity_type: "product".to_string(),
        id_field: "sku".to_string(),
        predicate: "price".to_string(),
        value_field: "price".to_string(),
        datatype: "currency".to_string(),
        unit: Some("USD".to_string()),
        scope: BTreeMap::new(),
    }];

    let res = run_beetle("fast", &cfg, &[]).unwrap();
    let rules: BTreeSet<&str> = res.report.findings.iter().map(|f| f.rule_id.as_str()).collect();
    for expected in [
        "cross_route_fact_contradiction",
        "llms_txt_malformed",
        "llms_txt_broken_link",
        "llms_txt_noindex_link",
    ] {
        assert!(rules.contains(expected), "Missing expected rule: {expected} (found: {rules:?})");
    }

    // Verify JUnit XML output
    let junit = format_junit(&res.report);
    assert!(junit.starts_with(r#"<?xml version="1.0" encoding="UTF-8"?>"#));
    assert!(junit.contains("<testsuites"));
    assert!(junit.contains(r#"classname="beetle.cross_route_fact_contradiction""#));
    assert!(junit.contains("<failure type=\"P0\""));
}


#[test]
fn tier2_p0_utf8_truncation_script_stripping_ignore_rules_and_unit_outer_key() {
    // 1. Documented [unit_conversions.KG] without repeating KG=1.0 + built-in %/PCT
    let mut custom = BTreeMap::new();
    let mut kg_map = BTreeMap::new();
    kg_map.insert("G".to_string(), 0.001);
    custom.insert("KG".to_string(), kg_map);
    assert_eq!(
        compare_facts_with_config(
            &make_fact(serde_json::json!(2.0), Some("KG"), &[]),
            &make_fact(serde_json::json!(2000.0), Some("G"), &[]),
            0.05,
            0.0,
            &custom,
        )
        .outcome,
        ComparabilityOutcome::Consistent
    );
    assert_eq!(
        compare_facts_with_config(
            &make_fact(serde_json::json!(15.5), Some("%"), &[]),
            &make_fact(serde_json::json!(15.5), Some("PCT"), &[]),
            0.05,
            0.0,
            &BTreeMap::new(),
        )
        .outcome,
        ComparabilityOutcome::Consistent
    );

    // 2. RFC 9309 trailing *$ and Crawl-delay group separation
    let robots = RobotsRules::parse(
        "User-agent: *\nCrawl-delay: 5\nUser-agent: BadBot\nDisallow: /\nUser-agent: *\nDisallow: /admin/*$\n",
    );
    assert!(robots.blocked_by("/public").is_none());
    assert!(robots.blocked_by("/admin/foo").is_some());

    // 3. Multi-byte UTF-8 duplicate <h1>/<title> > 60 bytes + <script> hydration payload + ignore_rules
    let tmp = tempdir().unwrap();
    let pub_dir = tmp.path().join("public");
    fs::create_dir_all(pub_dir.join("a")).unwrap();
    fs::create_dir_all(pub_dir.join("b")).unwrap();
    let long_utf8 = "Pricing Guide — Compare Annual Enterprise Plans in ₹ & € Across Regions Today";
    let html = format!(
        r#"<!doctype html><html lang="en"><head><title>{long_utf8}</title><meta name="description" content="Desc"><script>window.__RSC__={{"html":"<div style=\"color:red\">{{placeholder}}</div>"}};</script></head><body><main><h1>{long_utf8}</h1></main></body></html>"#
    );
    fs::write(pub_dir.join("a/index.html"), &html).unwrap();
    fs::write(pub_dir.join("b/index.html"), &html).unwrap();

    let mut cfg = BeetleConfig::default();
    cfg.dir = Some(pub_dir.to_string_lossy().to_string());
    cfg.base_url = "https://utf8.example.com".to_string();
    cfg.baseline_path = None;
    cfg.gate.ignore_rules = vec!["duplicate_h1".to_string()];

    let res = run_beetle("fast", &cfg, &[]).unwrap();
    // Script payload must NOT trigger template_artifact_leak
    assert!(!res.report.findings.iter().any(|f| f.rule_id == "template_artifact_leak"));
    // Ignored duplicate_h1 must be suppressed and omitted from JUnit failures
    let junit = format_junit(&res.report);
    assert!(!junit.contains("beetle.duplicate_h1"));
    assert!(junit.contains("beetle.duplicate_title"));
}

#[test]
fn tier2_thin_content_heuristic_catches_sparse_shell_and_skips_rich_page() {
    let tmp = tempdir().unwrap();
    let pub_dir = tmp.path().join("public");
    fs::create_dir_all(pub_dir.join("sparse")).unwrap();
    fs::write(pub_dir.join("og.png"), b"png").unwrap();
    fs::create_dir_all(pub_dir.join("rich")).unwrap();

    // Heavy DOM skeleton (>15 elements) with only 4 visible words -> must trigger thin_content_page
    fs::write(
        pub_dir.join("sparse/index.html"),
        r#"<!doctype html><html lang="en"><head><title>Sparse Page</title></head><body>
        <header><nav><a href="/">Home</a></nav></header>
        <main><h1>Loading...</h1><div><div><div><span></span><span></span><span></span></div></div></div>
        <section><article><div><div><div></div></div></div></article></section></main>
        <footer><p>Corp</p></footer></body></html>"#,
    )
    .unwrap();

    // Rich content page (>25 words) -> must NOT trigger thin_content_page
    fs::write(
        pub_dir.join("rich/index.html"),
        r#"<!doctype html><html lang="en"><head><title>Rich Page</title></head><body>
        <main><h1>Complete Product Guide</h1>
        <p>Beetle analyzes entire static and live websites as a deterministic SiteGraph so engineering teams catch factual contradictions, broken assets, layout shifts, and responsive defects before shipping to production users worldwide.</p>
        </main></body></html>"#,
    )
    .unwrap();

    let mut cfg = BeetleConfig::default();
    cfg.dir = Some(pub_dir.to_string_lossy().to_string());
    cfg.base_url = "https://thin.example.com".to_string();
    cfg.baseline_path = None;

    let res = run_beetle("fast", &cfg, &[]).unwrap();
    assert!(res.report.findings.iter().any(|f| f.rule_id == "thin_content_page" && f.affected_routes.contains(&"/sparse".to_string())));
    assert!(!res.report.findings.iter().any(|f| f.rule_id == "thin_content_page" && f.affected_routes.contains(&"/rich".to_string())));
}

#[test]
fn tier2_differential_sitegraph_oracle_dir_snapshot_and_mcp_diff() {
    let tmp = tempdir().unwrap();
    let v1 = tmp.path().join("v1");
    let v2 = tmp.path().join("v2");
    fs::create_dir_all(v1.join("pricing")).unwrap();
    fs::create_dir_all(v1.join("about")).unwrap();
    fs::create_dir_all(v2.join("pricing")).unwrap();

    // v1 (reference): / , /pricing ($99), /about
    fs::write(
        v1.join("index.html"),
        r#"<!doctype html><html><head><title>Home</title><link rel="canonical" href="https://acme.test/"></head><body><main><h1>Acme Home</h1><a href="/pricing">Pricing</a><a href="/about">About</a></main></body></html>"#,
    ).unwrap();
    fs::write(
        v1.join("pricing/index.html"),
        r#"<!doctype html><html><head><title>Pricing</title><link rel="canonical" href="https://acme.test/pricing"><script type="application/ld+json">{"@context":"https://schema.org","@type":"Product","@id":"https://acme.test/#pro","name":"Pro Plan","offers":{"@type":"Offer","price":99,"priceCurrency":"USD"}}</script></head><body><main><h1>Pro Plan</h1></main></body></html>"#,
    ).unwrap();
    fs::write(
        v1.join("about/index.html"),
        r#"<!doctype html><html><head><title>About</title></head><body><main><h1>About Acme</h1></main></body></html>"#,
    ).unwrap();

    // v2 (candidate):
    // - /about DROPPED
    // - / flipped to noindex + lost <h1> + canonical changed
    // - /pricing Pro Plan price mutated 99 -> 0 (P0!)
    fs::write(
        v2.join("index.html"),
        r#"<!doctype html><html><head><title>Home</title><meta name="robots" content="noindex"><link rel="canonical" href="https://acme.test/home-v2"></head><body><main><p>No heading</p><a href="/pricing">Pricing</a></main></body></html>"#,
    ).unwrap();
    fs::write(
        v2.join("pricing/index.html"),
        r#"<!doctype html><html><head><title>Pricing</title><link rel="canonical" href="https://acme.test/pricing"><script type="application/ld+json">{"@context":"https://schema.org","@type":"Product","@id":"https://acme.test/#pro","name":"Pro Plan","offers":{"@type":"Offer","price":0,"priceCurrency":"USD"}}</script></head><body><main><h1>Pro Plan</h1></main></body></html>"#,
    ).unwrap();

    let mut cfg = BeetleConfig::default();
    cfg.base_url = "https://acme.test".to_string();
    cfg.baseline_path = None;

    // 1. Direct dir-vs-dir differential oracle
    let diff_dir = run_beetle_diff(
        &v1.to_string_lossy(),
        &v2.to_string_lossy(),
        &cfg,
        &beetle_site::LiveOptions::default(),
    )
    .unwrap();
    assert!(!diff_dir.report.passed);
    assert_eq!(diff_dir.summary.dropped_routes, vec!["/about".to_string()]);
    assert_eq!(diff_dir.summary.mutated_facts, 1);

    let rules: BTreeSet<&str> = diff_dir.report.findings.iter().map(|f| f.rule_id.as_str()).collect();
    assert!(rules.contains("diff_dropped_route"));
    assert!(rules.contains("diff_noindex_added"));
    assert!(rules.contains("diff_canonical_changed"));
    assert!(rules.contains("diff_heading_or_title_lost"));
    assert!(rules.contains("diff_fact_value_mutated"));

    // 2. Saved sitegraph.json snapshot vs candidate dir
    cfg.dir = Some(v1.to_string_lossy().to_string());
    let v1_run = run_beetle("fast", &cfg, &[]).unwrap();
    let snap_path = tmp.path().join("sitegraph.json");
    fs::write(&snap_path, serde_json::to_string_pretty(&v1_run.graph).unwrap()).unwrap();

    let diff_snap = run_beetle_diff(
        &snap_path.to_string_lossy(),
        &v2.to_string_lossy(),
        &cfg,
        &beetle_site::LiveOptions::default(),
    )
    .unwrap();
    assert_eq!(diff_snap.summary.dropped_routes, vec!["/about".to_string()]);
    assert_eq!(diff_snap.summary.mutated_facts, 1);

    // 3. MCP beetle_diff tool
    let mcp_resp = handle_mcp_request(&serde_json::json!({
        "jsonrpc": "2.0",
        "id": 42,
        "method": "tools/call",
        "params": {
            "name": "beetle_diff",
            "arguments": {
                "reference": snap_path.to_string_lossy(),
                "candidate": v2.to_string_lossy()
            }
        }
    }))
    .unwrap();
    let text = mcp_resp["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("diff_dropped_route"));
    assert!(text.contains("diff_fact_value_mutated"));
}

#[test]
fn tier2_declarative_site_invariants_and_non_suppressible_guard() {
    let tmp = tempdir().unwrap();
    let pub_dir = tmp.path().join("public");
    fs::create_dir_all(pub_dir.join("products/a")).unwrap();
    fs::write(
        pub_dir.join("index.html"),
        r#"<!doctype html><html><head><title>Store</title><meta name="robots" content="noindex"></head><body><main><h1>Store</h1></main></body></html>"#,
    ).unwrap();
    fs::write(
        pub_dir.join("products/a/index.html"),
        r#"<!doctype html><html><head><title>Item A</title><script type="application/ld+json">{"@context":"https://schema.org","@type":"Product","@id":"https://s.test/#a","name":"Item A","offers":{"@type":"Offer","price":0,"priceCurrency":"USD"}}</script></head><body><main><h1>Item A</h1></main></body></html>"#,
    ).unwrap();

    let mut cfg = BeetleConfig::default();
    cfg.dir = Some(pub_dir.to_string_lossy().to_string());
    cfg.base_url = "https://s.test".to_string();
    cfg.baseline_path = Some(tmp.path().join("beetle-baseline.json").to_string_lossy().to_string());
    cfg.invariants = vec![
        InvariantRule {
            name: "min-products".to_string(),
            kind: "min_routes".to_string(),
            route_prefix: Some("/products/".to_string()),
            route: None,
            min: Some(5),
            max: None,
            schema_type: None,
            entity_type: None,
            predicate: None,
            severity: beetle_site::ir::Severity::P0,
        },
        InvariantRule {
            name: "must-have-pricing".to_string(),
            kind: "require_route".to_string(),
            route_prefix: None,
            route: Some("/pricing".to_string()),
            min: None,
            max: None,
            schema_type: None,
            entity_type: None,
            predicate: None,
            severity: beetle_site::ir::Severity::P0,
        },
        InvariantRule {
            name: "no-zero-prices".to_string(),
            kind: "forbid_zero_values".to_string(),
            route_prefix: None,
            route: None,
            min: None,
            max: None,
            schema_type: None,
            entity_type: Some("product".to_string()),
            predicate: Some("price".to_string()),
            severity: beetle_site::ir::Severity::P0,
        },
        InvariantRule {
            name: "home-indexable".to_string(),
            kind: "forbid_noindex_on".to_string(),
            route_prefix: None,
            route: Some("/".to_string()),
            min: None,
            max: None,
            schema_type: None,
            entity_type: None,
            predicate: None,
            severity: beetle_site::ir::Severity::P0,
        },
    ];

    let r1 = run_beetle("fast", &cfg, &[]).unwrap();
    let rules: BTreeSet<&str> = r1.report.findings.iter().map(|f| f.rule_id.as_str()).collect();
    assert!(rules.contains("invariant_min_routes"));
    assert!(rules.contains("invariant_require_route"));
    assert!(rules.contains("invariant_forbid_zero_value"));
    assert!(rules.contains("invariant_forbid_noindex"));
    assert!(!r1.report.passed);

    // Anti-cheating guard: save baseline, manually mark all invariant entries as suppressed=true,
    // AND add them to gate.ignore_rules — Beetle must STILL fail and refuse suppression!
    let bp = tmp.path().join("beetle-baseline.json");
    let growth = compute_baseline_growth(&r1.report.findings, None);
    assert!(growth.added_entries >= 4);
    let mut saved = save_baseline(&bp, &r1.report.findings, None).unwrap();
    for entry in saved.entries.values_mut() {
        entry.suppressed = true;
    }
    fs::write(&bp, serde_json::to_string_pretty(&saved).unwrap()).unwrap();

    cfg.gate.ignore_rules.push("invariant_forbid_zero_value".to_string());
    let r2 = run_beetle("fast", &cfg, &[]).unwrap();
    assert!(!r2.report.passed);
    assert!(r2
        .report
        .failure_reasons
        .iter()
        .any(|m| m.contains("Anti-cheating guard")));
}

#[test]
fn tier2_mechanical_vs_judgment_split_and_mechanical_only_gate() {
    let tmp = tempdir().unwrap();
    let pub_dir = tmp.path().join("public");
    fs::create_dir_all(pub_dir.join("sparse")).unwrap();
    fs::write(pub_dir.join("og.png"), b"png").unwrap();
    // Clean homepage + a sparse shell page that triggers Heuristic `thin_content_page` (P1)
    // but zero Deterministic P0/P1 failures.
    fs::write(
        pub_dir.join("index.html"),
        r#"<!doctype html><html lang="en"><head><title>Clean Home Page Title</title><meta name="description" content="A clean well-structured homepage for testing mechanical vs judgment split."><meta property="og:title" content="Clean Home"><meta property="og:image" content="https://m.test/og.png"></head><body><main><h1>Clean Home</h1><p>This homepage has plenty of real prose so it is not flagged as thin content and links cleanly to the sparse route below for verification.</p><a href="/sparse">Sparse</a></main></body></html>"#,
    ).unwrap();
    fs::write(
        pub_dir.join("sparse/index.html"),
        r#"<!doctype html><html lang="en"><head><title>Sparse Page</title><meta name="description" content="Sparse page description for test."><meta property="og:title" content="Sparse"><meta property="og:image" content="https://m.test/og.png"></head><body><main><h1>Loading...</h1><div><div><div><span></span><span></span><span></span></div></div></div><section><article><div><div><div></div></div></div></article></section><a href="/">Home</a></main></body></html>"#,
    ).unwrap();

    let mut cfg = BeetleConfig::default();
    cfg.dir = Some(pub_dir.to_string_lossy().to_string());
    cfg.base_url = "https://m.test".to_string();
    cfg.baseline_path = None;
    cfg.gate.fail_on = vec![
        beetle_site::ir::Severity::P0,
        beetle_site::ir::Severity::P1,
        beetle_site::ir::Severity::P2,
    ];
    cfg.gate.mechanical_only = false;

    // Without mechanical_only: P2 heuristic thin_content_page fails the gate
    let r_strict = run_beetle("fast", &cfg, &[]).unwrap();
    assert!(!r_strict.report.passed);
    let md = format_markdown(&r_strict.report);
    assert!(md.contains("Verification Split:"));
    assert!(md.contains("Judgment & Heuristic Warnings — Human Review"));

    let manifest = format_agent_manifest(&r_strict.report);
    assert!(manifest.contains("\"judgment_count\""));
    assert!(manifest.contains("\"detection_method\""));

    // With mechanical_only = true: heuristic P1 warning is still reported, but gate PASSES!
    cfg.gate.mechanical_only = true;
    let r_mech = run_beetle("fast", &cfg, &[]).unwrap();
    assert!(r_mech.report.passed);
    assert!(*r_mech.report.counts_by_method.get("heuristic").unwrap_or(&0) >= 1);
}

#[test]
fn tier2_ssr_table_duplicate_rows_and_phrase_detectors() {
    let tmp = tempdir().unwrap();
    let pub_dir = tmp.path().join("public");
    fs::create_dir_all(pub_dir.join("p")).unwrap();
    fs::write(
        pub_dir.join("index.html"),
        r#"<!doctype html><html lang="en"><head><title>Home</title><meta name="description" content="Home page"><meta property="og:title" content="Home"><meta property="og:image" content="https://s.test/og.png"></head><body><main><h1>Home</h1><p>Welcome to the site directory with real prose and links.</p><a href="/p">Player</a></main></body></html>"#,
    ).unwrap();
    fs::write(pub_dir.join("og.png"), b"png").unwrap();
    fs::write(
        pub_dir.join("p/index.html"),
        r#"<!doctype html><html lang="en"><head><title>Profile</title><meta name="description" content="Profile page"><meta property="og:title" content="Profile"><meta property="og:image" content="https://s.test/missing-og.png"></head><body><main><h1>Profile</h1><p>Updated at central hub hub and published 1 posts.</p><table><thead><tr><th>Plan</th><th>Seats</th><th>Calls</th><th>Total</th></tr></thead><tbody></tbody></table><table><thead><tr><th>Plan</th><th>Seats</th><th>Calls</th><th>Total</th></tr></thead><tbody><tr><td>Pro</td><td>90</td><td>144</td><td>4876</td></tr><tr><td>Team</td><td>90</td><td>144</td><td>4876</td></tr></tbody></table><a href="/">Home</a></main></body></html>"#,
    ).unwrap();

    let mut cfg = BeetleConfig::default();
    cfg.dir = Some(pub_dir.to_string_lossy().to_string());
    cfg.base_url = "https://s.test".to_string();
    cfg.baseline_path = None;
    let res = run_beetle("fast", &cfg, &[]).unwrap();
    let ids: Vec<&str> = res.report.findings.iter().map(|f| f.rule_id.as_str()).collect();
    assert!(ids.contains(&"empty_ssr_table"), "expected empty_ssr_table in {ids:?}");
    assert!(ids.contains(&"duplicate_table_rows"), "expected duplicate_table_rows in {ids:?}");
    assert!(ids.contains(&"duplicate_word_phrase"), "expected duplicate_word_phrase in {ids:?}");
    assert!(ids.contains(&"grammar_plural_bug"), "expected grammar_plural_bug in {ids:?}");
    assert!(ids.contains(&"broken_static_asset"), "expected broken_static_asset for missing og:image in {ids:?}");
}

#[test]
fn tier2_llm_breadcrumb_detectors_placeholder_href_and_copy() {
    let tmp = tempdir().unwrap();
    let pub_dir = tmp.path().join("public");
    fs::create_dir_all(pub_dir.join("clean")).unwrap();

    // Dirty page with classic LLM design breadcrumbs: href="#", javascript:void(0), localhost link, Lorem ipsum, TODO:
    fs::write(
        pub_dir.join("index.html"),
        r##"<!doctype html><html lang="en"><head><title>Landing</title></head><body><main>
        <h1>Launch Faster</h1>
        <p>Lorem ipsum dolor sit amet — TODO: replace hero copy before launch. Contact hello@example.com.</p>
        <a href="#">Learn More</a>
        <a href="javascript:void(0)">Sign Up</a>
        <a href="http://localhost:3000/dashboard">Dashboard</a>
        <a href="/clean">Clean Page</a>
        </main></body></html>"##,
    ).unwrap();

    // Clean page with real links & real copy
    fs::write(
        pub_dir.join("clean/index.html"),
        r#"<!doctype html><html lang="en"><head><title>Clean</title></head><body><main>
        <h1>Production Ready</h1>
        <p>Every link and paragraph on this page is finalized for production users.</p>
        <a href="/">Home</a>
        </main></body></html>"#,
    ).unwrap();

    let cfg = BeetleConfig {
        dir: Some(pub_dir.to_string_lossy().to_string()),
        base_url: "https://prod.site".to_string(),
        baseline_path: None,
        ..Default::default()
    };

    let res = run_beetle("fast", &cfg, &[]).unwrap();
    assert!(res.report.findings.iter().any(|f| {
        f.rule_id == "placeholder_href_leak" && f.affected_routes.contains(&"/".to_string())
    }));
    assert!(res.report.findings.iter().any(|f| {
        f.rule_id == "placeholder_content_leak" && f.affected_routes.contains(&"/".to_string())
    }));
    assert!(!res.report.findings.iter().any(|f| {
        (f.rule_id == "placeholder_href_leak" || f.rule_id == "placeholder_content_leak")
            && f.affected_routes.contains(&"/clean".to_string())
    }));
}

#[test]
fn product_critic_gsc_self_canonical_dupes_relative_canonical_and_relative_links() {
    let tmp = tempdir().unwrap();
    let pub_dir = tmp.path().join("public");
    fs::create_dir_all(pub_dir.join("alias-a")).unwrap();
    fs::create_dir_all(pub_dir.join("alias-b")).unwrap();
    fs::create_dir_all(pub_dir.join("alt-page")).unwrap();
    fs::create_dir_all(pub_dir.join("blog/post-1")).unwrap();
    fs::create_dir_all(pub_dir.join("blog/post-1/sub")).unwrap();

    // 45+ words of identical body text on two routes with DISTINCT self-referencing canonicals
    let shared_body = "<main><h1>Cricket Valuation Model</h1><p>This comprehensive guide explains how modern cricket analytics models player valuation using ball by ball expected runs, dismissal probability, venue baselines, phase leverage, recency decay, empirical Bayes shrinkage, and franchise auction clearing dynamics across global T20 leagues worldwide for scouts and analysts.</p></main>";
    fs::write(
        pub_dir.join("alias-a/index.html"),
        format!(r#"<!doctype html><html><head><title>Alias A</title><link rel="canonical" href="https://site.test/alias-a"></head><body>{shared_body}</body></html>"#),
    ).unwrap();
    fs::write(
        pub_dir.join("alias-b/index.html"),
        format!(r#"<!doctype html><html><head><title>Alias B</title><link rel="canonical" href="/alias-b"></head><body>{shared_body}</body></html>"#),
    ).unwrap();

    // Route with RELATIVE non-canonical pointing to /alias-a, linked from /
    fs::write(
        pub_dir.join("alt-page/index.html"),
        r#"<!doctype html><html><head><title>Alt Page</title><link rel="canonical" href="/alias-a"></head><body><main><h1>Alt</h1></main></body></html>"#,
    ).unwrap();
    fs::write(
        pub_dir.join("index.html"),
        r#"<!doctype html><html><head><title>Home</title></head><body><main><h1>Home</h1><a href="/alt-page">Alt</a></main></body></html>"#,
    ).unwrap();

    // Relative link `sub` from /blog/post-1/ must resolve to /blog/post-1/sub (not /sub)
    fs::write(
        pub_dir.join("blog/post-1/index.html"),
        r#"<!doctype html><html><head><title>Post 1</title></head><body><main><h1>Post 1</h1><a href="sub">Sub</a></main></body></html>"#,
    ).unwrap();
    fs::write(
        pub_dir.join("blog/post-1/sub/index.html"),
        r#"<!doctype html><html><head><title>Sub</title></head><body><main><h1>Sub</h1></main></body></html>"#,
    ).unwrap();

    let cfg = BeetleConfig {
        dir: Some(pub_dir.to_string_lossy().to_string()),
        base_url: "https://site.test".to_string(),
        baseline_path: None,
        ..Default::default()
    };
    let res = run_beetle("fast", &cfg, &[]).unwrap();
    let rules: BTreeSet<&str> = res.report.findings.iter().map(|f| f.rule_id.as_str()).collect();
    assert!(
        rules.contains("duplicate_content_competing_canonical"),
        "Expected duplicate_content_competing_canonical on distinct self-canonicals, got: {rules:?}"
    );
    assert!(
        rules.contains("internal_link_points_to_non_canonical"),
        "Expected internal_link_points_to_non_canonical on relative canonical, got: {rules:?}"
    );
    let sub_route = res.graph.routes.values().find(|r| r.path == "/blog/post-1/sub").unwrap();
    assert!(
        !sub_route.incoming_links.is_empty(),
        "Expected relative link `sub` on /blog/post-1/ to populate incoming_links on /blog/post-1/sub"
    );
}

#[test]
fn product_critic_diff_template_signature_and_mechanical_only_gate() {
    let tmp = tempdir().unwrap();
    let v1 = tmp.path().join("v1");
    let v2 = tmp.path().join("v2");
    fs::create_dir_all(&v1).unwrap();
    fs::create_dir_all(&v2).unwrap();

    // v1 has <header><main><h1>...</h1></main><footer></footer>
    fs::write(
        v1.join("index.html"),
        r#"<!doctype html><html><head><title>Home</title></head><body><header><nav><a href="/">Home</a></nav></header><main><h1>Home</h1></main><footer><p>Foot</p></footer></body></html>"#,
    ).unwrap();
    // v2 changes DOM skeleton drastically on same path `/` + adds heuristic copy typo ("82th")
    fs::write(
        v2.join("index.html"),
        r#"<!doctype html><html><head><title>Home</title></head><body><section><article><div><h1>Home</h1><p>Ranked 82th overall.</p></div></article></section></body></html>"#,
    ).unwrap();

    let mut cfg = BeetleConfig::default();
    cfg.base_url = "https://diff.test".to_string();
    cfg.baseline_path = None;
    let diff = run_beetle_diff(
        &v1.to_string_lossy(),
        &v2.to_string_lossy(),
        &cfg,
        &beetle_site::LiveOptions::default(),
    )
    .unwrap();
    assert!(
        diff.report.findings.iter().any(|f| f.rule_id == "diff_template_changed"),
        "Expected diff_template_changed on DOM skeleton change"
    );

    // Mechanical-only gate must mark broken_english_ordinal as Heuristic (not Deterministic)
    cfg.dir = Some(v2.to_string_lossy().to_string());
    cfg.gate.mechanical_only = true;
    let run = run_beetle("fast", &cfg, &[]).unwrap();
    let ord = run.report.findings.iter().find(|f| f.rule_id == "broken_english_ordinal").unwrap();
    assert_eq!(
        ord.detection_method,
        beetle_site::ir::DetectionMethod::Heuristic,
        "rules.rs default_method must classify broken_english_ordinal as Heuristic"
    );
}

#[test]
fn product_critic_json_ld_sku_precedence_multi_offer_and_llm_format() {
    let tmp = tempdir().unwrap();
    let pub_dir = tmp.path().join("public");
    fs::create_dir_all(pub_dir.join("p1")).unwrap();
    fs::create_dir_all(pub_dir.join("p2")).unwrap();

    // Two pages with DIFFERENT @id URIs but SAME sku ("SKU-PRO") and contradicting prices (99 vs 149)
    // Plus second offer in array (EUR 89)
    fs::write(
        pub_dir.join("p1/index.html"),
        r#"<!doctype html><html><head><title>P1</title><script type="application/ld+json">{"@context":"https://schema.org","@type":"Product","@id":"https://shop.test/p1#prod","sku":"SKU-PRO","name":"Pro","offers":[{"@type":"Offer","price":99,"priceCurrency":"USD","areaServed":"US"},{"@type":"Offer","price":89,"priceCurrency":"EUR","areaServed":"DE"}]}</script></head><body><main><h1>P1</h1></main></body></html>"#,
    ).unwrap();
    fs::write(
        pub_dir.join("p2/index.html"),
        r#"<!doctype html><html><head><title>P2</title><script type="application/ld+json">{"@context":"https://schema.org","@type":"Product","@id":"https://shop.test/p2#prod","sku":"SKU-PRO","name":"Pro","offers":{"@type":"Offer","price":149,"priceCurrency":"USD","areaServed":"US"}}</script></head><body><main><h1>P2</h1></main></body></html>"#,
    ).unwrap();

    let cfg = BeetleConfig {
        dir: Some(pub_dir.to_string_lossy().to_string()),
        base_url: "https://shop.test".to_string(),
        baseline_path: None,
        ..Default::default()
    };
    let res = run_beetle("fast", &cfg, &[]).unwrap();
    assert!(
        res.report.findings.iter().any(|f| f.rule_id == "cross_route_fact_contradiction"),
        "SKU must take precedence over @id so cross-route price drift is caught"
    );
    // Multi-offer array must index the second (EUR) offer too
    assert!(
        res.graph.facts.values().any(|f| f.unit.as_deref() == Some("EUR")),
        "All offers in JSON-LD offers array must be indexed"
    );

    // Compact --format llm output
    let llm_out = beetle_site::reporters::format_llm(&res.report, &cfg.source_map);
    assert!(llm_out.starts_with("BEETLE status=FAIL"));
    assert!(llm_out.contains("[P0] cross_route_fact_contradiction"));
}

#[test]
fn product_critic_live_http_x_robots_tag_and_cli_binary_llm_format() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop_c = stop.clone();
    let handle = std::thread::spawn(move || {
        while !stop_c.load(std::sync::atomic::Ordering::Relaxed) {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                let req = String::from_utf8_lossy(&buf);
                let path = req.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("/");
                let resp = if path == "/" {
                    let body = r#"<!doctype html><html><head><title>Live Home</title></head><body><main><h1>Live Home</h1><a href="/secret">Secret</a></main></body></html>"#;
                    format!("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
                } else if path == "/secret" {
                    let body = r#"<!doctype html><html><head><title>Secret</title></head><body><main><h1>Secret</h1></main></body></html>"#;
                    format!("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nX-Robots-Tag: noindex, nofollow\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
                } else {
                    "HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\nConnection: close\r\n\r\nNot Found".to_string()
                };
                let _ = stream.write_all(resp.as_bytes());
            } else {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
    });

    let mut cfg = BeetleConfig::default();
    cfg.allow_localhost = true;
    cfg.base_url = format!("http://127.0.0.1:{port}");
    cfg.baseline_path = None;
    let opts = beetle_site::LiveOptions {
        crawl: true,
        max_depth: 1,
        screenshots_dir: None,
        skip_native_visual: false,
    };
    let live_res = beetle_site::run_beetle_with_live(
        "live",
        &cfg,
        &[format!("http://127.0.0.1:{port}/")],
        &opts,
    )
    .unwrap();
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = handle.join();

    // HTTP X-Robots-Tag: noindex on /secret must be detected and trigger internal_link_points_to_noindex
    let secret = live_res.graph.routes.values().find(|r| r.path == "/secret").unwrap();
    assert!(
        secret.robots.as_deref().unwrap_or("").contains("noindex"),
        "Expected X-Robots-Tag header to populate route.robots"
    );
    assert!(
        live_res.report.findings.iter().any(|f| f.rule_id == "internal_link_points_to_noindex"),
        "Expected internal_link_points_to_noindex for X-Robots-Tag: noindex target"
    );

    // End-to-end compiled CLI binary test (`beetle fast <dir> --format llm`)
    let tmp = tempdir().unwrap();
    let pub_dir = tmp.path().join("dist");
    fs::create_dir_all(&pub_dir).unwrap();
    fs::write(
        pub_dir.join("index.html"),
        r#"<!doctype html><html><head><title>CLI Test</title></head><body><main><h1>CLI Test</h1><a href="/broken">Broken</a></main></body></html>"#,
    ).unwrap();
    let bin = env!("CARGO_BIN_EXE_beetle");
    let out = std::process::Command::new(bin)
        .args(["fast", pub_dir.to_str().unwrap(), "--base-url", "https://cli.test", "--format", "llm"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("BEETLE status=FAIL"), "stdout was: {stdout}");
    assert!(stdout.contains("broken_internal_link"), "stdout was: {stdout}");
}

#[test]
fn detects_zero_currency_placeholder_and_shared_stylesheet_drift() {
    let tmp = tempdir().unwrap();
    let pub_dir = tmp.path().join("dist");
    fs::create_dir_all(&pub_dir).unwrap();
    fs::write(pub_dir.join("core.css"), "body { color: #111; }").unwrap();

    // 5 normal routes loading /core.css + 1 rogue route omitting /core.css and leaking ₹0.00 Cr
    for name in ["index.html", "a.html", "b.html", "c.html", "d.html"] {
        fs::write(
            pub_dir.join(name),
            r#"<!doctype html><html><head><title>Page</title><link rel="stylesheet" href="/core.css?v=3" /></head><body><main><h1>OK</h1><p>Price: $19.99</p></main></body></html>"#,
        )
        .unwrap();
    }
    fs::write(
        pub_dir.join("rogue.html"),
        r#"<!doctype html><html><head><title>Rogue</title><style>body{color:red}</style></head><body><main><h1>Rogue</h1><p>Estimate: ₹0.00 Cr</p></main></body></html>"#,
    )
    .unwrap();

    let cfg = BeetleConfig {
        base_url: "https://drift.test".to_string(),
        dir: Some(pub_dir.to_string_lossy().to_string()),
        ..Default::default()
    };
    let res = run_beetle("fast", &cfg, &[]).unwrap();
    assert!(
        res.report.findings.iter().any(|f| f.rule_id == "zero_currency_placeholder_leak" && f.affected_routes.iter().any(|r| r.contains("rogue"))),
        "Expected zero_currency_placeholder_leak on /rogue, got: {:?}",
        res.report.findings.iter().map(|f| (&f.rule_id, &f.affected_routes)).collect::<Vec<_>>()
    );
    assert!(
        res.report.findings.iter().any(|f| f.rule_id == "shared_stylesheet_drift" && f.affected_routes.iter().any(|r| r.contains("rogue"))),
        "Expected shared_stylesheet_drift on /rogue, got: {:?}",
        res.report.findings.iter().map(|f| (&f.rule_id, &f.affected_routes)).collect::<Vec<_>>()
    );
}

#[test]
fn detects_theme_parity_asset_version_drift_and_oversized_svg() {
    let tmp = tempdir().unwrap();
    let pub_dir = tmp.path().join("dist");
    fs::create_dir_all(&pub_dir).unwrap();
    fs::write(pub_dir.join("core.css"), "body { color: #111; }").unwrap();
    // Write a >512 KB SVG file
    let big_svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\">{}</svg>", "A".repeat(600_000));
    fs::write(pub_dir.join("bloated.svg"), big_svg).unwrap();

    // 5 pages with theme toggle and core.css?v=4
    for name in ["index.html", "a.html", "b.html", "c.html", "d.html"] {
        fs::write(
            pub_dir.join(name),
            r#"<!doctype html><html data-theme="light"><head><title>Page</title><link rel="stylesheet" href="/core.css?v=4" /></head><body><button id="themeToggle">Theme</button><main><h1>OK</h1></main></body></html>"#,
        )
        .unwrap();
    }
    // 1 legacy page with core.css?v=1, no theme toggle, and a rare Unicode tofu icon
    fs::write(
        pub_dir.join("legacy.html"),
        r#"<!doctype html><html><head><title>Legacy</title><link rel="stylesheet" href="/core.css?v=1" /></head><body><main><h1>Legacy</h1><span class="tool-icon">⌁</span></main></body></html>"#,
    )
    .unwrap();

    let cfg = BeetleConfig {
        base_url: "https://consistency.test".to_string(),
        dir: Some(pub_dir.to_string_lossy().to_string()),
        ..Default::default()
    };
    let res = run_beetle("fast", &cfg, &[]).unwrap();
    assert!(
        res.report.findings.iter().any(|f| f.rule_id == "theme_toggle_parity" && f.affected_routes.iter().any(|r| r.contains("legacy"))),
        "Expected theme_toggle_parity on /legacy"
    );
    assert!(
        res.report.findings.iter().any(|f| f.rule_id == "asset_version_drift" && f.affected_routes.iter().any(|r| r.contains("legacy"))),
        "Expected asset_version_drift on /legacy"
    );
    assert!(
        res.report.findings.iter().any(|f| f.rule_id == "unicode_tofu_icon_risk" && f.affected_routes.iter().any(|r| r.contains("legacy"))),
        "Expected unicode_tofu_icon_risk on /legacy"
    );
    assert!(
        res.report.findings.iter().any(|f| f.rule_id == "oversized_static_svg" && f.affected_routes.iter().any(|r| r.contains("bloated.svg"))),
        "Expected oversized_static_svg on /bloated.svg"
    );
}


#[test]
fn tier2_search_console_guardrails_catch_schema_and_sitemap_issues() {
    let tmp = tempdir().unwrap();
    let pub_dir = tmp.path().join("public");
    for d in ["data", "event", "dupe", "live"] {
        fs::create_dir_all(pub_dir.join(d)).unwrap();
    }

    // Home links to every page so nothing is orphaned.
    fs::write(
        pub_dir.join("index.html"),
        r#"<!doctype html><html lang="en"><head><title>Home</title><meta name="description" content="Home page"></head><body><main><h1>Home</h1><a href="/data">Data</a><a href="/event">Event</a><a href="/dupe">Dupe</a><a href="/live">Live</a></main></body></html>"#,
    ).unwrap();

    // Dataset without a license -> Search Console item issue.
    fs::write(
        pub_dir.join("data/index.html"),
        r#"<!doctype html><html lang="en"><head><title>Data</title><meta name="description" content="Dataset page"><script type="application/ld+json">{"@context":"https://schema.org","@type":"Dataset","name":"Sample stats","description":"A reasonably long dataset description that comfortably exceeds fifty characters.","url":"https://gsc.example.com/data","creator":{"@type":"Organization","name":"Example"}}</script></head><body><main><h1>Data</h1></main></body></html>"#,
    ).unwrap();

    // Past event still marked as scheduled, wrapped in an array (must still be checked).
    fs::write(
        pub_dir.join("event/index.html"),
        r#"<!doctype html><html lang="en"><head><title>Event</title><meta name="description" content="Event page"><script type="application/ld+json">[{"@context":"https://schema.org","@type":"SportsEvent","name":"Old auction","startDate":"2020-01-01T10:00:00Z","endDate":"2020-01-01T18:00:00Z","eventStatus":"https://schema.org/EventScheduled","location":{"@type":"Place","name":"City"}}]</script></head><body><main><h1>Event</h1></main></body></html>"#,
    ).unwrap();

    // Page in sitemap whose canonical points elsewhere.
    fs::write(
        pub_dir.join("dupe/index.html"),
        r#"<!doctype html><html lang="en"><head><title>Dupe</title><meta name="description" content="Dupe page"><link rel="canonical" href="https://gsc.example.com/data"></head><body><main><h1>Dupe</h1></main></body></html>"#,
    ).unwrap();

    fs::write(
        pub_dir.join("live/index.html"),
        r#"<!doctype html><html lang="en"><head><title>Live</title><meta name="description" content="Live page"></head><body><main><h1>Live</h1></main></body></html>"#,
    ).unwrap();

    // Sitemap lists a page that doesn't exist, plus a server-rendered path that is allow-listed.
    fs::write(
        pub_dir.join("sitemap.xml"),
        r#"<?xml version="1.0"?><urlset><url><loc>https://gsc.example.com/data</loc></url><url><loc>https://gsc.example.com/dupe</loc></url><url><loc>https://gsc.example.com/ghost</loc></url><url><loc>https://gsc.example.com/server/players/alpha</loc></url></urlset>"#,
    ).unwrap();

    let mut cfg = BeetleConfig::default();
    cfg.dir = Some(pub_dir.to_string_lossy().to_string());
    cfg.base_url = "https://gsc.example.com".to_string();
    cfg.baseline_path = None;
    cfg.dynamic_route_prefixes = vec!["/server/".to_string()];

    let res = run_beetle("fast", &cfg, &[]).unwrap();
    let rules: BTreeSet<&str> = res.report.findings.iter().map(|f| f.rule_id.as_str()).collect();
    for expected in [
        "gsc_rich_result_issue",
        "gsc_event_dates_invalid",
        "sitemap_url_not_canonical",
        "sitemap_url_missing_page",
    ] {
        assert!(rules.contains(expected), "Missing expected Search Console guardrail: {expected} (found: {rules:?})");
    }
    assert!(
        res.report.findings.iter().any(|f| f.rule_id == "sitemap_url_missing_page" && f.affected_routes.iter().any(|r| r == "/ghost")),
        "Expected /ghost to be reported as a missing sitemap page"
    );
    assert!(
        !res.report.findings.iter().any(|f| f.rule_id == "sitemap_url_missing_page" && f.affected_routes.iter().any(|r| r.starts_with("/server/"))),
        "dynamic_route_prefixes paths must not be reported as missing"
    );
}

#[test]
fn observation_tables_preserve_record_identity_and_cell_boundaries() {
    let tmp = tempdir().unwrap();
    let site = tmp.path().join("public");
    fs::create_dir(&site).unwrap();
    let html = r#"<html lang="en"><body><main><h1>Observations</h1>
        <table><thead><tr><th>record_key</th><th>Date</th><th>Lat</th><th>Lon</th><th>Site</th><th>Zone</th></tr></thead>
        <tbody>
          <tr><td>101</td><td>2026-04-04</td><td>17.43</td><td>78.56</td><td>A|B</td><td>C</td></tr>
          <tr><td>102</td><td>2026-04-04</td><td>17.43</td><td>78.56</td><td>A|B</td><td>C</td></tr>
          <tr><td>103</td><td>2026-04-04</td><td>17.43</td><td>78.56</td><td>A</td><td>B|C</td></tr>
        </tbody></table></main></body></html>"#;
    fs::write(site.join("index.html"), html).unwrap();
    let cfg = BeetleConfig {
        dir: Some(site.to_string_lossy().into_owned()),
        base_url: "https://s.test".into(),
        baseline_path: None,
        ..Default::default()
    };
    let result = run_beetle("fast", &cfg, &[]).unwrap();
    let finding = result.report.findings.iter()
        .find(|f| f.rule_id == "duplicate_table_rows").unwrap();
    assert!(finding.title.contains("101") && finding.title.contains("102"));
    assert!(!finding.title.contains("103"), "preserve cell boundaries");
    assert!(finding.description.contains("distinct records"));
}

#[test]
fn visual_contract_has_registered_layout_rules() {
    for id in ["header_geometry_drift", "navigation_wrapped", "sticky_header_lost",
               "theme_transition_failed", "component_clipped", "foreground_contrast"] {
        assert_eq!(beetle_site::rules::rule_spec(id).id, "responsive_layout", "{id}");
    }
}

#[test]
#[ignore = "requires Chromium and a loopback socket"]
fn rendered_layout_contract() {
    let tmp = tempdir().unwrap();
    let dir = tmp.path();
    std::fs::create_dir(dir.join("broken")).unwrap();
    std::fs::write(dir.join("index.html"), r#"<html data-theme="light">
        <style>body{margin:0;height:2000px}header{height:60px;position:sticky;top:0}
        main{width:145px;font:16px monospace}</style>
        <header><a href="/">Home</a> <button type="button" onclick="let d=document.documentElement.dataset;d.theme=d.theme==='light'?'dark':'light'">Theme</button></header>
        <main><a href="/">One</a> <a href="/">Several separate words here</a></main>
        <button type="button" aria-disabled="true">Unavailable</button>
        <details><summary>Closed</summary><button type="button">Invisible</button></details>
        </html>"#).unwrap();
    std::fs::write(dir.join("broken/index.html"), r#"<html data-theme="light">
        <style>body{margin:0;height:2000px}header{height:110px}header a{display:block}
        main{width:110px}article{width:240px}h1{color:white;background:white}
        aside a{position:absolute;top:350px;left:50px}</style>
        <header><a href="/">Home</a><a href="/">Next</a><button type="button">Theme</button></header>
        <main><article>Wide</article></main><h1>Hidden text</h1>
        <aside><a href="/">First</a><a href="/">Second</a></aside></html>"#).unwrap();
    let profile = dir.join("layout.json");
    std::fs::write(&profile, r#"{"routes":["/","/broken"],"header":"header","links":"header a","toggle":"button","themeAttribute":"data-theme","fit":["article"],"contrast":["h1"]}"#).unwrap();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_beetle"))
        .current_dir(dir)
        .env("BEETLE_LAYOUT_PROFILE", profile)
        .args(["visual", ".", "--json", "--max-routes", "2"])
        .output().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&output.stderr)));
    let issues = report["findings"].as_array().unwrap();
    assert!(!issues.iter().any(|i| i["rule_id"] == "dead_interactive_control" && i["evidence"][0]["route"] == "/"), "inaccessible control treated as clickable");
    for rule in ["header_geometry_drift", "navigation_wrapped", "sticky_header_lost",
                 "theme_transition_failed", "component_clipped", "foreground_contrast",
                 "responsive_element_overlap"] {
        assert!(issues.iter().any(|i| i["rule_id"] == rule && i["evidence"][0]["route"] == "/broken"), "missing {rule}");
        assert!(!issues.iter().any(|i| i["rule_id"] == rule && i["evidence"][0]["route"] == "/"), "false positive {rule}");
    }
}
