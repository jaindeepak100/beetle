mod contract;
use crate::ir::{create_finding, DetectionMethod, Evidence, Finding, Severity, SourceType};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use url::Url;

const VIEWPORTS: [(&str, u32, u32); 3] = [
    ("desktop", 1280, 800),
    ("tablet", 768, 1024),
    ("mobile", 375, 812),
];

const CLS_INIT_SCRIPT: &str = r#"
window.__BEETLE_CLS__ = { value: 0, entries: [] };
try {
  const po = new PerformanceObserver((list) => {
    for (const entry of list.getEntries()) {
      if (!entry.hadRecentInput) {
        window.__BEETLE_CLS__.value += entry.value;
        const sources = (entry.sources || [])
          .map((s) => (s.node && s.node.tagName ? s.node.tagName.toLowerCase() + (s.node.id ? '#' + s.node.id : '') : ''))
          .filter(Boolean);
        window.__BEETLE_CLS__.entries.push({ value: entry.value, sources });
      }
    }
  });
  po.observe({ type: 'layout-shift', buffered: true });
} catch (e) {}
"#;

const RUNTIME_AUDIT_JS: &str = r#"
(async () => {
  try { await document.fonts.ready; } catch (e) {}
  const failedFonts = [];
  if (document.fonts) {
    for (const f of Array.from(document.fonts)) {
      if (f.status === 'error') {
        failedFonts.push({ family: f.family, weight: f.weight, style: f.style });
      }
    }
  }
  const brokenImages = [];
  for (const img of Array.from(document.querySelectorAll('img'))) {
    const cs = getComputedStyle(img);
    if (cs.display === 'none' || cs.visibility === 'hidden') continue;
    if (img.complete && img.naturalWidth === 0) {
      brokenImages.push({
        src: img.getAttribute('src') || '(missing src)',
        alt: img.getAttribute('alt') || '',
        selector: img.id ? '#' + img.id : 'img[src="' + (img.getAttribute('src') || '').slice(0, 60) + '"]'
      });
    }
  }
  const styles = {};
  const h1 = document.querySelector('h1');
  if (h1) {
    const cs = getComputedStyle(h1);
    styles.h1 = cs.fontFamily.split(',')[0].trim() + '|' + cs.fontSize + '|' + cs.color;
  }
  const btn = document.querySelector('main button, button');
  if (btn) {
    const cs = getComputedStyle(btn);
    styles.button = cs.fontFamily.split(',')[0].trim() + '|' + cs.fontSize + '|' + cs.backgroundColor + '|' + cs.borderRadius;
  }
  const cls = window.__BEETLE_CLS__ || { value: 0, entries: [] };
  return JSON.stringify({ failedFonts, brokenImages: brokenImages.slice(0, 15), styles, cls });
})()
"#;

const RESPONSIVE_AUDIT_JS: &str = r#"
(() => {
  const docEl = document.documentElement;
  const overflowPx = docEl.scrollWidth - docEl.clientWidth;
  const clipped = [];
  for (const el of Array.from(document.querySelectorAll('h1, h2, h3, p, a, button, span')).slice(0, 400)) {
    const cs = getComputedStyle(el);
    if (cs.display === 'none' || cs.visibility === 'hidden') continue;
    if (cs.overflowX === 'hidden' && cs.textOverflow !== 'ellipsis' && el.scrollWidth > el.clientWidth + 6 && el.clientWidth > 20) {
      const txt = (el.textContent || '').trim();
      if (txt.length > 3) {
        clipped.push({
          selector: el.id ? '#' + el.id : el.tagName.toLowerCase(),
          text: txt.slice(0, 40),
          overflowPx: el.scrollWidth - el.clientWidth
        });
      }
    }
  }
  function visibleClippedRect(el, r) {
    let left = r.left, top = r.top, right = r.right, bottom = r.bottom;
    let p = el.parentElement;
    while (p && p !== document.documentElement) {
      const pcs = getComputedStyle(p);
      if (/(hidden|auto|scroll|clip)/.test(pcs.overflowX + ' ' + pcs.overflowY)) {
        const pr = p.getBoundingClientRect();
        if (/(hidden|auto|scroll|clip)/.test(pcs.overflowX)) {
          left = Math.max(left, pr.left);
          right = Math.min(right, pr.right);
        }
        if (/(hidden|auto|scroll|clip)/.test(pcs.overflowY)) {
          top = Math.max(top, pr.top);
          bottom = Math.min(bottom, pr.bottom);
        }
      }
      p = p.parentElement;
    }
    return { left, top, right, bottom, width: Math.max(0, right - left), height: Math.max(0, bottom - top) };
  }
  const overlaps = [];
  const controls = Array.from(document.querySelectorAll("button, a[href], input:not([type='hidden'])"))
    .filter(el => {
      const cs = getComputedStyle(el);
      return cs.display !== 'none' && cs.visibility !== 'hidden' && Number(cs.opacity) !== 0
        && (!el.checkVisibility || el.checkVisibility({opacityProperty:true, visibilityProperty:true}));
    })
    // Compare painted line fragments. Empty space inside a wrapped link's
    // bounding box can legitimately contain a neighbouring link.
    .map(el => ({el, rects: Array.from(el.getClientRects(), r => visibleClippedRect(el,r))
      .filter(r => r.width > 4 && r.height > 4)}))
    .filter(item => item.rects.length)
    .slice(0, 120)
    .flatMap(({el, rects}) => rects.map(r => ({el,r})));
  for (let i = 0; i < controls.length; i++) {
    const { el: a, r: ra } = controls[i];
    for (let j = i + 1; j < controls.length; j++) {
      const { el: b, r: rb } = controls[j];
      if (a.contains(b) || b.contains(a)) continue;
      const ix = Math.max(0, Math.min(ra.right, rb.right) - Math.max(ra.left, rb.left));
      const iy = Math.max(0, Math.min(ra.bottom, rb.bottom) - Math.max(ra.top, rb.top));
      const interArea = ix * iy;
      const minArea = Math.min(ra.width * ra.height, rb.width * rb.height);
      if (minArea > 0 && interArea / minArea > 0.25) {
        overlaps.push({
          a: a.id ? '#' + a.id : a.tagName.toLowerCase(),
          b: b.id ? '#' + b.id : b.tagName.toLowerCase(),
          overlapPct: Math.round((interArea / minArea) * 100)
        });
        break;
      }
    }
    if (overlaps.length >= 5) break;
  }

  // Mobile/desktop header height measurement
  const hdrEl = document.querySelector('header');
  const headerHeight = hdrEl ? Math.round(hdrEl.getBoundingClientRect().height) : 0;

  // Zero-Node WCAG 2.2 AA accessibility checks
  const unnamedControls = [];
  const smallTargets = [];
  const lowContrast = [];
  const parseRgb = (s) => {
    const m = (s || '').match(/rgba?\((\d+),\s*(\d+),\s*(\d+)(?:,\s*([\d.]+))?\)/);
    if (!m) return null;
    const a = m[4] === undefined ? 1 : parseFloat(m[4]);
    return { r: +m[1], g: +m[2], b: +m[3], a };
  };
  const lum = (c) => {
    const f = (v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4); };
    return 0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b);
  };
  const effectiveBg = (el) => {
    let cur = el;
    while (cur && cur.nodeType === 1) {
      const bg = parseRgb(getComputedStyle(cur).backgroundColor);
      if (bg && bg.a >= 0.85) return bg;
      cur = cur.parentElement;
    }
    return { r: 255, g: 255, b: 255, a: 1 };
  };
  for (const el of Array.from(document.querySelectorAll('a[href], button:not([disabled])')).slice(0, 120)) {
    const r = el.getBoundingClientRect();
    if (r.width <= 0 || r.height <= 0) continue;
    const cs = getComputedStyle(el);
    if (cs.visibility === 'hidden' || cs.display === 'none') continue;
    const txt = (el.innerText || el.textContent || '').trim();
    const aria = (el.getAttribute('aria-label') || el.getAttribute('title') || '').trim();
    const imgAlt = el.querySelector('img[alt]:not([alt=""])');
    if (!txt && !aria && !imgAlt && unnamedControls.length < 5) {
      unnamedControls.push(el.id ? '#' + el.id : el.tagName.toLowerCase());
    }
    if (window.innerWidth < 600 && (r.width < 24 || r.height < 24) && smallTargets.length < 5) {
      smallTargets.push({ sel: el.id ? '#' + el.id : el.tagName.toLowerCase(), w: Math.round(r.width), h: Math.round(r.height) });
    }
    if (txt.length >= 2 && lowContrast.length < 5) {
      const fg = parseRgb(cs.color);
      const bg = effectiveBg(el);
      if (fg && bg) {
        const l1 = Math.max(lum(fg), lum(bg));
        const l2 = Math.min(lum(fg), lum(bg));
        const ratio = (l1 + 0.05) / (l2 + 0.05);
        const fs = parseFloat(cs.fontSize) || 14;
        const fw = parseInt(cs.fontWeight, 10) || 400;
        const isLarge = fs >= 24 || (fs >= 18.66 && fw >= 700);
        const minRatio = isLarge ? 3.0 : 4.5;
        if (ratio < minRatio - 0.1) {
          lowContrast.push({ sel: el.id ? '#' + el.id : el.tagName.toLowerCase(), text: txt.slice(0, 24), ratio: Math.round(ratio * 100) / 100, min: minRatio });
        }
      }
    }
  }

  return JSON.stringify({ overflowPx, clipped: clipped.slice(0, 5), overlaps, headerHeight, unnamedControls, smallTargets, lowContrast });
})()
"#;

