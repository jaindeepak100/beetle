#!/usr/bin/env node
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ext = process.platform === "win32" ? ".exe" : "";
const candidates = [
  path.resolve(__dirname, `../../target/release/beetle${ext}`),
  path.resolve(__dirname, `../native/beetle-${process.platform}-${process.arch}${ext}`),
];

const bin = candidates.find((p) => fs.existsSync(p));
if (!bin) {
  console.error(
    "Beetle native binary not found. Build locally with `cargo build --release` or install via Homebrew / GitHub Releases.",
  );
  process.exit(1);
}

const res = spawnSync(bin, process.argv.slice(2), { stdio: "inherit" });
process.exit(res.status ?? 1);
