#!/usr/bin/env node
/**
 * Beetle CLI wrapper for npx / npm.
 *
 * Resolution order:
 *   1. Local cargo build (`target/release/beetle`)
 *   2. Bundled platform binary (`native/beetle-<platform>-<arch>`)
 *   3. Cached prebuilt binary (`~/.beetle/bin/beetle-v<version>-<platform>-<arch>`)
 *   4. Auto-download prebuilt binary from GitHub Releases on first run
 */
import { spawnSync } from "node:child_process";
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
  const url = `https://github.com/jaindeepak100/beetle/releases/download/v${version}/${assetName}`;
  try {
    const resp = await fetch(url, { redirect: "follow" });
    if (resp.ok) {
      fs.mkdirSync(cacheDir, { recursive: true });
      const buf = Buffer.from(await resp.arrayBuffer());
      fs.writeFileSync(cachedBin, buf);
      if (process.platform !== "win32") {
        fs.chmodSync(cachedBin, 0o755);
      }
      bin = cachedBin;
    }
  } catch {
    // Offline or release asset unavailable — fall through to helpful install message
  }
}

if (!bin) {
  console.error(
    [
      `Beetle native binary (${assetName}) was not found locally or at GitHub Releases v${version}.`,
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
