use crate::config::JsonFeedRule;
use crate::ir::{
    normalize_route_path, stable_hash, EntityNode, FactNode, GraphContribution, ObservationNode,
    SourceLocation, SourceType,
};
use chrono::Utc;
use once_cell::sync::Lazy;
use regex::Regex;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, SocketAddr, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;
use walkdir::WalkDir;

static LOC_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)<loc>\s*([^<\s]+)\s*</loc>").unwrap());
static MD_LINK_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\[[^\]]*\]\(([^)\s]+)\)").unwrap());

/// Parsed `/llms.txt` document for conformance and cross-artifact link validation.
#[derive(Debug, Clone)]
pub struct LlmsTxtDoc {
    pub has_h1_title: bool,
    pub linked_paths: Vec<String>,
    pub source_type: SourceType,
}

pub const MAX_RESPONSE_BYTES: u64 = 10 * 1024 * 1024; // 10 MiB hard cap

fn read_bounded_text(resp: reqwest::blocking::Response) -> Result<String, String> {
    let mut buf = Vec::new();
    resp.take(MAX_RESPONSE_BYTES + 1)
        .read_to_end(&mut buf)
        .map_err(|e| format!("Failed reading response body: {e}"))?;
    if buf.len() as u64 > MAX_RESPONSE_BYTES {
        return Err(format!(
            "Response body exceeded maximum allowed size ({MAX_RESPONSE_BYTES} bytes)"
        ));
    }
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

fn fetch_safe_text_with_redirects(
    pool: &LiveClientPool,
    target_url: &str,
    allow_localhost: bool,
) -> Option<String> {
    let mut current = target_url.to_string();
    for _hop in 0..=5 {
        let (_u, pinned) = resolve_and_validate_url(&current, allow_localhost).ok()?;
        let client = pool.get_or_build(pinned).ok()?;
        let resp = client.get(&current).send().ok()?;
        let status = resp.status().as_u16();
        if (300..400).contains(&status) {
            let loc = resp.headers().get("location").and_then(|v| v.to_str().ok())?;
            current = url::Url::parse(&current).ok()?.join(loc).ok()?.to_string();
            continue;
        }
        if !resp.status().is_success() {
            return None;
        }
        return read_bounded_text(resp).ok();
    }
    None
}

pub fn parse_llms_txt(content: &str, base_url: &str, source_type: SourceType) -> LlmsTxtDoc {
    let base_parsed = url::Url::parse(base_url).ok();
    let mut has_h1_title = false;
    let mut linked = BTreeSet::new();
    let mut in_code_fence = false;

    for line in content.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") {
            in_code_fence = !in_code_fence;
            continue;
        }
        if in_code_fence {
            continue;
        }
        if trimmed.starts_with("# ") && trimmed.trim().len() > 2 {
            has_h1_title = true;
        }
        for cap in MD_LINK_RE.captures_iter(line) {
            let full = cap.get(0).unwrap();
            // Skip Markdown images `![alt](url)`
            if full.start() > 0 && line.as_bytes()[full.start() - 1] == b'!' {
                continue;
            }
            if let Some(m) = cap.get(1) {
                let raw = m.as_str().trim();
                if raw.is_empty() || raw.starts_with('#') || raw.starts_with("mailto:") {
                    continue;
                }
                if let Some(base_u) = &base_parsed {
                    if let Ok(resolved) = base_u.join(raw) {
                        if resolved.origin() == base_u.origin() {
                            linked.insert(normalize_route_path(resolved.path(), base_url));
                        }
                    }
                } else if raw.starts_with('/') {
                    linked.insert(normalize_route_path(raw, base_url));
                }
            }
        }
    }

    LlmsTxtDoc {
        has_h1_title,
        linked_paths: linked.into_iter().collect(),
        source_type,
    }
}