const INTERACTION_AUDIT_JS: &str = r#"
(async () => {
  const skipWords = /delete|remove|logout|sign out|pay|purchase|checkout|submit|buy|download|export|print|copy/i;
  const els = Array.from(document.querySelectorAll('button:not([disabled]), [role="tab"], [role="button"]'));
  const deadControls = [];
  const discoveredLinks = [];
  const origHref = location.href;
  let tested = 0;

  function snapshotScrolls() {
    let sum = window.scrollX + window.scrollY;
    for (const sc of document.querySelectorAll('*')) {
      if (sc.scrollLeft || sc.scrollTop) sum += sc.scrollLeft + sc.scrollTop;
    }
    return sum;
  }

  for (const el of els) {
    if (tested >= 8) break;
    // A closed details subtree may retain cached geometry in Chromium.
    if (el.closest('[inert],[aria-disabled="true"]') || el.matches(':disabled')) continue;
    if (el.checkVisibility && !el.checkVisibility({visibilityProperty:true, opacityProperty:true})) continue;
    const cs = getComputedStyle(el);
    const r = el.getBoundingClientRect();
    if (cs.display === 'none' || cs.visibility === 'hidden' || r.width < 4 || r.height < 4) continue;
    if (el.tagName === 'BUTTON' && (el.getAttribute('type') || '').toLowerCase() === 'submit') continue;
    const label = (el.getAttribute('aria-label') || el.textContent || '').replace(/\s+/g, ' ').trim();
    if (skipWords.test(label)) continue;
    tested++;

    const urlBefore = location.href;
    const scrollBefore = snapshotScrolls();
    let mutations = 0;
    const mo = new MutationObserver((m) => { mutations += m.length; });
    mo.observe(document.documentElement, { subtree: true, childList: true, attributes: true, characterData: true });
    try { el.click(); } catch (e) {}
    await new Promise((res) => setTimeout(res, 150));
    mo.disconnect();

    const scrollChanged = snapshotScrolls() !== scrollBefore;
    if (location.href !== urlBefore) {
      discoveredLinks.push(location.pathname);
      if (location.href !== origHref) {
        try { history.back(); await new Promise((res) => setTimeout(res, 120)); } catch (e) {}
      }
    } else if (mutations === 0 && !scrollChanged) {
      deadControls.push({
        label: label.slice(0, 60) || el.tagName.toLowerCase(),
        selector: el.id ? '#' + el.id : el.tagName.toLowerCase()
      });
    }
  }

  for (const a of Array.from(document.querySelectorAll('a[href]')).slice(0, 20)) {
    const h = a.getAttribute('href') || '';
    if (h.startsWith('/') && !h.startsWith('//')) {
      discoveredLinks.push(h.split('#')[0].split('?')[0] || '/');
    }
  }
  return JSON.stringify({ deadControls, discoveredLinks });
})()
"#;

/// Auto-discover Chrome / Chromium / Edge / Brave or Playwright-cached Chromium on macOS, Linux, or Windows.
pub fn find_chrome_binary() -> Result<PathBuf, String> {
    if let Ok(env_path) = std::env::var("BEETLE_CHROME_PATH") {
        let p = PathBuf::from(&env_path);
        if p.exists() {
            return Ok(p);
        }
    }

    let candidates: &[&str] = &[
        // macOS
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
        "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
        "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        // Linux
        "/usr/bin/google-chrome",
        "/usr/bin/google-chrome-stable",
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
        "/usr/bin/microsoft-edge",
        // Windows
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
    ];
    for c in candidates {
        let p = PathBuf::from(c);
        if p.exists() {
            return Ok(p);
        }
    }

    // Fallback: check Playwright's cached Chromium (zero Node.js needed!)
    if let Ok(home) = std::env::var("HOME") {
        for base in [
            PathBuf::from(&home).join("Library/Caches/ms-playwright"),
            PathBuf::from(&home).join(".cache/ms-playwright"),
        ] {
            if let Ok(entries) = fs::read_dir(&base) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name.starts_with("chromium") {
                        for rel in [
                            "chrome-mac/Chromium.app/Contents/MacOS/Chromium",
                            "chrome-mac-arm64/Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing",
                            "chrome-headless-shell-mac-arm64/chrome-headless-shell",
                            "chrome-headless-shell-mac-x64/chrome-headless-shell",
                            "chrome-linux/chrome",
                            "chrome-headless-shell-linux64/chrome-headless-shell",
                        ] {
                            let cand = entry.path().join(rel);
                            if cand.exists() {
                                return Ok(cand);
                            }
                        }
                    }
                }
            }
        }
    }

    Err("No Chrome/Chromium binary found. Install Chrome/Chromium or set BEETLE_CHROME_PATH.".to_string())
}

/// Zero-dependency RFC 6455 WebSocket client over `std::net::TcpStream` for local Chrome CDP (`ws://127.0.0.1`).
struct MinimalWsClient {
    stream: TcpStream,
}

impl MinimalWsClient {
    fn connect(ws_url: &str) -> Result<Self, String> {
        let parsed = Url::parse(ws_url).map_err(|e| format!("Invalid WS URL {ws_url}: {e}"))?;
        let host = parsed.host_str().unwrap_or("127.0.0.1");
        let port = parsed.port().unwrap_or(80);
        let path = parsed.path();

        let mut stream = TcpStream::connect((host, port))
            .map_err(|e| format!("Failed connecting to CDP WS {host}:{port}: {e}"))?;
        let _ = stream.set_read_timeout(Some(Duration::from_secs(20)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));

        let handshake = format!(
            "GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
        );
        stream
            .write_all(handshake.as_bytes())
            .map_err(|e| format!("WS handshake write failed: {e}"))?;

        let mut header_buf = Vec::new();
        let mut byte = [0u8; 1];
        while !header_buf.ends_with(b"\r\n\r\n") {
            stream
                .read_exact(&mut byte)
                .map_err(|e| format!("WS handshake read failed: {e}"))?;
            header_buf.push(byte[0]);
            if header_buf.len() > 8192 {
                return Err("WS handshake header too large".to_string());
            }
        }
        let header_str = String::from_utf8_lossy(&header_buf);
        if !header_str.contains("101") {
            return Err(format!("WS upgrade rejected: {}", header_str.lines().next().unwrap_or("")));
        }

        Ok(Self { stream })
    }

