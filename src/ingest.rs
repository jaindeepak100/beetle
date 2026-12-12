use crate::ir::{normalize_route_path, SourceLocation, SourceType};
use once_cell::sync::Lazy;
use regex::Regex;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::net::{IpAddr, SocketAddr, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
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
    pub response_headers: BTreeMap<String, String>,
    pub source_location: Option<SourceLocation>,
}

/// Parse `Disallow:` path prefixes for `User-agent: *` from a `robots.txt` file.
pub fn parse_robots_disallow(content: &str) -> Vec<String> {
    let mut disallows = Vec::new();
    let mut in_wildcard = false;
    for raw_line in content.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim();
            if key == "user-agent" {
                in_wildcard = val == "*";
            } else if key == "disallow" && in_wildcard && !val.is_empty() {
                disallows.push(val.to_string());
            }
        }
    }
    disallows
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

    if allow_localhost && host == "localhost" {
        let pinned = SocketAddr::new(IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), port);
        return Ok((parsed, Some((host.to_string(), pinned))));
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

fn build_pinned_client(
    pinned: Option<&(String, SocketAddr)>,
) -> Result<reqwest::blocking::Client, String> {
    let mut builder = reqwest::blocking::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(12))
        .user_agent("BeetleBot/0.2 (+https://github.com/jaindeepak100/beetle)");
    if let Some((host, addr)) = pinned {
        builder = builder.resolve(host, *addr);
    }
    builder
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))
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

/// SSRF-hardened, DNS-pinned live HTTP page fetcher.
/// Re-validates and pins the resolved IP on every redirect hop to prevent TOCTOU DNS rebinding.
pub fn fetch_safe_live_page(
    target_url: &str,
    base_url: &str,
    allow_localhost: bool,
) -> Result<PagePayload, String> {
    let mut current = target_url.to_string();
    let mut redirect_chain = Vec::new();

    for hop in 0..=5 {
        let (_parsed, pinned) = resolve_and_validate_url(&current, allow_localhost)?;
        let client = build_pinned_client(pinned.as_ref())?;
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

/// Discover URLs from a remote `{origin}/sitemap.xml` (supporting `<urlset>` and 1-level `<sitemapindex>`)
/// using DNS-pinned SSRF-guarded requests.
pub fn fetch_remote_sitemap_urls(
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

    let fetch_xml = |target: &str| -> Option<String> {
        let (_u, pinned) = resolve_and_validate_url(target, allow_localhost).ok()?;
        let client = build_pinned_client(pinned.as_ref()).ok()?;
        let resp = client.get(target).send().ok()?;
        if !resp.status().is_success() {
            return None;
        }
        resp.text().ok()
    };

    let Some(root_xml) = fetch_xml(sitemap_url.as_str()) else {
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
            if let Some(child_xml) = fetch_xml(&child) {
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

/// Opt-in external JS/SPA render hook (`--render-cmd`).
/// Validates the target URL with Beetle's SSRF guard first, then invokes the user-provided
/// command (e.g. `node ./render-spa.mjs`) piping `{"url":"..."}` on stdin and reading
/// the post-hydration HTML from stdout.
pub fn render_with_external_cmd(
    render_cmd: &str,
    target_url: &str,
    base_url: &str,
    allow_localhost: bool,
) -> Result<PagePayload, String> {
    assert_safe_url(target_url, allow_localhost)?;

    let parts: Vec<&str> = render_cmd.split_whitespace().collect();
    if parts.is_empty() {
        return Err("Empty --render-cmd command".to_string());
    }

    let mut child = Command::new(parts[0])
        .args(&parts[1..])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed spawning render command `{render_cmd}`: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        let payload = serde_json::json!({ "url": target_url }).to_string();
        let _ = stdin.write_all(payload.as_bytes());
    }

    let output = child
        .wait_with_output()
        .map_err(|e| format!("Failed waiting for render command `{render_cmd}`: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "Render command `{render_cmd}` failed for {target_url}: {}",
            stderr.trim()
        ));
    }

    let html = String::from_utf8_lossy(&output.stdout).to_string();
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
