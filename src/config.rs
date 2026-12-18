use crate::ir::Severity;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GatePolicy {
    #[serde(default = "default_fail_on")]
    pub fail_on: Vec<Severity>,
    #[serde(default)]
    pub fail_on_new_findings: bool,
    #[serde(default = "default_true")]
    pub fail_on_regression: bool,
    #[serde(default)]
    pub ignore_rules: Vec<String>,
    /// When true, only deterministic (mechanical) findings can fail the CI gate;
    /// heuristic/judgment findings are still reported for human review.
    #[serde(default)]
    pub mechanical_only: bool,
    /// Rule IDs that CANNOT be suppressed by `beetle-baseline.json` or `ignore_rules`.
    /// All `invariant_*` rules are always non-suppressible even if omitted here.
    #[serde(default)]
    pub non_suppressible_rules: Vec<String>,
    /// Optional anti-cheating ceiling: fail `beetle baseline` if a single update adds
    /// more than this many new active/suppressed entries (unless `--force` is passed).
    #[serde(default)]
    pub max_baseline_growth: Option<usize>,
}

fn default_fail_on() -> Vec<Severity> {
    vec![Severity::P0]
}

fn default_true() -> bool {
    true
}

fn default_invariant_severity() -> Severity {
    Severity::P0
}

impl Default for GatePolicy {
    fn default() -> Self {
        Self {
            fail_on: default_fail_on(),
            fail_on_new_findings: false,
            fail_on_regression: true,
            ignore_rules: Vec::new(),
            mechanical_only: false,
            non_suppressible_rules: Vec::new(),
            max_baseline_growth: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvariantRule {
    pub name: String,
    /// One of: `min_routes`, `max_routes`, `require_route`, `forbid_zero_values`,
    /// `require_schema`, `forbid_noindex_on`, `min_entities`
    pub kind: String,
    pub route_prefix: Option<String>,
    pub route: Option<String>,
    pub min: Option<usize>,
    pub max: Option<usize>,
    pub schema_type: Option<String>,
    pub entity_type: Option<String>,
    pub predicate: Option<String>,
    #[serde(default = "default_invariant_severity")]
    pub severity: Severity,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeclarativeFactRule {
    pub entity_type: String,
    pub predicate: String,
    pub value_selector: String,
    #[serde(default = "default_datatype")]
    pub datatype: String,
    pub entity_from_path: Option<String>,
    pub entity_selector: Option<String>,
    pub unit: Option<String>,
    #[serde(default)]
    pub scope: BTreeMap<String, String>,
}

fn default_datatype() -> String {
    "number".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonFeedRule {
    /// Relative path inside build `dir` (e.g. `data/products.json`)
    pub path: String,
    /// Optional top-level array field name if the JSON root is an object (e.g. `products` or `players`)
    pub items_key: Option<String>,
    /// Entity type prefix (e.g. `product`, `player`)
    pub entity_type: String,
    /// JSON field name for canonical entity slug/id (e.g. `sku`, `slug`, `id`)
    pub id_field: String,
    /// Predicate name (e.g. `price`, `mvi`)
    pub predicate: String,
    /// JSON field name for the fact value (e.g. `price`, `mvi_cr`)
    pub value_field: String,
    #[serde(default = "default_datatype")]
    pub datatype: String,
    pub unit: Option<String>,
    #[serde(default)]
    pub scope: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BeetleConfig {
    pub dir: Option<String>,
    #[serde(default = "default_base_url")]
    pub base_url: String,
    pub baseline_path: Option<String>,
    #[serde(default = "default_max_pages")]
    pub max_pages: usize,
    #[serde(default)]
    pub allow_localhost: bool,
    #[serde(default = "default_tolerance")]
    pub numeric_tolerance: f64,
    #[serde(default)]
    pub relative_tolerance_pct: f64,
    #[serde(default)]
    pub unit_conversions: BTreeMap<String, BTreeMap<String, f64>>,
    #[serde(default)]
    pub source_map: BTreeMap<String, String>,
    pub homepage_soft_404_title: Option<String>,
    #[serde(default)]
    pub check_static_links: bool,
    #[serde(default)]
    pub declarative_facts: Vec<DeclarativeFactRule>,
    #[serde(default)]
    pub json_feeds: Vec<JsonFeedRule>,
    #[serde(default)]
    pub invariants: Vec<InvariantRule>,
    #[serde(default)]
    pub plugins: Vec<String>,
    #[serde(skip)]
    pub allow_plugins: bool,
    pub librecrawl_json_path: Option<String>,
    #[serde(default)]
    pub render_cmd: Option<String>,
    /// Path prefixes served by server code (no static file). Sitemap URLs under these
    /// prefixes are not reported as missing pages in static mode (verify them with --crawl).
    #[serde(default)]
    pub dynamic_route_prefixes: Vec<String>,
    #[serde(default)]
    pub gate: GatePolicy,
}

fn default_base_url() -> String {
    "https://example.com".to_string()
}

fn default_max_pages() -> usize {
    5000
}

fn default_tolerance() -> f64 {
    0.05
}

impl Default for BeetleConfig {
    fn default() -> Self {
        Self {
            dir: Some("./public".to_string()),
            base_url: default_base_url(),
            baseline_path: Some("./beetle-baseline.json".to_string()),
            max_pages: default_max_pages(),
            allow_localhost: false,
            allow_plugins: true,
            numeric_tolerance: default_tolerance(),
            relative_tolerance_pct: 0.0,
            unit_conversions: BTreeMap::new(),
            source_map: BTreeMap::new(),
            homepage_soft_404_title: None,
            check_static_links: true,
            declarative_facts: Vec::new(),
            json_feeds: Vec::new(),
            invariants: Vec::new(),
            plugins: Vec::new(),
            librecrawl_json_path: None,
            render_cmd: None,
            dynamic_route_prefixes: Vec::new(),
            gate: GatePolicy::default(),
        }
    }
}

impl BeetleConfig {
    pub fn load(config_path: Option<&Path>) -> Result<Self, String> {
        let candidate = match config_path {
            Some(p) => Some(p.to_path_buf()),
            None => {
                let p = Path::new("beetle.toml");
                if p.exists() {
                    Some(p.to_path_buf())
                } else {
                    None
                }
            }
        };
        if let Some(p) = candidate {
            let raw = fs::read_to_string(&p)
                .map_err(|e| format!("Failed to read config {}: {e}", p.display()))?;
            toml::from_str::<BeetleConfig>(&raw)
                .map_err(|e| format!("Invalid TOML in {}: {e}", p.display()))
        } else {
            Ok(Self::default())
        }
    }
}