/// Fetch and parse remote `{origin}/llms.txt` using the DNS-pinned keep-alive pool (follows redirects).
pub fn fetch_remote_llms_txt(
    pool: &LiveClientPool,
    seed_url: &str,
    base_url: &str,
    allow_localhost: bool,
) -> Option<LlmsTxtDoc> {
    let parsed = url::Url::parse(seed_url).ok()?;
    let llms_url = parsed.join("/llms.txt").ok()?;
    let body = fetch_safe_text_with_redirects(pool, llms_url.as_str(), allow_localhost)?;
    Some(parse_llms_txt(&body, base_url, SourceType::Live))
}

/// Native static JSON feed ingestion (`[[json_feeds]]` in `beetle.toml`) so Beetle catches
/// HTML <-> JSON/API drift directly in the SiteGraph without writing an external plugin.
pub fn ingest_json_feed(root_dir: &Path, rule: &JsonFeedRule) -> Result<GraphContribution, String> {
    let canon_root = fs::canonicalize(root_dir)
        .map_err(|e| format!("Failed resolving build dir {}: {e}", root_dir.display()))?;
    let full_path = fs::canonicalize(root_dir.join(&rule.path))
        .map_err(|e| format!("Failed reading JSON feed {}: {e}", rule.path))?;
    if !full_path.starts_with(&canon_root) {
        return Err(format!(
            "Blocked JSON feed path outside build directory: {}",
            rule.path
        ));
    }
    let raw = fs::read_to_string(&full_path)
        .map_err(|e| format!("Failed reading JSON feed {}: {e}", full_path.display()))?;
    let parsed: serde_json::Value = serde_json::from_str(&raw)
        .map_err(|e| format!("Invalid JSON in feed {}: {e}", full_path.display()))?;

    let items: &[serde_json::Value] = if let Some(key) = &rule.items_key {
        parsed
            .get(key)
            .and_then(|v| v.as_array())
            .map(|a| a.as_slice())
            .ok_or_else(|| format!("JSON feed {} missing array field `{key}`", rule.path))?
    } else {
        parsed
            .as_array()
            .map(|a| a.as_slice())
            .ok_or_else(|| format!("JSON feed {} root is not an array (set items_key)", rule.path))?
    };

    let mut hasher = Sha256::new();
    hasher.update(raw.as_bytes());
    let content_hash = hex::encode(hasher.finalize());
    let now = Utc::now().to_rfc3339();
    let route_id = format!("route:/{}", rule.path.trim_start_matches('/'));

    let mut contrib = GraphContribution::default();
    for item in items {
        let Some(raw_id) = item.get(&rule.id_field).and_then(|v| {
            v.as_str()
                .map(|s| s.trim().to_string())
                .or_else(|| v.as_i64().map(|n| n.to_string()))
        }) else {
            continue;
        };
        if raw_id.is_empty() {
            continue;
        }
        let slug: String = raw_id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
            .collect::<String>()
            .trim_matches('-')
            .to_string();
        if slug.is_empty() {
            continue;
        }

        let Some(raw_val) = item.get(&rule.value_field) else {
            continue;
        };
        let value = if matches!(rule.datatype.as_str(), "number" | "currency" | "percentage") {
            if let Some(n) = raw_val.as_f64() {
                serde_json::json!(n)
            } else if let Some(s) = raw_val.as_str().and_then(|s| s.replace(',', "").trim().parse::<f64>().ok()) {
                serde_json::json!(s)
            } else {
                continue;
            }
        } else if let Some(s) = raw_val.as_str() {
            serde_json::Value::String(s.trim().to_string())
        } else {
            raw_val.clone()
        };

        let entity_id = format!("{}:{slug}", rule.entity_type);
        let obs_id = format!(
            "obs:{}",
            stable_hash(&format!("{route_id}:{entity_id}:{}:{value}", rule.predicate))
        );
        contrib.observations.push(ObservationNode {
            id: obs_id.clone(),
            route_id: Some(route_id.clone()),
            source_type: SourceType::Build,
            observed_at: now.clone(),
            selector: Some(format!("{}[{slug}].{}", rule.path, rule.value_field)),
            content_hash: content_hash.clone(),
            excerpt: Some(format!("{}={value}", rule.predicate)),
            provenance: "beetle:json-feed".to_string(),
            source_location: Some(SourceLocation {
                kind: "data".to_string(),
                file: Some(rule.path.clone()),
                line: None,
                route: Some(format!("/{}", rule.path.trim_start_matches('/'))),
            }),
        });
        contrib.entities.push(EntityNode {
            id: entity_id.clone(),
            entity_type: rule.entity_type.clone(),
            names: vec![raw_id],
            fact_ids: Vec::new(),
            relationship_ids: Vec::new(),
        });
        contrib.facts.push(FactNode {
            id: String::new(),
            entity_id,
            predicate: rule.predicate.clone(),
            value,
            datatype: rule.datatype.clone(),
            unit: rule.unit.clone(),
            scope: rule.scope.clone(),
            valid_from: None,
            valid_until: None,
            observation_ids: vec![obs_id],
        });
    }

    Ok(contrib)
}

