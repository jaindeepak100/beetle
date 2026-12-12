use crate::ir::{normalize_route_path, SourceLocation, SourceType};
use once_cell::sync::Lazy;
use regex::Regex;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs;
use std::net::{IpAddr, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::time::Duration;
use walkdir::WalkDir;

static LOC_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)<loc>\s*([^<\s]+)\s*</loc>").unwrap());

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
    pub source_location: Option<SourceLocation>,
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

pub fn assert_safe_url(raw_url: &str, allow_localhost: bool) -> Result<url::Url, String> {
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

    if let Ok(ip) = host.parse::<IpAddr>() {
        if is_blocked_ip(ip, allow_localhost) {
            return Err(format!("Blocked private/reserved IP (SSRF guard): {ip}"));
        }
        return Ok(parsed);
    }

    if allow_localhost && host == "localhost" {
        return Ok(parsed);
    }

    let port = parsed.port_or_known_default().unwrap_or(80);
    let addrs = (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("DNS lookup failed for {host}: {e}"))?;
    let mut found = false;
    for addr in addrs {
        found = true;
        if is_blocked_ip(addr.ip(), allow_localhost) {
            return Err(format!(
                "Blocked resolved IP {} for host {host} (SSRF guard)",
                addr.ip()
            ));
        }
    }
    if !found {
        return Err(format!("DNS returned no addresses for {host}"));
    }
    Ok(parsed)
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
        source_location: Some(SourceLocation {
            kind: "artifact".to_string(),
            file: Some(rel_file),
            line: None,
            route: Some(route_path),
        }),
    })
}

pub fn fetch_safe_live_page(
    target_url: &str,
    base_url: &str,
    allow_localhost: bool,
) -> Result<PagePayload, String> {
    let client = reqwest::blocking::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(12))
        .user_agent("BeetleBot/0.2 (+https://github.com/jaindeepak100/beetle)")
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let mut current = target_url.to_string();
    let mut redirect_chain = Vec::new();

    for hop in 0..=5 {
        assert_safe_url(&current, allow_localhost)?;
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
        let html = resp
            .text()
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
