#!/usr/bin/env node
/**
 * Beetle CLI wrapper for npx / npm.
 *
 * Resolution order:
 *   1. Local cargo build (`target/release/beetle`)
 *   2. Bundled platform binary (`native/beetle-<platform>-<arch>`)
 *   3. Cached prebuilt binary (`~/.beetle/bin/beetle-v<version>-<platform>-<arch>`)
 *   4. Auto-download prebuilt binary from GitHub Releases + mandatory SHA-256 verification
 *      against `checksums.sha256` before setting executable permissions.
 */
import { spawnSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const pkg = JSON.parse(fs.readFileSync(path.resolve(__dirname, "../package.json"), "utf8"));
const version = pkg.version;
const ext = process.platform === "win32" ? ".exe" : "";
const assetName = `beetle-${process.platform}-${process.arch}${ext}`;
const cacheDir = path.join(os.homedir(), ".beetle", "bin");
const cachedBin = path.join(cacheDir, `beetle-v${version}-${process.platform}-${process.arch}${ext}`);

const candidates = [
  path.resolve(__dirname, `../../target/release/beetle${ext}`),
  path.resolve(__dirname, `../native/${assetName}`),
  cachedBin,
];

let bin = candidates.find((p) => fs.existsSync(p));

if (!bin) {
  const baseUrl = `https://github.com/jaindeepak100/beetle/releases/download/v${version}`;
  try {
    const [binResp, sumResp] = await Promise.all([
      fetch(`${baseUrl}/${assetName}`, { redirect: "follow" }),
      fetch(`${baseUrl}/checksums.sha256`, { redirect: "follow" }),
    ]);

    if (binResp.ok && sumResp.ok) {
      const buf = Buffer.from(await binResp.arrayBuffer());
      const checksumsText = await sumResp.text();
      const expectedLine = checksumsText
        .split(/\r?\n/)
        .map((l) => l.trim())
        .find((l) => l.endsWith(` ${assetName}`) || l.endsWith(` *${assetName}`));

      if (!expectedLine) {
        console.error(
          `Security error: checksums.sha256 for v${version} does not contain an entry for ${assetName}. Refusing to execute unverified binary.`,
        );
        process.exit(1);
      }

      const expectedHash = expectedLine.split(/\s+/)[0].toLowerCase();
      if (!/^[0-9a-f]{64}$/.test(expectedHash)) {
        console.error(
          `Security error: malformed SHA-256 digest in checksums.sha256 for ${assetName}. Refusing to execute.`,
        );
        process.exit(1);
      }
      const actualHash = crypto.createHash("sha256").update(buf).digest("hex").toLowerCase();
      if (actualHash !== expectedHash) {
        console.error(
          `Security error: SHA-256 mismatch for ${assetName} (expected ${expectedHash}, got ${actualHash}). Refusing to execute binary.`,
        );
        process.exit(1);
      }

      fs.mkdirSync(cacheDir, { recursive: true });
      const tmpBin = `${cachedBin}.${process.pid}.${Date.now()}.tmp`;
      fs.writeFileSync(tmpBin, buf);
      if (process.platform !== "win32") {
        fs.chmodSync(tmpBin, 0o755);
      }
      fs.renameSync(tmpBin, cachedBin);
      bin = cachedBin;
    }
  } catch {
    // Offline or release asset unavailable — fall through to clear install instructions
  }
}

if (!bin) {
  console.error(
    [
      `Beetle native binary (${assetName}) was not found locally or verified from GitHub Releases v${version}.`,
      "Install from source in seconds with Rust:",
      "  cargo install --git https://github.com/jaindeepak100/beetle --locked",
      "Or build inside this repo:",
      "  cargo build --release",
    ].join("\n"),
  );
  process.exit(1);
}

const res = spawnSync(bin, process.argv.slice(2), { stdio: "inherit" });
process.exit(res.status ?? 1);