    fn send_text(&mut self, text: &str) -> Result<(), String> {
        let payload = text.as_bytes();
        let mask_key: [u8; 4] = [0x37, 0xfa, 0x21, 0x3d];
        let mut frame = Vec::with_capacity(payload.len() + 14);
        frame.push(0x81); // FIN + Text
        if payload.len() < 126 {
            frame.push(0x80 | (payload.len() as u8));
        } else if payload.len() < 65536 {
            frame.push(0x80 | 126);
            frame.extend_from_slice(&(payload.len() as u16).to_be_bytes());
        } else {
            frame.push(0x80 | 127);
            frame.extend_from_slice(&(payload.len() as u64).to_be_bytes());
        }
        frame.extend_from_slice(&mask_key);
        for (i, &b) in payload.iter().enumerate() {
            frame.push(b ^ mask_key[i % 4]);
        }
        self.stream
            .write_all(&frame)
            .map_err(|e| format!("WS send failed: {e}"))
    }

    fn read_text(&mut self) -> Result<String, String> {
        let mut full = Vec::new();
        loop {
            let mut hdr = [0u8; 2];
            self.stream
                .read_exact(&mut hdr)
                .map_err(|e| format!("WS read header failed: {e}"))?;
            let fin = (hdr[0] & 0x80) != 0;
            let opcode = hdr[0] & 0x0f;
            let masked = (hdr[1] & 0x80) != 0;
            let mut len = (hdr[1] & 0x7f) as usize;
            if len == 126 {
                let mut b = [0u8; 2];
                self.stream.read_exact(&mut b).map_err(|e| format!("WS len16: {e}"))?;
                len = u16::from_be_bytes(b) as usize;
            } else if len == 127 {
                let mut b = [0u8; 8];
                self.stream.read_exact(&mut b).map_err(|e| format!("WS len64: {e}"))?;
                let raw_len = u64::from_be_bytes(b);
                if raw_len > MAX_WS_FRAME_BYTES as u64 {
                    return Err(format!("WS frame too large: {raw_len} bytes"));
                }
                len = raw_len as usize;
            }
            if len > MAX_WS_FRAME_BYTES {
                return Err(format!("WS frame too large: {len} bytes"));
            }
            let mut mask = [0u8; 4];
            if masked {
                self.stream.read_exact(&mut mask).map_err(|e| format!("WS mask: {e}"))?;
            }
            let mut data = vec![0u8; len];
            if len > 0 {
                self.stream.read_exact(&mut data).map_err(|e| format!("WS payload: {e}"))?;
            }
            if masked {
                for (i, b) in data.iter_mut().enumerate() {
                    *b ^= mask[i % 4];
                }
            }
            if opcode == 0x08 {
                return Err("CDP WebSocket closed".to_string());
            }
            if opcode == 0x09 {
                // RFC 6455 §5.5.3: Pong must echo Ping payload (masked from client)
                let plen = data.len().min(125);
                let mut pong = Vec::with_capacity(6 + plen);
                pong.push(0x8A);
                pong.push(0x80 | (plen as u8));
                pong.extend_from_slice(&[0u8; 4]);
                pong.extend_from_slice(&data[..plen]);
                let _ = self.stream.write_all(&pong);
                continue;
            }
            if opcode == 0x01 || opcode == 0x00 {
                full.extend_from_slice(&data);
                if fin {
                    return String::from_utf8(full).map_err(|e| format!("WS UTF-8: {e}"));
                }
            }
        }
    }
}

const MAX_WS_FRAME_BYTES: usize = 64 * 1024 * 1024;
static CHROME_PROFILE_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

struct ChromeGuard {
    child: Child,
    profile_dir: PathBuf,
}

impl Drop for ChromeGuard {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.profile_dir);
    }
}

struct CdpClient {
    ws: MinimalWsClient,
    next_id: u64,
    failed_assets: Vec<Value>,
    console_errors: Vec<Value>,
    _chrome: ChromeGuard,
}

