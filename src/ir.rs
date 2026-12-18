use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

pub const IR_VERSION: &str = "1.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceType {
    Build,
    Live,
    Browser,
    External,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Severity {
    P0,
    P1,
    P2,
    P3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DetectionMethod {
    Deterministic,
    Heuristic,
    Assisted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FindingStatus {
    New,
    Persisting,
    Resolved,
    Changed,
    Suppressed,
    Reappeared,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceLocation {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TextFlags {
    pub has_soft_404_signal: bool,
    pub template_leaks: Vec<String>,
    pub ssr_empty_states: Vec<String>,
    pub broken_ordinals: Vec<String>,
    pub currency_sign_bugs: Vec<String>,
    pub grammar_bugs: Vec<String>,
    pub unstyled_chrome: bool,
    pub has_main_landmark: bool,
    pub skipped_heading_levels: Vec<String>,
    pub unlabeled_form_controls: usize,
    pub label_name_mismatches: Vec<String>,
    pub inline_hex_colors: Vec<String>,
    pub duplicate_html_ids: Vec<String>,
    #[serde(default)]
    pub placeholder_hrefs: Vec<String>,
    #[serde(default)]
    pub placeholder_content: Vec<String>,
    #[serde(default)]
    pub empty_ssr_tables: usize,
    #[serde(default)]
    pub duplicate_table_rows: Vec<String>,
    #[serde(default)]
    pub duplicate_word_phrases: Vec<String>,
    #[serde(default)]
    pub zero_currency_leaks: Vec<String>,
    #[serde(default)]
    pub has_theme_toggle: bool,
    #[serde(default)]
    pub unicode_tofu_icons: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header_class_sig: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub footer_class_sig: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RouteNode {
    pub id: String,
    pub url: String,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub canonical_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub robots: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub og_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub og_image: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub response_headers: BTreeMap<String, String>,
    pub h1s: Vec<String>,
    pub template_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_code: Option<u16>,
    pub redirect_chain: Vec<String>,
    pub outgoing_links: Vec<String>,
    pub incoming_links: Vec<String>,
    pub anchor_ids: Vec<String>,
    #[serde(default)]
    pub outgoing_anchors: Vec<(String, String)>,
    #[serde(default)]
    pub outgoing_link_texts: Vec<(String, String)>,
    #[serde(default)]
    pub currency_numbers: Vec<f64>,
    #[serde(default)]
    pub local_assets: Vec<String>,
    #[serde(default)]
    pub versioned_assets: Vec<String>,
    pub nav_signature: String,
    pub footer_signature: String,
    pub word_count: usize,
    pub dom_node_count: usize,
    pub image_count: usize,
    pub missing_image_alt_count: usize,
    pub json_ld_blocks: Vec<serde_json::Value>,
    pub json_ld_errors: Vec<String>,
    pub content_hash: String,
    #[serde(default)]
    pub body_hash: String,
    pub source_type: SourceType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_location: Option<SourceLocation>,
    pub numeric_tokens: Vec<f64>,
    pub text_flags: TextFlags,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemplateNode {
    pub id: String,
    pub detection_method: String,
    pub structural_signature: String,
    pub route_ids: Vec<String>,
    pub confidence: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntityNode {
    pub id: String,
    pub entity_type: String,
    pub names: Vec<String>,
    pub fact_ids: Vec<String>,
    pub relationship_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FactNode {
    pub id: String,
    pub entity_id: String,
    pub predicate: String,
    pub value: serde_json::Value,
    pub datatype: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    pub scope: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub valid_from: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub valid_until: Option<String>,
    pub observation_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelationshipNode {
    pub id: String,
    pub source_entity_id: String,
    pub predicate: String,
    pub target_entity_id: String,
    pub observation_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObservationNode {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub route_id: Option<String>,
    pub source_type: SourceType,
    pub observed_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selector: Option<String>,
    pub content_hash: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub excerpt: Option<String>,
    pub provenance: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_location: Option<SourceLocation>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GraphContribution {
    #[serde(default)]
    pub routes: Vec<RouteNode>,
    #[serde(default)]
    pub templates: Vec<TemplateNode>,
    #[serde(default)]
    pub entities: Vec<EntityNode>,
    #[serde(default)]
    pub facts: Vec<FactNode>,
    #[serde(default)]
    pub relationships: Vec<RelationshipNode>,
    #[serde(default)]
    pub observations: Vec<ObservationNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Evidence {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selector: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub excerpt: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub observed_value: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_type: Option<SourceType>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_location: Option<SourceLocation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub observation_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Finding {
    pub id: String,
    pub fingerprint: String,
    pub rule_id: String,
    pub severity: Severity,
    pub detection_method: DetectionMethod,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confidence: Option<f64>,
    pub status: FindingStatus,
    pub title: String,
    pub description: String,
    pub evidence: Vec<Evidence>,
    pub affected_routes: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entity_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub template_ids: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remediation: Option<String>,
    pub source: String,
}

pub fn stable_hash(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    hex::encode(hasher.finalize())[..16].to_string()
}

pub fn normalize_route_path(url_or_path: &str, base_url: &str) -> String {
    let parsed = url::Url::parse(url_or_path)
        .or_else(|_| url::Url::parse(base_url).and_then(|b| b.join(url_or_path)));
    let mut p = match parsed {
        Ok(u) => u.path().to_string(),
        Err(_) => url_or_path
            .split('?')
            .next()
            .unwrap_or("/")
            .split('#')
            .next()
            .unwrap_or("/")
            .to_string(),
    };
    if p.len() > 1 && p.ends_with('/') {
        p.pop();
    }
    if p.is_empty() {
        "/".to_string()
    } else {
        p
    }
}

pub fn build_fingerprint(rule_id: &str, subject_key: &str) -> String {
    stable_hash(&format!("{rule_id}::{subject_key}"))
}

/// Shared IR primitive: returns true if a fact value is numerically zero, empty string, or null.
pub fn is_zero_like_value(val: &serde_json::Value) -> bool {
    match val {
        serde_json::Value::Number(n) => n.as_f64().map(|x| x == 0.0).unwrap_or(false),
        serde_json::Value::String(s) => {
            let trimmed = s.trim().trim_start_matches(['$', '€', '£', '₹']).trim();
            trimmed == "0" || trimmed == "0.0" || trimmed == "0.00" || trimmed.is_empty()
        }
        serde_json::Value::Null => true,
        _ => false,
    }
}

/// Shared IR primitive: returns true if a robots meta header/directive contains `noindex`.
pub fn has_noindex(robots: Option<&str>) -> bool {
    robots
        .map(|r| r.to_ascii_lowercase().contains("noindex"))
        .unwrap_or(false)
}

/// Shared IR primitive: normalize a canonical URL relative to its site's `base_url`
/// so staging-vs-prod diffs compare canonical paths without origin noise.
pub fn canonical_path_key(canonical: Option<&str>, base_url: &str) -> Option<String> {
    let raw = canonical?.trim();
    if raw.is_empty() {
        return None;
    }
    if let Ok(u) = url::Url::parse(raw) {
        if let Ok(b) = url::Url::parse(base_url) {
            if u.origin() == b.origin() {
                let mut p = u.path().to_string();
                if p.len() > 1 && p.ends_with('/') {
                    p.pop();
                }
                return Some(p);
            }
        }
        return Some(raw.trim_end_matches('/').to_string());
    }
    let mut p = raw.to_string();
    if p.len() > 1 && p.ends_with('/') {
        p.pop();
    }
    Some(p)
}

#[allow(clippy::too_many_arguments)]
pub fn create_finding(
    rule_id: &str,
    severity: Severity,
    detection_method: DetectionMethod,
    subject_key: &str,
    title: String,
    description: String,
    evidence: Vec<Evidence>,
    affected_routes: Vec<String>,
    entity_ids: Vec<String>,
    template_ids: Vec<String>,
    remediation: Option<String>,
    source: &str,
) -> Finding {
    let fp = build_fingerprint(rule_id, subject_key);
    let mut routes: Vec<String> = affected_routes
        .into_iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    routes.sort();
    let entities: Vec<String> = entity_ids
        .into_iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let templates: Vec<String> = template_ids
        .into_iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();

    Finding {
        id: format!("fnd:{fp}"),
        fingerprint: fp,
        rule_id: rule_id.to_string(),
        severity,
        detection_method,
        confidence: None,
        status: FindingStatus::New,
        title,
        description,
        evidence,
        affected_routes: routes,
        entity_ids: entities,
        template_ids: templates,
        remediation,
        source: source.to_string(),
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SiteGraph {
    pub ir_version: String,
    pub base_url: String,
    pub routes: BTreeMap<String, RouteNode>,
    pub templates: BTreeMap<String, TemplateNode>,
    pub entities: BTreeMap<String, EntityNode>,
    pub facts: BTreeMap<String, FactNode>,
    pub relationships: BTreeMap<String, RelationshipNode>,
    pub observations: BTreeMap<String, ObservationNode>,
    #[serde(skip)]
    facts_by_entity: BTreeMap<String, Vec<String>>,
    #[serde(skip)]
    routes_by_template: BTreeMap<String, Vec<String>>,
}

impl SiteGraph {
    pub fn new(base_url: &str) -> Self {
        Self {
            ir_version: IR_VERSION.to_string(),
            base_url: base_url.trim_end_matches('/').to_string(),
            routes: BTreeMap::new(),
            templates: BTreeMap::new(),
            entities: BTreeMap::new(),
            facts: BTreeMap::new(),
            relationships: BTreeMap::new(),
            observations: BTreeMap::new(),
            facts_by_entity: BTreeMap::new(),
            routes_by_template: BTreeMap::new(),
        }
    }

    /// Rebuild transient lookup indexes after deserializing a saved SiteGraph JSON snapshot.
    pub fn rebuild_indexes(&mut self) {
        self.facts_by_entity.clear();
        self.routes_by_template.clear();
        for (fid, fact) in &self.facts {
            self.facts_by_entity
                .entry(fact.entity_id.clone())
                .or_default()
                .push(fid.clone());
        }
        for (rid, route) in &self.routes {
            self.routes_by_template
                .entry(route.template_id.clone())
                .or_default()
                .push(rid.clone());
        }
    }

    pub fn from_json_str(raw: &str) -> Result<Self, String> {
        let mut g: Self =
            serde_json::from_str(raw).map_err(|e| format!("Invalid SiteGraph JSON: {e}"))?;
        g.rebuild_indexes();
        Ok(g)
    }

    pub fn apply_contributions(&mut self, contributions: Vec<GraphContribution>) {
        // Track membership in O(1) to avoid O(n^2) Vec::contains scans on large sites
        let mut tmpl_routes_seen: BTreeMap<String, std::collections::HashSet<String>> =
            self.routes_by_template
                .iter()
                .map(|(k, v)| (k.clone(), v.iter().cloned().collect()))
                .collect();
        let mut tmpl_node_seen: BTreeMap<String, std::collections::HashSet<String>> =
            self.templates
                .iter()
                .map(|(k, t)| (k.clone(), t.route_ids.iter().cloned().collect()))
                .collect();
        let mut ent_names_seen: BTreeMap<String, std::collections::HashSet<String>> =
            self.entities
                .iter()
                .map(|(k, e)| (k.clone(), e.names.iter().cloned().collect()))
                .collect();
        let mut ent_facts_seen: BTreeMap<String, std::collections::HashSet<String>> =
            self.entities
                .iter()
                .map(|(k, e)| (k.clone(), e.fact_ids.iter().cloned().collect()))
                .collect();

        for c in contributions {
            for obs in c.observations {
                self.observations.entry(obs.id.clone()).or_insert(obs);
            }
            for r in c.routes {
                let tid = r.template_id.clone();
                let rid = r.id.clone();
                self.routes.entry(rid.clone()).or_insert(r);
                if tmpl_routes_seen.entry(tid.clone()).or_default().insert(rid.clone()) {
                    self.routes_by_template.entry(tid).or_default().push(rid);
                }
            }
            for t in c.templates {
                let tid = t.id.clone();
                let entry = self.templates.entry(tid.clone()).or_insert_with(|| TemplateNode {
                    id: t.id.clone(),
                    detection_method: t.detection_method.clone(),
                    structural_signature: t.structural_signature.clone(),
                    route_ids: Vec::new(),
                    confidence: t.confidence,
                });
                let seen = tmpl_node_seen.entry(tid).or_default();
                for rid in t.route_ids {
                    if seen.insert(rid.clone()) {
                        entry.route_ids.push(rid);
                    }
                }
            }
            for e in c.entities {
                let eid = e.id.clone();
                let entry = self.entities.entry(eid.clone()).or_insert_with(|| EntityNode {
                    id: e.id.clone(),
                    entity_type: e.entity_type.clone(),
                    names: Vec::new(),
                    fact_ids: Vec::new(),
                    relationship_ids: Vec::new(),
                });
                let seen = ent_names_seen.entry(eid).or_default();
                for n in e.names {
                    if seen.insert(n.clone()) {
                        entry.names.push(n);
                    }
                }
            }
            for mut f in c.facts {
                if f.entity_id.is_empty() || f.predicate.is_empty() {
                    continue;
                }
                self.entities
                    .entry(f.entity_id.clone())
                    .or_insert_with(|| EntityNode {
                        id: f.entity_id.clone(),
                        entity_type: f
                            .entity_id
                            .split(':')
                            .next()
                            .unwrap_or("entity")
                            .to_string(),
                        names: Vec::new(),
                        fact_ids: Vec::new(),
                        relationship_ids: Vec::new(),
                    });
                let scope_key = serde_json::to_string(&f.scope).unwrap_or_default();
                let fid = format!(
                    "fact:{}",
                    stable_hash(&format!(
                        "{}|{}|{}|{}|{}|{}|{}|{}",
                        f.entity_id,
                        f.predicate,
                        f.value,
                        f.datatype,
                        f.unit.as_deref().unwrap_or(""),
                        scope_key,
                        f.valid_from.as_deref().unwrap_or(""),
                        f.valid_until.as_deref().unwrap_or("")
                    ))
                );
                f.id = fid.clone();
                if let Some(existing) = self.facts.get_mut(&fid) {
                    let to_add: Vec<String> = {
                        let obs_seen: std::collections::HashSet<&str> =
                            existing.observation_ids.iter().map(|s| s.as_str()).collect();
                        f.observation_ids
                            .into_iter()
                            .filter(|oid| !obs_seen.contains(oid.as_str()))
                            .collect()
                    };
                    for oid in to_add {
                        if !existing.observation_ids.contains(&oid) {
                            existing.observation_ids.push(oid);
                        }
                    }
                } else {
                    let eid = f.entity_id.clone();
                    self.facts.insert(fid.clone(), f);
                    self.facts_by_entity
                        .entry(eid.clone())
                        .or_default()
                        .push(fid.clone());
                    if ent_facts_seen.entry(eid.clone()).or_default().insert(fid.clone()) {
                        if let Some(ent) = self.entities.get_mut(&eid) {
                            ent.fact_ids.push(fid);
                        }
                    }
                }
            }
            for mut rel in c.relationships {
                let rid = format!(
                    "rel:{}",
                    stable_hash(&format!(
                        "{}|{}|{}",
                        rel.source_entity_id, rel.predicate, rel.target_entity_id
                    ))
                );
                rel.id = rid.clone();
                self.relationships.entry(rid).or_insert(rel);
            }
        }
    }

    pub fn finalize_links(&mut self) {
        let path_to_id: BTreeMap<String, String> = self
            .routes
            .values()
            .map(|r| (r.path.clone(), r.id.clone()))
            .collect();
        let mut incoming: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for r in self.routes.values() {
            let is_dir_index = r
                .source_location
                .as_ref()
                .and_then(|s| s.file.as_deref())
                .map(|f| f.ends_with("index.html"))
                .unwrap_or(false);
            let base_str = if is_dir_index && !r.url.ends_with('/') {
                format!("{}/", r.url)
            } else {
                r.url.clone()
            };
            let page_base = url::Url::parse(&base_str)
                .ok()
                .or_else(|| url::Url::parse(&self.base_url).ok());
            for href in &r.outgoing_links {
                let resolved_href = page_base
                    .as_ref()
                    .and_then(|u| u.join(href).ok())
                    .map(|u| u.to_string())
                    .unwrap_or_else(|| href.clone());
                let target_path = normalize_route_path(&resolved_href, &self.base_url);
                if let Some(tid) = path_to_id.get(&target_path) {
                    if tid != &r.id {
                        incoming.entry(tid.clone()).or_default().insert(r.id.clone());
                    }
                }
            }
        }
        for (rid, sources) in incoming {
            if let Some(route) = self.routes.get_mut(&rid) {
                route.incoming_links = sources.into_iter().collect();
            }
        }
    }

    pub fn get_facts_by_entity(&self, entity_id: &str) -> Vec<&FactNode> {
        self.facts_by_entity
            .get(entity_id)
            .map(|ids| ids.iter().filter_map(|id| self.facts.get(id)).collect())
            .unwrap_or_default()
    }

    pub fn get_routes_by_template(&self, template_id: &str) -> Vec<&RouteNode> {
        self.routes_by_template
            .get(template_id)
            .map(|ids| ids.iter().filter_map(|id| self.routes.get(id)).collect())
            .unwrap_or_default()
    }
}