#[derive(Debug, Clone)]
pub struct PagePayload {
    pub route_id: String,
    pub url: String,
    pub path: String,
    pub html: String,
    pub content_hash: String,
    pub source_type: SourceType,
    pub status_code: Option<u16>,
    pub redirect_chain: Vec<String>,
    pub response_headers: BTreeMap<String, String>,
    pub source_location: Option<SourceLocation>,
}

/// RFC 9309-compliant `robots.txt` rules for `User-agent: *` supporting `Allow`, `Disallow`,
/// `*` wildcards, `$` end-anchors, and longest-match precedence (ties favor `Allow`).
#[derive(Debug, Clone, Default)]
pub struct RobotsRules {
    rules: Vec<(bool, String)>, // (is_allow, pattern)
}

impl RobotsRules {
    pub fn parse(content: &str) -> Self {
        let mut rules = Vec::new();
        let mut in_wildcard = false;
        let mut saw_rule_in_group = false;

        for raw_line in content.lines() {
            let line = raw_line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            if let Some((k, v)) = line.split_once(':') {
                let key = k.trim().to_ascii_lowercase();
                let val = v.trim();
                if key == "user-agent" {
                    if saw_rule_in_group {
                        in_wildcard = false;
                        saw_rule_in_group = false;
                    }
                    if val == "*" {
                        in_wildcard = true;
                    }
                } else {
                    saw_rule_in_group = true;
                    if in_wildcard && (key == "disallow" || key == "allow") && !val.is_empty() {
                        rules.push((key == "allow", val.to_string()));
                    }
                }
            }
        }
        Self { rules }
    }

    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// Returns `Some(disallow_pattern)` if the path is blocked by `robots.txt`,
    /// or `None` if allowed (including when a longer or equal-length `Allow:` wins).
    pub fn blocked_by(&self, path: &str) -> Option<String> {
        let mut best_match: Option<(usize, bool, &str)> = None;
        for (is_allow, pat) in &self.rules {
            if robots_pattern_matches(pat, path) {
                let specificity = pat.len();
                let replace = match best_match {
                    None => true,
                    Some((best_len, best_allow, _)) => {
                        specificity > best_len || (specificity == best_len && *is_allow && !best_allow)
                    }
                };
                if replace {
                    best_match = Some((specificity, *is_allow, pat.as_str()));
                }
            }
        }
        match best_match {
            Some((_, false, pat)) => Some(pat.to_string()),
            _ => None,
        }
    }
}

fn robots_pattern_matches(pattern: &str, path: &str) -> bool {
    let anchored_end = pattern.ends_with('$');
    let body = if anchored_end {
        &pattern[..pattern.len() - 1]
    } else {
        pattern
    };

    // Fast path: no wildcard '*'
    if !body.contains('*') {
        return if anchored_end {
            path == body
        } else {
            path.starts_with(body)
        };
    }

    // Wildcard matching: split by '*' and match segments sequentially
    let parts: Vec<&str> = body.split('*').collect();
    let mut pos = 0usize;
    for (idx, part) in parts.iter().enumerate() {
        if part.is_empty() {
            continue;
        }
        if idx == 0 {
            if !path.starts_with(part) {
                return false;
            }
            pos = part.len();
        } else if let Some(found) = path[pos..].find(part) {
            pos += found + part.len();
        } else {
            return false;
        }
    }
    if anchored_end {
        if let Some(last) = parts.last() {
            if last.is_empty() {
                // Pattern ended with `*$`, which matches any suffix up to end-of-URL
                return true;
            }
            return path.ends_with(last);
        }
        return pos == path.len();
    }
    true
}

