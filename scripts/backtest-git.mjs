#!/usr/bin/env node
/**
 * Beetle Rust v0.2.0 Historical Git Backtest Runner (domain-agnostic).
 * Runs the compiled native Rust `beetle` binary against buggy parent C~1 vs fixed commit C.
 */
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const BEETLE_BIN = path.resolve(__dirname, "../target/release/beetle");

function parseArgs(argv) {
  const out = {};
  for (let i = 0; i < argv.length; i++) {
    if (argv[i].startsWith("--") && argv[i + 1]) {
      out[argv[i].slice(2)] = argv[i + 1];
      i++;
    }
  }
  return out;
}

function addWorktree(repoDir, ref, dest) {
  execFileSync("git", ["worktree", "add", "--detach", "--quiet", dest, ref], { cwd: repoDir, stdio: "pipe" });
}

function removeWorktree(repoDir, dest) {
  try {
    execFileSync("git", ["worktree", "remove", "--force", dest], { cwd: repoDir, stdio: "pipe" });
  } catch {
    fs.rmSync(dest, { recursive: true, force: true });
  }
}

function runBuildIfRequested(worktreeDir, repoDir, buildCmd) {
  if (!buildCmd) return;
  const nmSrc = path.join(repoDir, "node_modules");
  const nmDst = path.join(worktreeDir, "node_modules");
  if (fs.existsSync(nmSrc) && !fs.existsSync(nmDst)) {
    try { fs.symlinkSync(nmSrc, nmDst, "dir"); } catch {}
  }
  const dataSrc = path.join(repoDir, "data");
  const dataDst = path.join(worktreeDir, "data");
  if (fs.existsSync(dataSrc)) {
    fs.mkdirSync(dataDst, { recursive: true });
    for (const entry of fs.readdirSync(dataSrc)) {
      const s = path.join(dataSrc, entry);
      const d = path.join(dataDst, entry);
      if (!fs.existsSync(d)) {
        try { fs.symlinkSync(s, d); } catch {}
      }
    }
  }
  try {
    execFileSync("sh", ["-c", buildCmd], { cwd: worktreeDir, stdio: "pipe", timeout: 30_000 });
  } catch {}
}

function runRustBeetle(dir, configPath, maxPages = 1500) {
  if (!fs.existsSync(dir)) return null;
  const out = execFileSync(
    BEETLE_BIN,
    ["fast", dir, "--config", configPath, "--max-pages", String(maxPages), "--json"],
    { cwd: path.dirname(configPath), encoding: "utf8", maxBuffer: 50 * 1024 * 1024 },
  );
  return JSON.parse(out);
}

async function main() {
  const args = parseArgs(process.argv.slice(2));
  const repoDir = path.resolve(args.repo ?? ".");
  const configPath = path.resolve(args.config ?? path.join(repoDir, "beetle.toml"));
  const manifestPath = path.resolve(args.manifest ?? path.join(repoDir, ".beetle/backtest-cases.json"));
  const buildCmd = args["build-cmd"];

  const cases = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
  const tmpRoot = fs.mkdtempSync(path.join(os.tmpdir(), "beetle-rs-backtest-"));
  const results = [];

  try {
    for (const tc of cases) {
      const beforeDir = path.join(tmpRoot, `${tc.fixCommit}-before`);
      const afterDir = path.join(tmpRoot, `${tc.fixCommit}-after`);
      addWorktree(repoDir, tc.parentCommit, beforeDir);
      addWorktree(repoDir, tc.fixCommit, afterDir);
      try {
        runBuildIfRequested(beforeDir, repoDir, buildCmd);
        runBuildIfRequested(afterDir, repoDir, buildCmd);
        const beforeRep = runRustBeetle(path.join(beforeDir, tc.subDir ?? "public"), configPath);
        const afterRep = runRustBeetle(path.join(afterDir, tc.subDir ?? "public"), configPath);

        const countRules = (rep, rules) => {
          if (!rep) return {};
          const m = {};
          for (const f of rep.findings) {
            if (rules.includes(f.rule_id)) m[f.rule_id] = (m[f.rule_id] ?? 0) + 1;
          }
          return m;
        };
        const tb = countRules(beforeRep, tc.expectedRules);
        const ta = countRules(afterRep, tc.expectedRules);
        const sum = (o) => Object.values(o).reduce((a, b) => a + b, 0);
        results.push({
          fixCommit: tc.fixCommit,
          label: tc.label,
          routesB: beforeRep?.routes_scanned ?? 0,
          routesA: afterRep?.routes_scanned ?? 0,
          msB: beforeRep?.duration_ms ?? 0,
          msA: afterRep?.duration_ms ?? 0,
          tb,
          ta,
          caught: sum(tb) > 0,
          resolved: sum(ta) < sum(tb),
        });
      } finally {
        removeWorktree(repoDir, beforeDir);
        removeWorktree(repoDir, afterDir);
      }
    }
  } finally {
    fs.rmSync(tmpRoot, { recursive: true, force: true });
  }

  console.log("# Beetle Rust v0.2.0 Historical Git Backtest Scorecard\n");
  console.log("| Commit | Real Production Bug | Routes (B→A) | Rust Speed | Before (`C~1`) | After (`C`) | Caught? | Resolved? |");
  console.log("| :--- | :--- | :---: | :---: | :--- | :--- | :---: | :---: |");
  let c = 0, r = 0;
  for (const row of results) {
    if (row.caught) c++;
    if (row.resolved) r++;
    const bs = Object.entries(row.tb).map(([k, v]) => `${k}:${v}`).join(", ") || "0";
    const as = Object.entries(row.ta).map(([k, v]) => `${k}:${v}`).join(", ") || "0";
    console.log(`| \`${row.fixCommit}\` | ${row.label} | ${row.routesB}→${row.routesA} | ${row.msB}ms / ${row.msA}ms | ${bs} | ${as} | ${row.caught ? "YES" : "NO"} | ${row.resolved ? "YES" : "NO"} |`);
  }
  console.log(`\n**Summary:** Rust Beetle independently caught **${c}/${results.length}** commits; verified reduction/resolution on **${r}/${results.length}** fixes.`);
}

main().catch((e) => { console.error(e); process.exit(1); });