impl CdpClient {
    fn launch() -> Result<Self, String> {
        let bin = find_chrome_binary()?;
        let seq = CHROME_PROFILE_SEQ.fetch_add(1, Ordering::Relaxed);
        let profile_dir = std::env::temp_dir().join(format!("beetle-chrome-{}-{seq}", std::process::id()));
        let _ = fs::create_dir_all(&profile_dir);

        let is_shell = bin
            .file_name()
            .map(|n| n.to_string_lossy().contains("headless-shell"))
            .unwrap_or(false);

        let mut cmd = Command::new(&bin);
        if !is_shell {
            cmd.arg("--headless=new");
        }
        if std::env::var("CI").is_ok() {
            cmd.args(["--no-sandbox", "--disable-dev-shm-usage"]);
        }
        cmd.args([
            "--remote-debugging-port=0",
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-gpu",
            "--disable-extensions",
            "--disable-background-networking",
            &format!("--user-data-dir={}", profile_dir.display()),
            "about:blank",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());

        let child = cmd
            .spawn()
            .map_err(|e| {
                let _ = fs::remove_dir_all(&profile_dir);
                format!("Failed spawning Chrome ({}): {e}", bin.display())
            })?;
        // Guard immediately so any early `?` kills Chrome and deletes profile_dir
        let mut chrome_guard = ChromeGuard { child, profile_dir };

        let stderr = chrome_guard.child.stderr.take().ok_or("No stderr from Chrome")?;
        let (tx, rx) = std::sync::mpsc::channel::<u16>();
        thread::spawn(move || {
            let reader = BufReader::new(stderr);
            for l in reader.lines().take(200).flatten() {
                for prefix in ["ws://127.0.0.1:", "ws://[::1]:"] {
                    if let Some(idx) = l.find(prefix) {
                        let rest = &l[idx + prefix.len()..];
                        if let Some(slash) = rest.find('/') {
                            if let Ok(p) = rest[..slash].parse::<u16>() {
                                let _ = tx.send(p);
                                return;
                            }
                        }
                    }
                }
            }
        });
        let port = rx
            .recv_timeout(Duration::from_secs(10))
            .map_err(|_| "Chrome did not report a DevTools port on stderr within 10s".to_string())?;

        // Discover the initial page target WebSocket URL
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .map_err(|e| e.to_string())?;

        let mut page_ws_url: Option<String> = None;
        for _ in 0..10 {
            if let Ok(resp) = client.get(format!("http://127.0.0.1:{port}/json/list")).send() {
                if let Ok(targets) = resp.json::<Vec<Value>>() {
                    if let Some(ws) = targets.iter().find_map(|t| {
                        if t.get("type").and_then(|v| v.as_str()) == Some("page") {
                            t.get("webSocketDebuggerUrl").and_then(|v| v.as_str()).map(|s| s.to_string())
                        } else {
                            None
                        }
                    }) {
                        page_ws_url = Some(ws);
                        break;
                    }
                }
            }
            thread::sleep(Duration::from_millis(100));
        }

        let ws_url = page_ws_url.ok_or("No CDP page target found")?;
        let ws = MinimalWsClient::connect(&ws_url)?;
        let mut cdp = Self {
            ws,
            next_id: 1,
            failed_assets: Vec::new(),
            console_errors: Vec::new(),
            _chrome: chrome_guard,
        };

        cdp.send("Page.enable", json!({}))?;
        cdp.send("Network.enable", json!({}))?;
        cdp.send("Runtime.enable", json!({}))?;
        cdp.send("Page.addScriptToEvaluateOnNewDocument", json!({ "source": CLS_INIT_SCRIPT }))?;
        Ok(cdp)
    }

    fn record_event(&mut self, msg: &Value) {
        let method = msg.get("method").and_then(|v| v.as_str()).unwrap_or("");
        if method == "Network.responseReceived" {
            if let Some(resp) = msg.pointer("/params/response") {
                let status = resp.get("status").and_then(|v| v.as_u64()).unwrap_or(200);
                let url = resp.get("url").and_then(|v| v.as_str()).unwrap_or("");
                let rtype = msg.pointer("/params/type").and_then(|v| v.as_str()).unwrap_or("asset");
                if status >= 400 && !url.is_empty() {
                    self.failed_assets.push(json!({ "url": url, "status": status, "type": rtype }));
                }
            }
        } else if method == "Network.loadingFailed" {
            let err = msg.pointer("/params/errorText").and_then(|v| v.as_str()).unwrap_or("loadingFailed");
            let rtype = msg.pointer("/params/type").and_then(|v| v.as_str()).unwrap_or("asset");
            let canceled = msg.pointer("/params/canceled").and_then(|v| v.as_bool()).unwrap_or(false);
            if !canceled {
                self.failed_assets.push(json!({ "url": "(network-failed)", "status": 0, "type": rtype, "error": err }));
            }
        } else if method == "Runtime.exceptionThrown" {
            let text = msg
                .pointer("/params/exceptionDetails/exception/description")
                .or_else(|| msg.pointer("/params/exceptionDetails/text"))
                .and_then(|v| v.as_str())
                .unwrap_or("Uncaught JavaScript exception");
            let snippet: String = text.chars().take(240).collect();
            self.console_errors.push(json!({ "kind": "exception", "message": snippet }));
        } else if method == "Runtime.consoleAPICalled" {
            let level = msg.pointer("/params/type").and_then(|v| v.as_str()).unwrap_or("");
            if level == "error" {
                let parts: Vec<String> = msg
                    .pointer("/params/args")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|a| {
                                a.get("value")
                                    .and_then(|v| v.as_str())
                                    .or_else(|| a.get("description").and_then(|v| v.as_str()))
                                    .map(String::from)
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let joined = parts.join(" ");
                let snippet: String = if joined.is_empty() {
                    "console.error()".to_string()
                } else {
                    joined.chars().take(240).collect()
                };
                self.console_errors.push(json!({ "kind": "console.error", "message": snippet }));
            }
        }
    }

    fn send(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let id = self.next_id;
        self.next_id += 1;
        let payload = json!({ "id": id, "method": method, "params": params });
        self.ws.send_text(&payload.to_string())?;

        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            let raw = self.ws.read_text()?;
            let msg: Value = serde_json::from_str(&raw).map_err(|e| format!("Invalid CDP JSON: {e}"))?;
            if msg.get("id").and_then(|v| v.as_u64()) == Some(id) {
                if let Some(err) = msg.get("error") {
                    return Err(format!("CDP {method} error: {err}"));
                }
                return Ok(msg.get("result").cloned().unwrap_or(json!({})));
            }
            self.record_event(&msg);
        }
        Err(format!("CDP {method} timed out"))
    }

    fn eval_json(&mut self, expr: &str, await_promise: bool) -> Result<Value, String> {
        let res = self.send(
            "Runtime.evaluate",
            json!({
                "expression": expr,
                "returnByValue": true,
                "awaitPromise": await_promise
            }),
        )?;
        let s = res
            .pointer("/result/value")
            .and_then(|v| v.as_str())
            .ok_or_else(|| format!("Unexpected Runtime.evaluate result: {res}"))?;
        serde_json::from_str(s).map_err(|e| format!("Failed parsing eval JSON: {e}"))
    }

    /// Navigate and wait deterministically for `Page.loadEventFired` (draining network events along the way).
    fn navigate_and_wait_load(&mut self, url: &str, timeout: Duration) -> Result<(), String> {
        self.send("Page.navigate", json!({ "url": url }))?;
        let _ = self.ws.stream.set_read_timeout(Some(Duration::from_millis(250)));
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            match self.ws.read_text() {
                Ok(raw) => {
                    if let Ok(msg) = serde_json::from_str::<Value>(&raw) {
                        self.record_event(&msg);
                        if msg.get("method").and_then(|v| v.as_str()) == Some("Page.loadEventFired") {
                            break;
                        }
                    }
                }
                Err(_) => {
                    // Short read timeout — continue waiting until deadline or loadEventFired
                }
            }
        }
        let _ = self.ws.stream.set_read_timeout(Some(Duration::from_secs(20)));
        // Brief settle window for late hydration / CLS shifts
        thread::sleep(Duration::from_millis(120));
        Ok(())
    }

    /// Capture a PNG screenshot via CDP `Page.captureScreenshot` (pure Rust base64 decode, zero extra crates).
    fn capture_png(&mut self, dest: &Path) -> Result<(), String> {
        let res = self.send("Page.captureScreenshot", json!({ "format": "png" }))?;
        let b64 = res
            .get("data")
            .and_then(|v| v.as_str())
            .ok_or("CDP Page.captureScreenshot returned no data")?;
        let bytes = decode_base64(b64)?;
        if let Some(parent) = dest.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(dest, bytes).map_err(|e| format!("Write screenshot {} failed: {e}", dest.display()))
    }
}

fn decode_base64(input: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u8 = 0;
    for b in input.bytes() {
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\n' | b'\r' | b' ' => continue,
            _ => return Err("Invalid base64 byte in screenshot".to_string()),
        };
        buf = (buf << 6) | (val as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xff) as u8);
        }
    }
    Ok(out)
}

struct StaticServerGuard {
    stop: Arc<AtomicBool>,
    origin: String,
}

