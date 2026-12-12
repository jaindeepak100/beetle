#!/usr/bin/env node
/**
 * Beetle Historical Git Backtest Runner (domain-agnostic).
 *
 * For each historical bug-fix commit C (and its buggy parent C~1):
 *   1. Checks out C~1 and C into isolated temporary git worktrees
 *   2. Runs Beetle against both snapshots (no cache)
 *   3. Verifies:
 *      - Independent Recall: did Beetle catch >= 1 expected rule on C~1?
 *      - Fix Resolution: did the finding count for those rules drop on C?
 */
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { runBeetle } from "../dist/index.js";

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
  execFileSync("git", ["worktree", "add", "--detach", "--quiet", dest, ref], {
    cwd: repoDir,
    stdio: "pipe",
  });
}

function removeWorktree(repoDir, dest) {
  try {
    execFileSync("git", ["worktree", "remove", "--force", dest], {
      cwd: repoDir,
      stdio: "pipe",
    });
  } catch {
    fs.rmSync(dest, { recursive: true, force: true });
  }
}

function runBuildIfRequested(worktreeDir, repoDir, buildCmd) {
  if (!buildCmd) return;
  // Symlink node_modules and any gitignored files inside data/ so historical worktrees can build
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
    execFileSync("sh", ["-c", buildCmd], {
      cwd: worktreeDir,
      stdio: "pipe",
      timeout: 30_000,
    });
  } catch {
    // Older historical commits may have different build scripts; fall back to committed files
  }
}

async function main() {
  const args = parseArgs(process.argv.slice(2));
  const repoDir = path.resolve(args.repo ?? ".");
  const configPath = path.resolve(args.config ?? path.join(repoDir, "beetle.config.mjs"));
  const manifestPath = path.resolve(args.manifest ?? path.join(repoDir, ".beetle/backtest-cases.json"));
  const buildCmd = args["build-cmd"];

  const cases = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
  const cfgMod = await import(pathToFileURL(configPath).href);
  const baseConfig = cfgMod.default;

  const tmpRoot = fs.mkdtempSync(path.join(os.tmpdir(), "beetle-backtest-"));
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
        const beforePublic = path.join(beforeDir, tc.subDir ?? "public");
        const afterPublic = path.join(afterDir, tc.subDir ?? "public");

        const runSnap = async (dir) => {
          if (!fs.existsSync(dir)) return null;
          const { report } = await runBeetle({
            mode: "fast",
            config: {
              ...baseConfig,
              dir,
              baselinePath: undefined,
              cacheDir: undefined,
              maxPages: tc.maxPages ?? 1500,
              enabledAdapters: { linkinator: false, htmlValidate: false },
            },
            useCache: false,
          });
          return report;
        };

        const beforeRep = await runSnap(beforePublic);
        const afterRep = await runSnap(afterPublic);

        const countRules = (rep, rules) => {
          if (!rep) return {};
          const m = {};
          for (const f of rep.findings) {
            if (!rules || rules.includes(f.ruleId)) {
              m[f.ruleId] = (m[f.ruleId] ?? 0) + 1;
            }
          }
          return m;
        };

        const allBefore = countRules(beforeRep, null);
        const allAfter = countRules(afterRep, null);
        const targetBefore = countRules(beforeRep, tc.expectedRules);
        const targetAfter = countRules(afterRep, tc.expectedRules);

        const sumVals = (obj) => Object.values(obj).reduce((a, b) => a + b, 0);
        const caughtBefore = sumVals(targetBefore) > 0;
        const reducedAfter = sumVals(targetAfter) < sumVals(targetBefore);

        results.push({
          fixCommit: tc.fixCommit,
          parentCommit: tc.parentCommit,
          label: tc.label,
          expectedRules: tc.expectedRules,
          routesBefore: beforeRep?.routesScanned ?? 0,
          routesAfter: afterRep?.routesScanned ?? 0,
          targetBefore,
          targetAfter,
          allBefore,
          allAfter,
          caughtBefore,
          reducedAfter,
        });
      } finally {
        removeWorktree(repoDir, beforeDir);
        removeWorktree(repoDir, afterDir);
      }
    }
  } finally {
    fs.rmSync(tmpRoot, { recursive: true, force: true });
  }

  // Print clean Markdown Scorecard
  console.log("# Beetle Historical Git Backtest Scorecard\n");
  console.log("| Commit | Real Production Bug | Routes (B→A) | Before (`C~1`) | After (`C`) | Caught? | Resolved/Reduced? |");
  console.log("| :--- | :--- | :---: | :--- | :--- | :---: | :---: |");
  let caughtCount = 0;
  let resolvedCount = 0;
  for (const r of results) {
    if (r.caughtBefore) caughtCount++;
    if (r.reducedAfter) resolvedCount++;
    const bStr = Object.entries(r.targetBefore).map(([k, v]) => `${k}:${v}`).join(", ") || "0";
    const aStr = Object.entries(r.targetAfter).map(([k, v]) => `${k}:${v}`).join(", ") || "0";
    console.log(
      `| \`${r.fixCommit}\` | ${r.label} | ${r.routesBefore}→${r.routesAfter} | ${bStr} | ${aStr} | ${r.caughtBefore ? "YES" : "NO"} | ${r.reducedAfter ? "YES" : "NO"} |`,
    );
  }
  console.log(`\n**Summary:** Independently caught **${caughtCount}/${results.length}** historical static-observable bugs before deploy; verified reduction/resolution on **${resolvedCount}/${results.length}** fixes.`);
}

main().catch((err) => {
  console.error("Backtest failed:", err);
  process.exit(1);
});
