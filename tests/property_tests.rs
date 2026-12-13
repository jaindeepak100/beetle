use beetle_site::comparability::{compare_facts_with_config, ComparabilityOutcome};
use beetle_site::config::BeetleConfig;
use beetle_site::extract::{compile_declarative_rules, extract_page_compiled};
use beetle_site::ingest::{
    assert_safe_url, parse_llms_txt, split_command_args, PagePayload, RobotsRules,
};
use beetle_site::ir::{
    canonical_path_key, is_zero_like_value, normalize_route_path, FactNode, SourceType,
};
use beetle_site::rules::rule_spec;
use beetle_site::run_beetle;
use std::collections::BTreeMap;

/// Simple, deterministic xorshift64 PRNG so property/fuzz tests are 100% reproducible,
/// zero-dependency, and fast (< 50ms).
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed)
    }
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn range(&mut self, max: usize) -> usize {
        (self.next_u64() as usize) % max.max(1)
    }
    fn choose<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.range(items.len())]
    }
    fn fuzz_string(&mut self, max_len: usize) -> String {
        const ALPHABET: &[char] = &[
            'a', 'b', '0', '9', '/', ':', '?', '#', '&', '=', '%', '.', '-', '_', ' ', '"', '\'',
            '<', '>', '{', '}', '[', ']', '\\', '\n', '\r', '\t', '$', '₹', '€', '£', '🏏', '日',
            '*', '(', ')', '@', '!',
        ];
        let len = self.range(max_len + 1);
        (0..len).map(|_| *self.choose(ALPHABET)).collect()
    }
}

fn mk_fact(val: f64, unit: Option<&str>, scope: BTreeMap<String, String>) -> FactNode {
    FactNode {
        id: "fact:prop".to_string(),
        entity_id: "product:prop".to_string(),
        predicate: "price".to_string(),
        value: serde_json::json!(val),
        datatype: "number".to_string(),
        unit: unit.map(String::from),
        scope,
        valid_from: None,
        valid_until: None,
        observation_ids: vec!["obs:1".to_string()],
    }
}

#[test]
fn property_comparability_symmetry_reflexivity_and_unit_roundtrip() {
    let mut rng = Rng::new(0xBEE7_1E04_2026_0001);
    let units: &[Option<&str>] = &[
        None,
        Some("USD"),
        Some("EUR"),
        Some("GBP"),
        Some("INR_CR"),
        Some("INR_LAKH"),
        Some("MB"),
        Some("GB"),
        Some("kg"),
    ];
    let regions = ["US", "CA", "IN", "EU"];
    let custom = BTreeMap::new();

    for _ in 0..600 {
        let a_val = ((rng.next_u64() % 100_000) as f64) / 100.0;
        let b_val = ((rng.next_u64() % 100_000) as f64) / 100.0;
        let u_a = *rng.choose(units);
        let u_b = *rng.choose(units);

        let mut sc_a = BTreeMap::new();
        let mut sc_b = BTreeMap::new();
        if rng.range(2) == 0 {
            sc_a.insert("region".to_string(), (*rng.choose(&regions)).to_string());
        }
        if rng.range(2) == 0 {
            sc_b.insert("region".to_string(), (*rng.choose(&regions)).to_string());
        }

        let fa = mk_fact(a_val, u_a, sc_a.clone());
        let fb = mk_fact(b_val, u_b, sc_b);

        // Invariant 1: Reflexivity — every finite fact must be Consistent with itself
        let refl = compare_facts_with_config(&fa, &fa, 0.05, 0.0, &custom);
        assert_eq!(
            refl.outcome,
            ComparabilityOutcome::Consistent,
            "Reflexivity violated for {fa:?}"
        );

        // Invariant 2: Symmetry — compare(a, b) == compare(b, a)
        let ab = compare_facts_with_config(&fa, &fb, 0.05, 1.0, &custom);
        let ba = compare_facts_with_config(&fb, &fa, 0.05, 1.0, &custom);
        assert_eq!(
            ab.outcome, ba.outcome,
            "Symmetry violated: a={fa:?}, b={fb:?}, ab={ab:?}, ba={ba:?}"
        );
    }

    // Invariant 3: Built-in unit conversions are exact across randomized magnitudes
    for _ in 0..200 {
        let cr = ((rng.next_u64() % 5000) as f64 + 1.0) / 10.0;
        let lakh = cr * 100.0;
        let f_cr = mk_fact(cr, Some("INR_CR"), BTreeMap::new());
        let f_lakh = mk_fact(lakh, Some("INR_LAKH"), BTreeMap::new());
        assert_eq!(
            compare_facts_with_config(&f_cr, &f_lakh, 0.05, 0.0, &custom).outcome,
            ComparabilityOutcome::Consistent
        );
    }
}