/// Shell-aware argument splitter handling single and double quotes (fixes `split_whitespace` bug).
pub fn split_command_args(cmd: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;

    for ch in cmd.chars() {
        if escaped {
            cur.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' && !in_single {
            escaped = true;
            continue;
        }
        if ch == '\'' && !in_double {
            in_single = !in_single;
            continue;
        }
        if ch == '"' && !in_single {
            in_double = !in_double;
            continue;
        }
        if ch.is_whitespace() && !in_single && !in_double {
            if !cur.is_empty() {
                args.push(std::mem::take(&mut cur));
            }
            continue;
        }
        cur.push(ch);
    }
    if !cur.is_empty() {
        args.push(cur);
    }
    args
}

/// Thread-safe HTTP client pool keyed by pinned `(hostname, SocketAddr)`.
/// Reuses TCP/TLS keep-alive connections across pages while preserving DNS-pinning SSRF safety.
#[derive(Default)]
pub struct LiveClientPool {
    clients: Mutex<HashMap<Option<(String, SocketAddr)>, reqwest::blocking::Client>>,
}

impl LiveClientPool {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get_or_build(
        &self,
        pinned: Option<(String, SocketAddr)>,
    ) -> Result<reqwest::blocking::Client, String> {
        let mut guard = self
            .clients
            .lock()
            .map_err(|_| "LiveClientPool lock poisoned".to_string())?;
        if let Some(existing) = guard.get(&pinned) {
            return Ok(existing.clone());
        }
        let mut builder = reqwest::blocking::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(12))
            .pool_max_idle_per_host(8)
            .user_agent("BeetleBot/0.4 (+https://github.com/jaindeepak100/beetle)");
        if let Some((ref host, addr)) = pinned {
            builder = builder.resolve(host, addr);
        }
        let client = builder
            .build()
            .map_err(|e| format!("HTTP client error: {e}"))?;
        guard.insert(pinned, client.clone());
        Ok(client)
    }
}

pub fn is_blocked_ip(ip: IpAddr, allow_localhost: bool) -> bool {
    if allow_localhost && ip.is_loopback() {
        return false;
    }
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, _, _] = v4.octets();
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_multicast()
                || v4.is_unspecified()
                || a == 0
                || (a == 100 && (64..=127).contains(&b))
                || a >= 224
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_blocked_ip(IpAddr::V4(v4), allow_localhost);
            }
            let seg0 = v6.segments()[0];
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (seg0 & 0xfe00) == 0xfc00
                || (seg0 & 0xffc0) == 0xfe80
        }
    }
}

/// Resolve DNS, enforce SSRF IP blocklist on EVERY returned address, and return
/// the validated `(Url, Option<(hostname, SocketAddr)>)` so `reqwest` can pin
/// the exact validated IP and prevent TOCTOU DNS-rebinding attacks.
pub fn resolve_and_validate_url(
    raw_url: &str,
    allow_localhost: bool,
) -> Result<(url::Url, Option<(String, SocketAddr)>), String> {
    let parsed = url::Url::parse(raw_url).map_err(|e| format!("Invalid URL {raw_url}: {e}"))?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err(format!("Blocked URL protocol: {}", parsed.scheme()));
    }
    let host_raw = parsed
        .host_str()
        .ok_or_else(|| format!("URL missing host: {raw_url}"))?
        .to_lowercase();
    let host = host_raw.trim_start_matches('[').trim_end_matches(']');

    if !allow_localhost
        && (host == "localhost" || host.ends_with(".localhost") || host.ends_with(".internal"))
    {
        return Err(format!("Blocked host (SSRF guard): {host}"));
    }

    let port = parsed.port_or_known_default().unwrap_or(80);
    if let Ok(ip) = host.parse::<IpAddr>() {
        if is_blocked_ip(ip, allow_localhost) {
            return Err(format!("Blocked private/reserved IP (SSRF guard): {ip}"));
        }
        return Ok((parsed, None));
    }

    let addrs: Vec<SocketAddr> = (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("DNS lookup failed for {host}: {e}"))?
        .collect();
    if addrs.is_empty() {
        return Err(format!("DNS returned no addresses for {host}"));
    }
    for addr in &addrs {
        if is_blocked_ip(addr.ip(), allow_localhost) {
            return Err(format!(
                "Blocked resolved IP {} for host {host} (SSRF guard)",
                addr.ip()
            ));
        }
    }
    Ok((parsed, Some((host.to_string(), addrs[0]))))
}

