import crypto from "node:crypto";
import type { PagePayload } from "../ir/types.js";
import { normalizeRoutePath } from "../ir/graph.js";
import { assertSafeUrl } from "./ssrf.js";

export interface HttpFetchOptions {
  allowLocalhost?: boolean;
  timeoutMs?: number;
  maxRedirects?: number;
  maxBodyBytes?: number;
  userAgent?: string;
}

export async function fetchSafePage(
  targetUrl: string,
  baseUrl: string,
  options: HttpFetchOptions = {},
): Promise<PagePayload> {
  const timeoutMs = options.timeoutMs ?? 12_000;
  const maxRedirects = options.maxRedirects ?? 5;
  const maxBodyBytes = options.maxBodyBytes ?? 5 * 1024 * 1024;
  const userAgent = options.userAgent ?? "BeetleBot/0.1 (+https://github.com/beetle-qa)";

  const redirectChain: string[] = [];
  let currentUrl = targetUrl;

  for (let hop = 0; hop <= maxRedirects; hop++) {
    await assertSafeUrl(currentUrl, { allowLocalhost: options.allowLocalhost });
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), timeoutMs);
    let res: Response;
    try {
      res = await fetch(currentUrl, {
        method: "GET",
        redirect: "manual",
        signal: controller.signal,
        headers: { "user-agent": userAgent, accept: "text/html,application/xhtml+xml,*/*;q=0.8" },
      });
    } finally {
      clearTimeout(timer);
    }

    if (res.status >= 300 && res.status < 400) {
      const loc = res.headers.get("location");
      if (!loc) break;
      const nextUrl = new URL(loc, currentUrl).toString();
      redirectChain.push(`${res.status} ${currentUrl} -> ${nextUrl}`);
      currentUrl = nextUrl;
      if (hop === maxRedirects) {
        throw new Error(`Exceeded maxRedirects (${maxRedirects}) starting from ${targetUrl}`);
      }
      continue;
    }

    const buf = Buffer.from(await res.arrayBuffer());
    if (buf.byteLength > maxBodyBytes) {
      throw new Error(`Response body exceeded ${maxBodyBytes} bytes for ${currentUrl}`);
    }
    const html = buf.toString("utf8");
    const routePath = normalizeRoutePath(currentUrl, baseUrl);
    const contentHash = crypto.createHash("sha256").update(html).digest("hex");

    return {
      routeId: `route:${routePath}`,
      url: currentUrl,
      path: routePath,
      html,
      contentHash,
      sourceType: "live",
      statusCode: res.status,
      redirectChain: redirectChain.length ? redirectChain : undefined,
      sourceLocation: { kind: "route", route: routePath },
    };
  }

  throw new Error(`Failed to fetch ${targetUrl}`);
}
