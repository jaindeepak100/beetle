import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import type { PagePayload } from "../ir/types.js";

export interface StaticDiscoveryResult {
  htmlFiles: string[];
  sitemapUrls: Set<string>;
}

function walkHtmlFiles(dir: string, out: string[], maxPages: number): void {
  if (out.length >= maxPages) return;
  let entries: fs.Dirent[];
  try {
    entries = fs.readdirSync(dir, { withFileTypes: true });
  } catch {
    return;
  }
  entries.sort((a, b) => a.name.localeCompare(b.name));
  for (const entry of entries) {
    if (out.length >= maxPages) return;
    if (entry.name.startsWith(".") || entry.name === "node_modules") continue;
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      walkHtmlFiles(full, out, maxPages);
    } else if (entry.isFile() && entry.name.endsWith(".html")) {
      out.push(full);
    }
  }
}

export function parseSitemapsInDir(rootDir: string): Set<string> {
  const urls = new Set<string>();
  let entries: fs.Dirent[];
  try {
    entries = fs.readdirSync(rootDir, { withFileTypes: true });
  } catch {
    return urls;
  }
  const locRe = /<loc>\s*([^<\s]+)\s*<\/loc>/gi;
  for (const entry of entries) {
    if (!entry.isFile() || !entry.name.startsWith("sitemap") || !entry.name.endsWith(".xml")) {
      continue;
    }
    try {
      const xml = fs.readFileSync(path.join(rootDir, entry.name), "utf8");
      if (xml.includes("<sitemapindex")) continue;
      let m: RegExpExecArray | null;
      while ((m = locRe.exec(xml)) !== null) {
        if (m[1]) urls.add(m[1].trim());
      }
    } catch {
      // Ignore malformed sitemap XML here (structural checker can flag if empty)
    }
  }
  return urls;
}

export function discoverStaticSite(rootDir: string, maxPages = 5000): StaticDiscoveryResult {
  const absRoot = path.resolve(rootDir);
  const htmlFiles: string[] = [];
  walkHtmlFiles(absRoot, htmlFiles, maxPages);
  const sitemapUrls = parseSitemapsInDir(absRoot);
  return { htmlFiles, sitemapUrls };
}

export function fileToRoutePath(absRoot: string, absFile: string): string {
  const rel = path.relative(absRoot, absFile).split(path.sep).join("/");
  if (rel === "index.html") return "/";
  if (rel.endsWith("/index.html")) return `/${rel.slice(0, -"/index.html".length)}`;
  if (rel.endsWith(".html")) return `/${rel.slice(0, -".html".length)}`;
  return `/${rel}`;
}

/**
 * Streaming generator: yields one HTML file at a time so memory stays O(1) per page.
 */
export function* streamStaticPages(
  rootDir: string,
  baseUrl: string,
  htmlFiles: string[],
): Generator<PagePayload> {
  const absRoot = path.resolve(rootDir);
  const cleanBase = baseUrl.replace(/\/+$/, "");

  for (const absFile of htmlFiles) {
    let html: string;
    try {
      html = fs.readFileSync(absFile, "utf8");
    } catch {
      continue;
    }
    const routePath = fileToRoutePath(absRoot, absFile);
    const url = routePath === "/" ? `${cleanBase}/` : `${cleanBase}${routePath}`;
    const contentHash = crypto.createHash("sha256").update(html).digest("hex");
    yield {
      routeId: `route:${routePath}`,
      url,
      path: routePath,
      html,
      contentHash,
      sourceType: "build",
      statusCode: 200,
      sourceLocation: {
        kind: "artifact",
        file: path.relative(absRoot, absFile),
        route: routePath,
      },
    };
  }
}