pub fn assert_safe_url(raw_url: &str, allow_localhost: bool) -> Result<url::Url, String> {
    resolve_and_validate_url(raw_url, allow_localhost).map(|(u, _)| u)
}

pub fn discover_static_html(root_dir: &Path, max_pages: usize) -> (Vec<PathBuf>, BTreeSet<String>) {
    let mut files = Vec::new();
    for entry in WalkDir::new(root_dir)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            !name.starts_with('.') && name != "node_modules"
        })
        .flatten()
    {
        if files.len() >= max_pages {
            break;
        }
        if entry.file_type().is_file() {
            if let Some(ext) = entry.path().extension() {
                if ext == "html" {
                    files.push(entry.into_path());
                }
            }
        }
    }

    let mut sitemap_urls = BTreeSet::new();
    if let Ok(entries) = fs::read_dir(root_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("sitemap") && name.ends_with(".xml") {
                if let Ok(xml) = fs::read_to_string(entry.path()) {
                    if xml.contains("<sitemapindex") {
                        continue;
                    }
                    for cap in LOC_RE.captures_iter(&xml) {
                        if let Some(m) = cap.get(1) {
                            sitemap_urls.insert(m.as_str().trim().to_string());
                        }
                    }
                }
            }
        }
    }

    (files, sitemap_urls)
}

pub fn file_to_route_path(root: &Path, file: &Path) -> String {
    let rel = file
        .strip_prefix(root)
        .unwrap_or(file)
        .to_string_lossy()
        .replace('\\', "/");
    if rel == "index.html" {
        "/".to_string()
    } else if let Some(stripped) = rel.strip_suffix("/index.html") {
        format!("/{stripped}")
    } else if let Some(stripped) = rel.strip_suffix(".html") {
        format!("/{stripped}")
    } else {
        format!("/{rel}")
    }
}

pub fn read_static_page(root: &Path, file: &Path, base_url: &str) -> Option<PagePayload> {
    let html = fs::read_to_string(file).ok()?;
    let route_path = file_to_route_path(root, file);
    let clean_base = base_url.trim_end_matches('/');
    let url = if route_path == "/" {
        format!("{clean_base}/")
    } else {
        format!("{clean_base}{route_path}")
    };
    let mut hasher = Sha256::new();
    hasher.update(html.as_bytes());
    let content_hash = hex::encode(hasher.finalize());
    let rel_file = file
        .strip_prefix(root)
        .unwrap_or(file)
        .to_string_lossy()
        .replace('\\', "/");

    Some(PagePayload {
        route_id: format!("route:{route_path}"),
        url,
        path: route_path.clone(),
        html,
        content_hash,
        source_type: SourceType::Build,
        status_code: Some(200),
        redirect_chain: Vec::new(),
        response_headers: BTreeMap::new(),
        source_location: Some(SourceLocation {
            kind: "artifact".to_string(),
            file: Some(rel_file),
            line: None,
            route: Some(route_path),
        }),
    })
}