impl Drop for StaticServerGuard {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn mime_for(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase().as_str() {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

fn start_local_static_server(dir: &Path) -> Result<StaticServerGuard, String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("Bind static server failed: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let _ = listener.set_nonblocking(true);
    let stop = Arc::new(AtomicBool::new(false));
    let stop_clone = stop.clone();
    let root = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());

    thread::spawn(move || {
        while !stop_clone.load(Ordering::Relaxed) {
            if let Ok((mut stream, _)) = listener.accept() {
                // macOS may inherit the nonblocking listener flag. Large local
                // assets need bounded blocking writes to avoid truncated responses.
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
                let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
                let mut buf = [0u8; 2048];
                if let Ok(n) = stream.read(&mut buf) {
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let req_path = req
                        .lines()
                        .next()
                        .and_then(|l| l.split_whitespace().nth(1))
                        .unwrap_or("/")
                        .split('?')
                        .next()
                        .unwrap_or("/");
                    let rel = req_path.trim_start_matches('/');
                    let mut fp = if rel.is_empty() { root.join("index.html") } else { root.join(rel) };
                    if fp.is_dir() {
                        fp = fp.join("index.html");
                    } else if !fp.exists() {
                        let html_alt = root.join(format!("{rel}.html"));
                        if html_alt.is_file() {
                            fp = html_alt;
                        }
                    }
                    // Security: prevent directory traversal & symlink escapes outside static root
                    if let Ok(canon_fp) = fs::canonicalize(&fp) {
                        if canon_fp.starts_with(&root) && canon_fp.is_file() {
                            if let Ok(body) = fs::read(&canon_fp) {
                                let hdr = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                    mime_for(&canon_fp),
                                    body.len()
                                );
                                let _ = stream.write_all(hdr.as_bytes());
                                let _ = stream.write_all(&body);
                                continue;
                            }
                        }
                    }
                    let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\nConnection: close\r\n\r\nNot Found");
                }
            } else {
                thread::sleep(Duration::from_millis(15));
            }
        }
    });

    Ok(StaticServerGuard {
        stop,
        origin: format!("http://127.0.0.1:{port}"),
    })
}

fn template_key_for(route_path: &str) -> String {
    let segs: Vec<&str> = route_path.split('/').filter(|s| !s.is_empty()).collect();
    match segs.len() {
        0 => "tmpl:/".to_string(),
        1 => format!("tmpl:/{}", segs[0]),
        _ => format!("tmpl:/{}/:slug", segs[0]),
    }
}

#[allow(clippy::too_many_arguments)]
fn visual_finding(
    rule_id: &str,
    severity: Severity,
    subject: &str,
    title: String,
    description: String,
    route: &str,
    selector: Option<String>,
    observed_value: Option<Value>,
    remediation: &str,
    template_id: &str,
) -> Finding {
    create_finding(
        rule_id,
        severity,
        DetectionMethod::Deterministic,
        subject,
        title,
        description,
        vec![Evidence {
            route: Some(route.to_string()),
            selector,
            excerpt: None,
            observed_value,
            source_type: Some(SourceType::Browser),
            source_location: None,
            observation_id: None,
        }],
        vec![route.to_string()],
        vec![],
        vec![template_id.to_string()],
        Some(remediation.to_string()),
        "beetle:visual",
    )
}

/// Run Beetle's native pure-Rust CDP visual & runtime auditor (zero Node.js, zero Playwright).
pub fn run_native_visual_audit(
    static_dir: Option<&Path>,
    seed_urls: &[String],
    max_routes: usize,
    screenshots_dir: Option<&Path>,
    allow_localhost: bool,
) -> Result<Vec<Finding>, String> {
    let mut server_guard: Option<StaticServerGuard> = None;
    let origin: String;
    let mut queue: VecDeque<String> = VecDeque::new();

    if let Some(first) = seed_urls.first() {
        for u in seed_urls {
            crate::ingest::assert_safe_url(u, allow_localhost)?;
        }
        let parsed = Url::parse(first).map_err(|e| format!("Invalid URL {first}: {e}"))?;
        origin = match parsed.port() {
            Some(p) => format!("{}://{}:{p}", parsed.scheme(), parsed.host_str().unwrap_or("")),
            None => format!("{}://{}", parsed.scheme(), parsed.host_str().unwrap_or("")),
        };
        for u in seed_urls {
            if let Ok(pu) = Url::parse(u) {
                let p = if pu.path().is_empty() { "/" } else { pu.path() }.to_string();
                if !queue.contains(&p) {
                    queue.push_back(p);
                }
            }
        }
    } else if let Some(dir) = static_dir {
        let srv = start_local_static_server(dir)?;
        origin = srv.origin.clone();
        server_guard = Some(srv);
        for entry in walkdir::WalkDir::new(dir).into_iter().flatten() {
            if entry.file_type().is_file() && entry.path().extension().and_then(|e| e.to_str()) == Some("html") {
                if let Ok(rel) = entry.path().strip_prefix(dir) {
                    let mut p = format!("/{}", rel.to_string_lossy().replace('\\', "/"));
                    if p == "/index.html" {
                        p = "/".to_string();
                    } else if p.ends_with("/index.html") {
                        p.truncate(p.len() - "/index.html".len());
                    }
                    if !queue.contains(&p) {
                        queue.push_back(p);
                    }
                }
            }
        }
        if queue.is_empty() {
            queue.push_back("/".to_string());
        }
    } else {
        return Err("Provide either a static directory or --url for `beetle visual`.".to_string());
    }

    let mut contract = if server_guard.is_some() {
        contract::LayoutContract::load(&mut queue, max_routes)?
    } else {
        None
    };
    let mut cdp = CdpClient::launch()?;
    let mut findings = Vec::new();
    let mut visited = BTreeSet::new();
    let mut component_styles: BTreeMap<String, Vec<(String, String, String)>> = BTreeMap::new();
    let mut mobile_header_heights: Vec<(String, String, i64)> = Vec::new();
    let mut captured_shots: Vec<(String, String, String)> = Vec::new();

    while let Some(route_path) = queue.pop_front() {
        if visited.len() >= max_routes {
            break;
        }
        if !visited.insert(route_path.clone()) {
            continue;
        }
        let tmpl = template_key_for(&route_path);
        let target_url = format!("{origin}{route_path}");
        cdp.failed_assets.clear();
        cdp.console_errors.clear();

        // 1. Navigate at desktop viewport and wait deterministically for Page.loadEventFired
        let _ = cdp.send(
            "Emulation.setDeviceMetricsOverride",
            json!({ "width": 1280, "height": 800, "deviceScaleFactor": 1, "mobile": false }),
        );
        let _ = cdp.navigate_and_wait_load(&target_url, Duration::from_secs(12));

        // 2. Runtime assets, console errors, fonts, broken images, computed styles, CLS
        let rt = cdp.eval_json(RUNTIME_AUDIT_JS, true).unwrap_or(json!({}));

        for cerr in cdp.console_errors.iter().take(10) {
            let kind = cerr.get("kind").and_then(|v| v.as_str()).unwrap_or("error");
            let msg = cerr.get("message").and_then(|v| v.as_str()).unwrap_or("Runtime JS error");
            let short: String = msg.chars().take(100).collect();
            findings.push(visual_finding(
                "runtime_console_error",
                Severity::P0,
                &format!("{route_path}::console::{short}"),
                format!("Runtime JS {kind} on {route_path}: {short}"),
                format!("Browser emitted a runtime {kind} on {route_path}: {msg}"),
                &route_path,
                None,
                Some(cerr.clone()),
                "Fix the uncaught JavaScript exception or failing client-side code path before shipping.",
                &tmpl,
            ));
        }

        for asset in cdp.failed_assets.iter().take(20) {
            let a_url = asset.get("url").and_then(|v| v.as_str()).unwrap_or("");
            if a_url == target_url {
                continue;
            }
            let status = asset.get("status").and_then(|v| v.as_u64()).unwrap_or(0);
            let rtype = asset.get("type").and_then(|v| v.as_str()).unwrap_or("asset");
            findings.push(visual_finding(
                "failed_runtime_asset",
                Severity::P1,
                &format!("{route_path}::{a_url}"),
                format!("Failed runtime {rtype} asset ({status}) on {route_path}"),
                format!("Browser failed to load {rtype} {a_url} (status={status}) on {route_path}."),
                &route_path,
                None,
                Some(asset.clone()),
                "Fix the broken CDN/asset URL, CORS headers, or build asset path.",
                &tmpl,
            ));
        }

        if let Some(fonts) = rt.get("failedFonts").and_then(|v| v.as_array()) {
            for f in fonts {
                let fam = f.get("family").and_then(|v| v.as_str()).unwrap_or("unknown");
                findings.push(visual_finding(
                    "failed_webfont_load",
                    Severity::P2,
                    &format!("{route_path}::font::{fam}"),
                    format!("Webfont \"{fam}\" failed to load on {route_path}"),
                    format!("@font-face \"{fam}\" reported status=\"error\" in document.fonts."),
                    &route_path,
                    None,
                    Some(f.clone()),
                    "Verify font URL, CORS headers, and WOFF2 preload paths.",
                    &tmpl,
                ));
            }
        }

        if let Some(imgs) = rt.get("brokenImages").and_then(|v| v.as_array()) {
            for img in imgs {
                let src = img.get("src").and_then(|v| v.as_str()).unwrap_or("");
                let sel = img.get("selector").and_then(|v| v.as_str()).map(|s| s.to_string());
                findings.push(visual_finding(
                    "broken_runtime_image",
                    Severity::P1,
                    &format!("{route_path}::img::{src}"),
                    format!("Broken rendered image (naturalWidth=0) on {route_path}"),
                    format!("Image \"{src}\" finished loading with naturalWidth === 0 on {route_path}."),
                    &route_path,
                    sel,
                    Some(img.clone()),
                    "Ensure the image URL returns HTTP 200 with a valid image payload.",
                    &tmpl,
                ));
            }
        }

        if let Some(styles_obj) = rt.get("styles").and_then(|v| v.as_object()) {
            for (comp, sig) in styles_obj {
                if let Some(sig_str) = sig.as_str() {
                    component_styles
                        .entry(comp.clone())
                        .or_default()
                        .push((route_path.clone(), tmpl.clone(), sig_str.to_string()));
                }
            }
        }

        let cls_val = rt.pointer("/cls/value").and_then(|v| v.as_f64()).unwrap_or(0.0);
        if cls_val > 0.10 {
            let sev = if cls_val > 0.25 { Severity::P1 } else { Severity::P2 };
            findings.push(visual_finding(
                "high_layout_shift",
                sev,
                &format!("{route_path}::cls"),
                format!("High Cumulative Layout Shift (CLS={cls_val:.3}) on {route_path}"),
                format!("Initial load CLS was {cls_val:.3} (thresholds: 0.10 good, 0.25 poor)."),
                &route_path,
                Some("body".to_string()),
                rt.get("cls").cloned(),
                "Set explicit width/height or aspect-ratio on images/embeds and reserve space for async banners.",
                &tmpl,
            ));
        }

        // 3. Multi-viewport responsive layout audit (Desktop, Tablet, Mobile)
        for &(vp_name, w, h) in &VIEWPORTS {
            let _ = cdp.send(
                "Emulation.setDeviceMetricsOverride",
                json!({ "width": w, "height": h, "deviceScaleFactor": 1, "mobile": w < 600 }),
            );
            thread::sleep(Duration::from_millis(80));
            let resp = cdp.eval_json(RESPONSIVE_AUDIT_JS, false).unwrap_or(json!({}));

            if let Some(ss_dir) = screenshots_dir {
                let slug: String = route_path
                    .trim_matches('/')
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                    .collect();
                let name = if slug.is_empty() { "home".to_string() } else { slug };
                let fname = format!("{name}-{vp_name}.png");
                if cdp.capture_png(&ss_dir.join(&fname)).is_ok() {
                    captured_shots.push((route_path.clone(), vp_name.to_string(), fname));
                }
            }

            if w < 600 {
                let hdr_h = resp.get("headerHeight").and_then(|v| v.as_i64()).unwrap_or(0);
                if hdr_h > 0 {
                    mobile_header_heights.push((route_path.clone(), tmpl.clone(), hdr_h));
                }
                if let Some(st) = resp.get("smallTargets").and_then(|v| v.as_array()) {
                    if let Some(first) = st.first() {
                        let sel = first.get("sel").and_then(|v| v.as_str()).unwrap_or("control");
                        let tw = first.get("w").and_then(|v| v.as_i64()).unwrap_or(0);
                        let th = first.get("h").and_then(|v| v.as_i64()).unwrap_or(0);
                        findings.push(visual_finding(
                            "a11y_small_tap_target",
                            Severity::P2,
                            &format!("{route_path}::tap::{sel}"),
                            format!("Small mobile tap target ({tw}x{th}px < 24x24px) on {route_path}"),
                            format!("Interactive control {sel} measures {tw}x{th}px at mobile ({w}x{h}), failing WCAG 2.2 Target Size Minimum (24x24px)."),
                            &route_path,
                            Some(sel.to_string()),
                            Some(json!({ "count": st.len(), "sample": first })),
                            "Increase tap target padding/min-height to at least 24x24px (44x44px recommended on mobile).",
                            &tmpl,
                        ));
                    }
                }
            }

            if w >= 1000 {
                if let Some(uc) = resp.get("unnamedControls").and_then(|v| v.as_array()) {
                    if !uc.is_empty() {
                        findings.push(visual_finding(
                            "a11y_missing_accessible_name",
                            Severity::P1,
                            &format!("{route_path}::unnamed_controls"),
                            format!("{} interactive control(s) missing accessible name on {route_path}", uc.len()),
                            format!("Links or buttons ({:?}) have no visible text, aria-label, title, or img[alt] for screen readers.", uc),
                            &route_path,
                            Some("a, button".to_string()),
                            Some(json!(uc)),
                            "Add visible text or an aria-label attribute to icon-only buttons and links.",
                            &tmpl,
                        ));
                    }
                }
                if let Some(lc) = resp.get("lowContrast").and_then(|v| v.as_array()) {
                    if let Some(first) = lc.first() {
                        let ratio = first.get("ratio").and_then(|v| v.as_f64()).unwrap_or(0.0);
                        let min_r = first.get("min").and_then(|v| v.as_f64()).unwrap_or(4.5);
                        let txt = first.get("text").and_then(|v| v.as_str()).unwrap_or("");
                        findings.push(visual_finding(
                            "a11y_low_contrast",
                            Severity::P2,
                            &format!("{route_path}::contrast"),
                            format!("WCAG AA low contrast ({ratio}:1 < {min_r}:1) on \"{txt}\" at {route_path}"),
                            format!("{} interactive control(s) on {route_path} fail WCAG 2.2 AA contrast (e.g. \"{txt}\" at {ratio}:1).", lc.len()),
                            &route_path,
                            first.get("sel").and_then(|v| v.as_str()).map(|s| s.to_string()),
                            Some(json!(lc)),
                            "Darken foreground text or lighten background to meet >= 4.5:1 (or >= 3.0:1 for large text).",
                            &tmpl,
                        ));
                    }
                }
            }

            let overflow_px = resp.get("overflowPx").and_then(|v| v.as_i64()).unwrap_or(0);
            if overflow_px > 2 {
                findings.push(visual_finding(
                    "responsive_horizontal_overflow",
                    Severity::P1,
                    &format!("{route_path}::overflow::{vp_name}"),
                    format!("Horizontal overflow (+{overflow_px}px) at {vp_name} ({w}x{h}) on {route_path}"),
                    format!("Page overflows viewport horizontally by {overflow_px}px at {w}x{h}."),
                    &route_path,
                    Some("html".to_string()),
                    Some(json!({ "viewport": vp_name, "overflowPx": overflow_px })),
                    "Replace fixed pixel widths with responsive CSS (max-width: 100%, flex-wrap, grid minmax).",
                    &tmpl,
                ));
            }
            if let Some(clips) = resp.get("clipped").and_then(|v| v.as_array()) {
                for c in clips {
                    let sel = c.get("selector").and_then(|v| v.as_str()).unwrap_or("element");
                    let txt = c.get("text").and_then(|v| v.as_str()).unwrap_or("");
                    let ov = c.get("overflowPx").and_then(|v| v.as_i64()).unwrap_or(0);
                    findings.push(visual_finding(
                        "responsive_text_clipping",
                        Severity::P2,
                        &format!("{route_path}::clip::{vp_name}::{sel}"),
                        format!("Clipped text \"{txt}\" (+{ov}px) at {vp_name} on {route_path}"),
                        format!("Element {sel} clips text horizontally by {ov}px under overflow:hidden at {w}x{h}."),
                        &route_path,
                        Some(sel.to_string()),
                        Some(c.clone()),
                        "Allow wrapping (overflow-wrap: anywhere) or adjust container width at this breakpoint.",
                        &tmpl,
                    ));
                }
            }
            if let Some(ovs) = resp.get("overlaps").and_then(|v| v.as_array()) {
                for ov in ovs {
                    let a = ov.get("a").and_then(|v| v.as_str()).unwrap_or("el");
                    let b = ov.get("b").and_then(|v| v.as_str()).unwrap_or("el");
                    let pct = ov.get("overlapPct").and_then(|v| v.as_u64()).unwrap_or(0);
                    findings.push(visual_finding(
                        "responsive_element_overlap",
                        Severity::P1,
                        &format!("{route_path}::overlap::{vp_name}::{a}::{b}"),
                        format!("Overlapping interactive controls ({a} & {b}, {pct}%) at {vp_name} on {route_path}"),
                        format!("Interactive controls {a} and {b} overlap by {pct}% at {w}x{h}."),
                        &route_path,
                        Some(a.to_string()),
                        Some(ov.clone()),
                        "Fix flex/grid spacing or absolute positioning so controls do not collide at smaller viewports.",
                        &tmpl,
                    ));
                }
            }
        }

        if let Some(checks) = &mut contract {
            checks.audit(&mut cdp, &route_path, &mut findings)?;
        }

        // 4. Dead interaction detection + JS-driven route discovery
        let _ = cdp.send(
            "Emulation.setDeviceMetricsOverride",
            json!({ "width": 1280, "height": 800, "deviceScaleFactor": 1, "mobile": false }),
        );
        let inter = cdp.eval_json(INTERACTION_AUDIT_JS, true).unwrap_or(json!({}));
        if let Some(dead) = inter.get("deadControls").and_then(|v| v.as_array()) {
            for d in dead {
                let lbl = d.get("label").and_then(|v| v.as_str()).unwrap_or("button");
                let sel = d.get("selector").and_then(|v| v.as_str()).unwrap_or("button");
                findings.push(visual_finding(
                    "dead_interactive_control",
                    Severity::P1,
                    &format!("{route_path}::dead::{sel}"),
                    format!("Dead interactive control \"{lbl}\" on {route_path}"),
                    format!("Clicking \"{lbl}\" ({sel}) produced zero DOM mutations and zero URL changes."),
                    &route_path,
                    Some(sel.to_string()),
                    Some(d.clone()),
                    "Wire up the click handler / state update or remove the non-functional control.",
                    &tmpl,
                ));
            }
        }
        if let Some(links) = inter.get("discoveredLinks").and_then(|v| v.as_array()) {
            for l in links {
                if let Some(p) = l.as_str() {
                    if !visited.contains(p) && !queue.iter().any(|q| q == p) {
                        queue.push_back(p.to_string());
                    }
                }
            }
        }
    }

    // 5. Cross-route computed-style CSS consistency audit
    for (comp, samples) in &component_styles {
        if samples.len() < 3 {
            continue;
        }
        let mut freq: BTreeMap<&str, usize> = BTreeMap::new();
        for (_, _, sig) in samples {
            *freq.entry(sig.as_str()).or_insert(0) += 1;
        }
        if let Some((&dom_sig, &dom_cnt)) = freq.iter().max_by_key(|(_, &c)| c) {
            if (dom_cnt as f64 / samples.len() as f64) >= 0.6 {
                for (route_p, tmpl_id, sig) in samples {
                    if sig != dom_sig {
                        findings.push(visual_finding(
                            "computed_style_outlier",
                            Severity::P2,
                            &format!("{route_p}::style::{comp}"),
                            format!("Computed CSS outlier on <{comp}> at {route_p}"),
                            format!("<{comp}> on {route_p} renders as \"{sig}\", diverging from the site majority \"{dom_sig}\" ({dom_cnt}/{} routes).", samples.len()),
                            route_p,
                            Some(comp.clone()),
                            Some(json!({ "observed": sig, "expected": dom_sig })),
                            &format!("Align <{comp}> typography/surface tokens on {route_p} with the shared design system."),
                            tmpl_id,
                        ));
                    }
                }
            }
        }
    }

    // 6. Cross-route mobile header height variance check (catches 83px vs 179px header drift)
    if mobile_header_heights.len() >= 3 {
        let min_h = mobile_header_heights.iter().map(|(_, _, h)| *h).min().unwrap_or(0);
        let max_h = mobile_header_heights.iter().map(|(_, _, h)| *h).max().unwrap_or(0);
        if max_h - min_h > 35 {
            if let Some((tall_route, tall_tmpl, _)) = mobile_header_heights.iter().max_by_key(|(_, _, h)| *h) {
                findings.push(visual_finding(
                    "mobile_header_height_variance",
                    Severity::P2,
                    &format!("mobile_hdr_var::{tall_tmpl}"),
                    format!("Mobile header height varies by {}px ({min_h}px–{max_h}px; tallest on {tall_route})", max_h - min_h),
                    format!("Across {} audited mobile routes, <header> height ranged from {min_h}px to {max_h}px (tallest: {tall_route}).", mobile_header_heights.len()),
                    tall_route,
                    Some("header".to_string()),
                    Some(json!({ "minPx": min_h, "maxPx": max_h, "spreadPx": max_h - min_h })),
                    "Unify mobile header wrapping with a single compact nav strip across all templates.",
                    tall_tmpl,
                ));
            }
        }
    }

    // 7. Side-by-side HTML Visual Review & Baseline Diff Report (when --screenshots is set)
    if let Some(ss_dir) = screenshots_dir {
        if !captured_shots.is_empty() {
            let base_dir = ss_dir.join("baseline");
            let mut cards = String::new();
            for (rpath, vp, fname) in &captured_shots {
                let cur_bytes = std::fs::read(ss_dir.join(fname)).unwrap_or_default();
                let base_path = base_dir.join(fname);
                let diff_badge = if base_path.exists() {
                    let base_bytes = std::fs::read(&base_path).unwrap_or_default();
                    if base_bytes == cur_bytes {
                        "<span style=\"background:#065f46;color:#fff;padding:2px 8px;border-radius:999px;font-size:11px;\">MATCH</span>".to_string()
                    } else {
                        format!(
                            "<span style=\"background:#b45309;color:#fff;padding:2px 8px;border-radius:999px;font-size:11px;\">CHANGED</span><div style=\"margin-top:8px;font-size:11px;color:#94a3b8;\">Baseline:</div><img src=\"baseline/{fname}\" style=\"width:100%;border-radius:6px;border:1px solid #334155;margin-top:4px;\" loading=\"lazy\" />"
                        )
                    }
                } else {
                    "<span style=\"background:#1e293b;color:#94a3b8;padding:2px 8px;border-radius:999px;font-size:11px;\">CAPTURED</span>".to_string()
                };
                cards.push_str(&format!(
                    "<article style=\"background:#0f172a;border:1px solid #1e293b;border-radius:10px;padding:12px;\"><div style=\"display:flex;justify-content:space-between;align-items:center;margin-bottom:8px;gap:8px;\"><strong style=\"font-size:13px;color:#f8fafc;\">{rpath} ({vp})</strong>{diff_badge}</div><img src=\"{fname}\" style=\"width:100%;border-radius:6px;border:1px solid #334155;\" loading=\"lazy\" /></article>"
                ));
            }
            let gallery = format!(
                "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\" /><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\" /><title>Beetle Visual Report</title></head><body style=\"margin:0;background:#020617;color:#e2e8f0;font-family:Inter,system-ui,sans-serif;padding:24px;\"><h1 style=\"margin:0 0 6px;\">Beetle Visual Audit Gallery</h1><p style=\"color:#94a3b8;margin:0 0 20px;\">{} screenshots captured. Copy approved PNGs into <code>baseline/</code> for automatic visual change detection.</p><div style=\"display:grid;grid-template-columns:repeat(auto-fit,minmax(320px,1fr));gap:16px;\">{cards}</div></body></html>",
                captured_shots.len()
            );
            let _ = std::fs::write(ss_dir.join("index.html"), gallery);
        }
    }

    drop(server_guard);
    Ok(findings)
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PerfMetrics {
    pub url: String,
    pub path: String,
    pub viewport: String,
    pub ttfb_ms: f64,
    pub fcp_ms: f64,
    pub lcp_ms: f64,
    pub cls: f64,
    pub transfer_kb: f64,
    pub dom_nodes: usize,
    pub render_blocking_count: usize,
    pub speed_score: u8,
    pub flags: Vec<String>,
}

const PERF_AUDIT_JS: &str = r#"(() => new Promise(resolve => {
  let lcp = 0;
  let fcp = 0;
  let cls = 0;
  try {
    for (const e of performance.getEntriesByType('paint')) {
      if (e.name === 'first-contentful-paint') fcp = Math.max(fcp, e.startTime);
    }
  } catch {}
  try {
    const poLcp = new PerformanceObserver(list => {
      for (const e of list.getEntries()) lcp = Math.max(lcp, e.startTime || 0);
    });
    poLcp.observe({ type: 'largest-contentful-paint', buffered: true });
  } catch {}
  try {
    const poCls = new PerformanceObserver(list => {
      for (const e of list.getEntries()) {
        if (!e.hadRecentInput) cls += e.value || 0;
      }
    });
    poCls.observe({ type: 'layout-shift', buffered: true });
  } catch {}

  setTimeout(() => {
    const nav = performance.getEntriesByType('navigation')[0] || {};
    const ttfb = Math.max(0, (nav.responseStart || 0) - (nav.requestStart || nav.startTime || 0));
    const resources = performance.getEntriesByType('resource') || [];
    let bytes = Number(nav.transferSize || nav.encodedBodySize || 0);
    let renderBlocking = 0;
    for (const r of resources) {
      bytes += Number(r.transferSize || r.encodedBodySize || 0);
      if (r.renderBlockingStatus === 'blocking') renderBlocking += 1;
    }
    resolve(JSON.stringify({
      ttfb_ms: Math.round(ttfb * 10) / 10,
      fcp_ms: Math.round(fcp * 10) / 10,
      lcp_ms: Math.round((lcp || fcp || ttfb) * 10) / 10,
      cls: Math.round(cls * 10000) / 10000,
      transfer_kb: Math.round((bytes / 1024) * 10) / 10,
      dom_nodes: document.getElementsByTagName('*').length,
      render_blocking_count: renderBlocking
    }));
  }, 600);
}))()"#;