#[test]
fn property_ssrf_guard_fails_closed_on_adversarial_and_fuzzed_urls() {
    let mut rng = Rng::new(0x55AF_DEAD_BEEF_0002);

    // Exhaustive private / loopback / metadata / non-HTTP(S) vectors must ALWAYS fail when allow_localhost=false
    let forbidden_schemes = ["file", "ftp", "gopher", "javascript", "data", "ssh", "dict"];
    for scheme in forbidden_schemes {
        let u = format!("{scheme}://example.com/secret");
        assert!(assert_safe_url(&u, false).is_err(), "Should block {u}");
        assert!(
            assert_safe_url(&u, true).is_err(),
            "Even allow_localhost=true must block non-http(s) {u}"
        );
    }

    for _ in 0..300 {
        let a = rng.range(256);
        let b = rng.range(256);
        let c = rng.range(256);
        let port = 1 + rng.range(65535);
        let private_urls = [
            format!("http://127.{a}.{b}.{c}:{port}/"),
            format!("http://10.{a}.{b}.{c}/internal"),
            format!("http://192.168.{a}.{b}/admin"),
            format!("http://172.{}.{b}.{c}/", 16 + rng.range(16)),
            format!("http://169.254.{a}.{b}/latest/meta-data/"),
            format!("http://0.{a}.{b}.{c}/"),
            format!("http://[::1]:{port}/"),
            format!("http://[::ffff:127.0.0.1]:{port}/"),
            "http://[::ffff:169.254.169.254]/".to_string(),
            format!("http://localhost:{port}/"),
        ];
        for u in private_urls {
            assert!(
                assert_safe_url(&u, false).is_err(),
                "SSRF guard failed to block {u}"
            );
        }
    }

    // Fuzzed garbage URLs must never panic
    for _ in 0..400 {
        let junk = rng.fuzz_string(96);
        let _ = assert_safe_url(&junk, false);
        let _ = assert_safe_url(&junk, true);
    }
}

#[test]
fn property_untrusted_parsers_never_panic_on_fuzzed_utf8_and_markup() {
    let mut rng = Rng::new(0xFA22_C0DE_1234_0003);
    let cfg = BeetleConfig::default();
    let compiled = compile_declarative_rules(&cfg);

    for i in 0..300 {
        let raw = rng.fuzz_string(180);

        // 1. URL & canonical normalizers never panic and normalized paths start with '/' or are non-empty
        let norm = normalize_route_path(&raw, "https://example.com");
        assert!(!norm.is_empty());
        let _ = canonical_path_key(Some(&raw), "https://example.com");

        // 2. robots.txt parser never panics
        let rules = RobotsRules::parse(&format!(
            "User-agent: *\nDisallow: /{raw}\nAllow: /{}\n",
            rng.fuzz_string(24)
        ));
        let _ = rules.blocked_by(&format!("/{raw}"));

        // 3. llms.txt parser never panics
        let _ = parse_llms_txt(&raw, "https://example.com", SourceType::Build);

        // 4. Command splitter never panics
        let _ = split_command_args(&raw);

        // 5. HTML + JSON-LD extractor never panics even on broken UTF-8/JSON/tags
        let html = format!(
            "<!doctype html><html><head><title>{raw}</title>\
             <script type=\"application/ld+json\">{raw}</script></head>\
             <body><h1>{raw}</h1><a href=\"{raw}\">{raw}</a></body></html>"
        );
        let page = PagePayload {
            route_id: format!("route:/fuzz-{i}"),
            url: format!("https://example.com/fuzz-{i}"),
            path: format!("/fuzz-{i}"),
            html,
            content_hash: format!("h{i}"),
            source_type: SourceType::Build,
            status_code: Some(200),
            redirect_chain: Vec::new(),
            response_headers: BTreeMap::new(),
            source_location: None,
        };
        let contrib = extract_page_compiled(&page, &cfg, &compiled);
        assert_eq!(contrib.routes.len(), 1);
    }

    // 6. Zero-value detector invariants
    assert!(is_zero_like_value(&serde_json::json!(0)));
    assert!(is_zero_like_value(&serde_json::json!(0.0)));
    assert!(is_zero_like_value(&serde_json::json!("$0.00")));
    assert!(is_zero_like_value(&serde_json::json!("₹0")));
    assert!(is_zero_like_value(&serde_json::json!(null)));
    assert!(!is_zero_like_value(&serde_json::json!(19.99)));
    assert!(!is_zero_like_value(&serde_json::json!("$19.99")));
}

#[test]
fn property_all_emitted_demo_rules_are_registered_in_rule_catalog() {
    let cfg = BeetleConfig {
        dir: Some("examples/demo-site".to_string()),
        base_url: "https://example.com".to_string(),
        baseline_path: None,
        ..Default::default()
    };

    let res = run_beetle("fast", &cfg, &[]).unwrap();
    assert!(!res.report.findings.is_empty());
    for f in &res.report.findings {
        let spec = rule_spec(&f.rule_id);
        assert_ne!(
            spec.id, "general",
            "Rule `{}` is missing from src/rules.rs RuleCatalog!",
            f.rule_id
        );
    }
}