/// SSRF-hardened, DNS-pinned live HTTP page fetcher using a pooled keep-alive client.
pub fn fetch_safe_live_page_pooled(
    pool: &LiveClientPool,
    target_url: &str,
    base_url: &str,
    allow_localhost: bool,
) -> Result<PagePayload, String> {
    let mut current = target_url.to_string();
    let mut redirect_chain = Vec::new();

    for hop in 0..=5 {
        let (_parsed, pinned) = resolve_and_validate_url(&current, allow_localhost)?;
        let client = pool.get_or_build(pinned)?;
        let resp = client
            .get(&current)
            .send()
            .map_err(|e| format!("HTTP fetch failed for {current}: {e}"))?;
        let status = resp.status().as_u16();
        if (300..400).contains(&status) {
            if let Some(loc) = resp.headers().get("location").and_then(|v| v.to_str().ok()) {
                let next = url::Url::parse(&current)
                    .and_then(|u| u.join(loc))
                    .map_err(|e| format!("Invalid redirect URL {loc}: {e}"))?
                    .to_string();
                redirect_chain.push(format!("{status} {current} -> {next}"));
                current = next;
                if hop == 5 {
                    return Err(format!("Exceeded max redirects (5) from {target_url}"));
                }
                continue;
            }
        }
        let mut response_headers = BTreeMap::new();
        for (name, val) in resp.headers() {
            if let Ok(v) = val.to_str() {
                response_headers.insert(name.as_str().to_ascii_lowercase(), v.to_string());
            }
        }
        let html = read_bounded_text(resp)
            .map_err(|e| format!("Failed reading body for {current}: {e}"))?;
        let route_path = normalize_route_path(&current, base_url);
        let mut hasher = Sha256::new();
        hasher.update(html.as_bytes());
        let content_hash = hex::encode(hasher.finalize());
        return Ok(PagePayload {
            route_id: format!("route:{route_path}"),
            url: current,
            path: route_path.clone(),
            html,
            content_hash,
            source_type: SourceType::Live,
            status_code: Some(status),
            redirect_chain,
            response_headers,
            source_location: Some(SourceLocation {
                kind: "route".to_string(),
                file: None,
                line: None,
                route: Some(route_path),
            }),
        });
    }

    Err(format!("Failed to fetch {target_url}"))
}

pub fn fetch_safe_live_page(
    target_url: &str,
    base_url: &str,
    allow_localhost: bool,
) -> Result<PagePayload, String> {
    let pool = LiveClientPool::new();
    fetch_safe_live_page_pooled(&pool, target_url, base_url, allow_localhost)
}

/// Fetch and parse remote `{origin}/robots.txt` using the DNS-pinned keep-alive pool (follows redirects).
pub fn fetch_remote_robots_rules(
    pool: &LiveClientPool,
    seed_url: &str,
    allow_localhost: bool,
) -> Option<RobotsRules> {
    let parsed = url::Url::parse(seed_url).ok()?;
    let robots_url = parsed.join("/robots.txt").ok()?;
    let body = fetch_safe_text_with_redirects(pool, robots_url.as_str(), allow_localhost)?;
    let rules = RobotsRules::parse(&body);
    if rules.is_empty() {
        None
    } else {
        Some(rules)
    }
}

/// Discover URLs from remote `{origin}/sitemap.xml` using the DNS-pinned keep-alive pool (follows redirects).
pub fn fetch_remote_sitemap_urls(
    pool: &LiveClientPool,
    seed_url: &str,
    allow_localhost: bool,
    max_urls: usize,
) -> BTreeSet<String> {
    let mut urls = BTreeSet::new();
    let Ok(parsed) = url::Url::parse(seed_url) else {
        return urls;
    };
    let Ok(sitemap_url) = parsed.join("/sitemap.xml") else {
        return urls;
    };

    let Some(root_xml) = fetch_safe_text_with_redirects(pool, sitemap_url.as_str(), allow_localhost)
    else {
        return urls;
    };

    if root_xml.contains("<sitemapindex") {
        let child_sitemaps: Vec<String> = LOC_RE
            .captures_iter(&root_xml)
            .filter_map(|c| c.get(1).map(|m| m.as_str().trim().to_string()))
            .take(15)
            .collect();
        for child in child_sitemaps {
            if urls.len() >= max_urls {
                break;
            }
            if let Some(child_xml) = fetch_safe_text_with_redirects(pool, &child, allow_localhost) {
                for cap in LOC_RE.captures_iter(&child_xml) {
                    if urls.len() >= max_urls {
                        break;
                    }
                    if let Some(m) = cap.get(1) {
                        urls.insert(m.as_str().trim().to_string());
                    }
                }
            }
        }
    } else {
        for cap in LOC_RE.captures_iter(&root_xml) {
            if urls.len() >= max_urls {
                break;
            }
            if let Some(m) = cap.get(1) {
                urls.insert(m.as_str().trim().to_string());
            }
        }
    }

    urls
}