fn metric_subscore(val: f64, good: f64, poor: f64) -> f64 {
    if val <= good {
        100.0
    } else if val >= poor {
        0.0
    } else {
        100.0 * (1.0 - (val - good) / (poor - good))
    }
}

pub fn compute_speed_score(ttfb_ms: f64, fcp_ms: f64, lcp_ms: f64, cls: f64, transfer_kb: f64) -> u8 {
    let s_lcp = metric_subscore(lcp_ms, 1200.0, 4000.0);
    let s_ttfb = metric_subscore(ttfb_ms, 200.0, 1200.0);
    let s_fcp = metric_subscore(fcp_ms, 900.0, 3000.0);
    let s_cls = metric_subscore(cls, 0.05, 0.25);
    let s_kb = metric_subscore(transfer_kb, 150.0, 1500.0);
    let total = s_lcp * 0.35 + s_ttfb * 0.20 + s_fcp * 0.15 + s_cls * 0.15 + s_kb * 0.15;
    total.round().clamp(0.0, 100.0) as u8
}

/// Measure Core Web Vitals (TTFB, FCP, LCP, CLS, Transfer KB, Speed Score) via native zero-dep Chrome CDP.
pub fn run_native_perf_audit(
    urls: &[String],
    mobile: bool,
    throttle_4g: bool,
    allow_localhost: bool,
) -> Result<Vec<PerfMetrics>, String> {
    if urls.is_empty() {
        return Err("Provide at least one URL for `beetle perf`.".to_string());
    }
    for u in urls {
        crate::ingest::assert_safe_url(u, allow_localhost)?;
    }
    let mut cdp = CdpClient::launch()?;
    let _ = cdp.send("Network.enable", json!({}));
    let _ = cdp.send("Network.setCacheDisabled", json!({ "cacheDisabled": true }));
    let (w, h, dpr, vp_name) = if mobile {
        (390, 844, 2, if throttle_4g { "mobile-4g" } else { "mobile" })
    } else {
        (1280, 800, 1, if throttle_4g { "desktop-4g" } else { "desktop" })
    };
    let _ = cdp.send(
        "Emulation.setDeviceMetricsOverride",
        json!({ "width": w, "height": h, "deviceScaleFactor": dpr, "mobile": mobile }),
    );
    if mobile {
        let _ = cdp.send(
            "Emulation.setUserAgentOverride",
            json!({
                "userAgent": "Mozilla/5.0 (Linux; Android 13; Pixel 7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Mobile Safari/537.36"
            }),
        );
    }
    if throttle_4g {
        // Approximate Lighthouse Mobile Slow-4G: 1.6 Mbps down, 750 Kbps up, 150ms RTT, 4x CPU slowdown
        let _ = cdp.send(
            "Network.emulateNetworkConditions",
            json!({
                "offline": false,
                "latency": 150,
                "downloadThroughput": 200_000,
                "uploadThroughput": 93_750,
                "connectionType": "cellular4g"
            }),
        );
        let _ = cdp.send("Emulation.setCPUThrottlingRate", json!({ "rate": 4 }));
    }

    let mut out = Vec::new();
    for u in urls {
        let path = Url::parse(u)
            .map(|p| if p.path().is_empty() { "/" } else { p.path() }.to_string())
            .unwrap_or_else(|_| "/".to_string());
        cdp.navigate_and_wait_load(u, Duration::from_secs(20))
            .map_err(|e| format!("Navigation failed for {u}: {e}"))?;
        let v = cdp
            .eval_json(PERF_AUDIT_JS, true)
            .map_err(|e| format!("Perf probe failed on {u}: {e}"))?;
        let dom_nodes = v.get("dom_nodes").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
        if dom_nodes == 0 {
            return Err(format!("Page failed to render any DOM nodes on {u} (refusing to emit false 100/100 score)."));
        }
        let ttfb_ms = v.get("ttfb_ms").and_then(|x| x.as_f64()).unwrap_or(0.0);
        let fcp_ms = v.get("fcp_ms").and_then(|x| x.as_f64()).unwrap_or(0.0);
        let lcp_ms = v.get("lcp_ms").and_then(|x| x.as_f64()).unwrap_or(0.0);
        let cls = v.get("cls").and_then(|x| x.as_f64()).unwrap_or(0.0);
        let transfer_kb = v.get("transfer_kb").and_then(|x| x.as_f64()).unwrap_or(0.0);
        let render_blocking_count = v.get("render_blocking_count").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
        let speed_score = compute_speed_score(ttfb_ms, fcp_ms, lcp_ms, cls, transfer_kb);

        let mut flags = Vec::new();
        if ttfb_ms > 800.0 {
            flags.push(format!("slow_ttfb({ttfb_ms:.0}ms)"));
        }
        if lcp_ms > 2500.0 {
            flags.push(format!("slow_lcp({lcp_ms:.0}ms)"));
        }
        if cls > 0.10 {
            flags.push(format!("high_cls({cls:.3})"));
        }
        if transfer_kb > 500.0 {
            flags.push(format!("heavy_payload({transfer_kb:.0}KB)"));
        }
        if render_blocking_count > 2 {
            flags.push(format!("render_blocking({render_blocking_count})"));
        }

        out.push(PerfMetrics {
            url: u.clone(),
            path,
            viewport: vp_name.to_string(),
            ttfb_ms,
            fcp_ms,
            lcp_ms,
            cls,
            transfer_kb,
            dom_nodes,
            render_blocking_count,
            speed_score,
            flags,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn static_server_blocks_directory_traversal_and_serves_valid_root() {
        let tmp = tempfile::tempdir().unwrap();
        let pub_dir = tmp.path().join("public");
        fs::create_dir_all(&pub_dir).unwrap();
        fs::write(pub_dir.join("index.html"), "<h1>Safe</h1>").unwrap();
        fs::write(tmp.path().join("secret.txt"), "TOP_SECRET").unwrap();

        let srv = start_local_static_server(&pub_dir).unwrap();
        let addr = srv.origin.trim_start_matches("http://");

        // 1. Valid request -> 200 OK
        let mut s1 = TcpStream::connect(addr).unwrap();
        s1.write_all(b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
        let mut r1 = String::new();
        s1.read_to_string(&mut r1).unwrap();
        assert!(r1.starts_with("HTTP/1.1 200 OK") && r1.contains("<h1>Safe</h1>"));

        // 2. Traversal request -> 404 Not Found
        let mut s2 = TcpStream::connect(addr).unwrap();
        s2.write_all(b"GET /../secret.txt HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
        let mut r2 = String::new();
        s2.read_to_string(&mut r2).unwrap();
        assert!(r2.starts_with("HTTP/1.1 404 Not Found") && !r2.contains("TOP_SECRET"));
    }

    #[test]
    fn visual_audit_enforces_ssrf_guard_on_seed_urls() {
        let err = run_native_visual_audit(
            None,
            &["http://169.254.169.254/latest/meta-data/".to_string()],
            5,
            None,
            false,
        )
        .unwrap_err();
        assert!(err.contains("SSRF") || err.contains("Blocked"), "Unexpected err: {err}");
    }
}
