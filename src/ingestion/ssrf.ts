import dns from "node:dns/promises";
import net from "node:net";

function isPrivateIPv4(ip: string): boolean {
  const parts = ip.split(".").map((x) => Number.parseInt(x, 10));
  if (parts.length !== 4 || parts.some((n) => Number.isNaN(n) || n < 0 || n > 255)) {
    return true;
  }
  const [a, b] = parts as [number, number, number, number];
  if (a === 0 || a === 10 || a === 127) return true;
  if (a === 169 && b === 254) return true; // link-local / cloud metadata (169.254.169.254)
  if (a === 172 && b >= 16 && b <= 31) return true;
  if (a === 192 && b === 168) return true;
  if (a === 100 && b >= 64 && b <= 127) return true; // CGNAT
  if (a >= 224) return true; // multicast / reserved
  return false;
}

function isPrivateIPv6(ip: string): boolean {
  const norm = ip.toLowerCase();
  if (norm === "::1" || norm === "::") return true;
  if (norm.startsWith("fc") || norm.startsWith("fd")) return true; // unique local
  if (norm.startsWith("fe8") || norm.startsWith("fe9") || norm.startsWith("fea") || norm.startsWith("feb")) {
    return true; // link-local
  }
  if (norm.startsWith("::ffff:")) {
    return isPrivateIPv4(norm.slice(7));
  }
  return false;
}

export function isBlockedIp(ip: string, allowLocalhost = false): boolean {
  if (allowLocalhost && (ip === "127.0.0.1" || ip === "::1")) {
    return false;
  }
  const kind = net.isIP(ip);
  if (kind === 4) return isPrivateIPv4(ip);
  if (kind === 6) return isPrivateIPv6(ip);
  return true;
}

export async function assertSafeUrl(
  rawUrl: string,
  options: { allowLocalhost?: boolean } = {},
): Promise<URL> {
  let parsed: URL;
  try {
    parsed = new URL(rawUrl);
  } catch {
    throw new Error(`Invalid URL: ${rawUrl}`);
  }

  if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
    throw new Error(`Blocked URL protocol: ${parsed.protocol}`);
  }

  const rawHost = parsed.hostname.toLowerCase();
  const host =
    rawHost.startsWith("[") && rawHost.endsWith("]") ? rawHost.slice(1, -1) : rawHost;
  if (!options.allowLocalhost && (host === "localhost" || host.endsWith(".localhost") || host.endsWith(".internal"))) {
    throw new Error(`Blocked host (SSRF guard): ${host}`);
  }

  if (net.isIP(host)) {
    if (isBlockedIp(host, options.allowLocalhost)) {
      throw new Error(`Blocked private/reserved IP (SSRF guard): ${host}`);
    }
    return parsed;
  }

  if (options.allowLocalhost && host === "localhost") {
    return parsed;
  }

  // DNS lookup guard against DNS rebinding to private/metadata IPs
  const records = await dns.lookup(host, { all: true });
  if (!records.length) {
    throw new Error(`DNS resolution returned no addresses for ${host}`);
  }
  for (const rec of records) {
    if (isBlockedIp(rec.address, options.allowLocalhost)) {
      throw new Error(`Blocked resolved IP ${rec.address} for host ${host} (SSRF guard)`);
    }
  }
  return parsed;
}