/// Persistent NDJSON worker for `--render-cmd`.
/// Launches the external browser renderer ONCE per crawl and streams `{"url":"..."}\n` -> `{"html":"..."}\n`
/// across pages instead of spawning Node + Chromium per URL.
pub struct PersistentRenderer {
    cmd_str: String,
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl PersistentRenderer {
    pub fn spawn(render_cmd: &str) -> Result<Self, String> {
        let parts = split_command_args(render_cmd);
        if parts.is_empty() {
            return Err("Empty --render-cmd command".to_string());
        }
        let mut child = Command::new(&parts[0])
            .args(&parts[1..])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| format!("Failed spawning persistent renderer `{render_cmd}`: {e}"))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "Failed opening renderer stdin".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "Failed opening renderer stdout".to_string())?;
        Ok(Self {
            cmd_str: render_cmd.to_string(),
            child,
            stdin,
            stdout: BufReader::new(stdout),
        })
    }

    pub fn render_page(
        &mut self,
        target_url: &str,
        base_url: &str,
        allow_localhost: bool,
    ) -> Result<PagePayload, String> {
        assert_safe_url(target_url, allow_localhost)?;
        let req_line = serde_json::json!({ "url": target_url }).to_string();
        writeln!(self.stdin, "{req_line}")
            .and_then(|_| self.stdin.flush())
            .map_err(|e| format!("Renderer `{}` write error: {e}", self.cmd_str))?;

        let mut raw_buf = Vec::new();
        let max_line = MAX_RESPONSE_BYTES as u64;
        let mut limited = (&mut self.stdout).take(max_line + 1);
        let n = limited
            .read_until(b'\n', &mut raw_buf)
            .map_err(|e| format!("Renderer `{}` read error: {e}", self.cmd_str))?;
        if n == 0 {
            return Err(format!("Renderer `{}` exited unexpectedly", self.cmd_str));
        }
        if raw_buf.len() > MAX_RESPONSE_BYTES as usize {
            return Err(format!(
                "Renderer `{}` output exceeded {} bytes limit",
                self.cmd_str, MAX_RESPONSE_BYTES
            ));
        }
        let line = String::from_utf8_lossy(&raw_buf).into_owned();

        let trimmed = line.trim();
        let html = if let Ok(v) = serde_json::from_str::<serde_json::Value>(trimmed) {
            if let Some(err) = v.get("error").and_then(|e| e.as_str()) {
                return Err(format!("Renderer error for {target_url}: {err}"));
            }
            v.get("html")
                .and_then(|h| h.as_str())
                .unwrap_or("")
                .to_string()
        } else {
            trimmed.to_string()
        };

        let route_path = normalize_route_path(target_url, base_url);
        let mut hasher = Sha256::new();
        hasher.update(html.as_bytes());
        let content_hash = hex::encode(hasher.finalize());

        Ok(PagePayload {
            route_id: format!("route:{route_path}"),
            url: target_url.to_string(),
            path: route_path.clone(),
            html,
            content_hash,
            source_type: SourceType::Browser,
            status_code: Some(200),
            redirect_chain: Vec::new(),
            response_headers: BTreeMap::new(),
            source_location: Some(SourceLocation {
                kind: "route".to_string(),
                file: None,
                line: None,
                route: Some(route_path),
            }),
        })
    }
}

impl Drop for PersistentRenderer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// One-shot convenience wrapper around `--render-cmd` (spawns a single invocation).
pub fn render_with_external_cmd(
    render_cmd: &str,
    target_url: &str,
    base_url: &str,
    allow_localhost: bool,
) -> Result<PagePayload, String> {
    let mut worker = PersistentRenderer::spawn(render_cmd)?;
    worker.render_page(target_url, base_url, allow_localhost)
}
