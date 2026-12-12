#!/usr/bin/env node
import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import type { BeetleConfig, RunMode } from "../ir/types.js";
import { runBeetle } from "../gate/runner.js";
import { loadBaseline, saveBaseline } from "../baseline/store.js";
import { formatJsonReport, formatMarkdownReport, formatSarifReport } from "../reporters/formatters.js";
import { linkinatorAdapter } from "../adapters/linkinator.js";
import { htmlValidateAdapter } from "../adapters/html-validate.js";
import { playwrightVisualAdapter } from "../adapters/playwright-visual.js";
import { lighthouseAdapter } from "../adapters/lighthouse.js";
import { librecrawlAdapter } from "../adapters/librecrawl.js";

const DEFAULT_CONFIG: BeetleConfig = {
  baseUrl: "https://example.com",
  cacheDir: ".beetle-cache",
  maxPages: 5000,
  gate: {
    failOn: ["P0"],
    failOnNewFindings: false,
    failOnRegression: true,
  },
};

function parseArgs(argv: string[]): { command: string; flags: Record<string, string | boolean>; positional: string[] } {
  const command = argv[0] ?? "help";
  const flags: Record<string, string | boolean> = {};
  const positional: string[] = [];

  for (let i = 1; i < argv.length; i++) {
    const arg = argv[i]!;
    if (arg.startsWith("--")) {
      const key = arg.slice(2);
      const next = argv[i + 1];
      if (next && !next.startsWith("--")) {
        flags[key] = next;
        i++;
      } else {
        flags[key] = true;
      }
    } else {
      positional.push(arg);
    }
  }
  return { command, flags, positional };
}

async function loadConfig(configPathFlag?: string): Promise<BeetleConfig> {
  const candidates = configPathFlag
    ? [configPathFlag]
    : ["beetle.config.mjs", "beetle.config.js"];

  for (const c of candidates) {
    const abs = path.resolve(c);
    if (fs.existsSync(abs)) {
      const mod = (await import(pathToFileURL(abs).href)) as { default?: Partial<BeetleConfig> };
      const loaded = mod.default ?? {};
      return {
        ...DEFAULT_CONFIG,
        ...loaded,
        gate: { ...DEFAULT_CONFIG.gate, ...(loaded.gate ?? {}) },
      };
    }
  }
  return { ...DEFAULT_CONFIG };
}

function printHelp(): void {
  console.log(`Beetle — Open-Source Website Integrity Engine (v0.1.0)

Usage:
  beetle init                              Create a starter beetle.config.mjs
  beetle fast [dir] [options]              Run static SiteGraph, Comparability, GSC & core checks
  beetle visual [dir] [options]            Run extreme-route pure-Playwright visual checks
  beetle live --url <url> [options]        Run live HTTP checks (+ optional LibreCrawl/Lighthouse)
  beetle gate [dir] [options]              Run full configured integrity gate & exit non-zero on failure
  beetle baseline [dir] [options]          Write/update beetle-baseline.json from current scan
  beetle graph [dir] [--entity <id>]       Inspect serialized SiteGraph IR or a single entity
  beetle explain <FINDING_ID> [dir]        Show full evidence, provenance, and remediation for one finding

Options:
  --config <path>          Path to beetle.config.mjs
  --dir <path>             Static build directory (e.g. ./public or ./dist)
  --base-url <url>         Canonical site base URL (e.g. https://example.com)
  --baseline <path>        Path to beetle-baseline.json
  --max-pages <n>          Maximum static pages to scan (default: 5000)
  --no-cache               Disable .beetle-cache/ incremental extraction cache
  --json                   Output agent-readable JSON report
  --sarif                  Output GitHub Code Scanning SARIF v2.1.0
  --allow-localhost        Allow localhost in live HTTP mode (SSRF override)
`);
}

async function main(): Promise<void> {
  const { command, flags, positional } = parseArgs(process.argv.slice(2));

  if (command === "help" || command === "--help" || command === "-h") {
    printHelp();
    return;
  }

  if (command === "init") {
    const target = path.resolve("beetle.config.mjs");
    if (fs.existsSync(target)) {
      console.error("beetle.config.mjs already exists.");
      process.exit(1);
    }
    fs.writeFileSync(
      target,
      `// Beetle Website Integrity Configuration\nexport default {\n  dir: "./public",\n  baseUrl: "https://example.com",\n  baselinePath: "./beetle-baseline.json",\n  cacheDir: "./.beetle-cache",\n  enabledAdapters: {\n    linkinator: false,\n    htmlValidate: false,\n  },\n  gate: {\n    failOn: ["P0"],\n    failOnNewFindings: false,\n    failOnRegression: true,\n  },\n};\n`,
      "utf8",
    );
    console.log("Created beetle.config.mjs");
    return;
  }

  const config = await loadConfig(typeof flags["config"] === "string" ? flags["config"] : undefined);
  if (typeof flags["dir"] === "string") config.dir = flags["dir"];
  else if (command === "explain" && positional[1]) config.dir = positional[1];
  else if (command !== "explain" && positional[0]) config.dir = positional[0];
  if (typeof flags["base-url"] === "string") config.baseUrl = flags["base-url"];
  if (typeof flags["baseline"] === "string") config.baselinePath = flags["baseline"];
  if (typeof flags["max-pages"] === "string") config.maxPages = Number.parseInt(flags["max-pages"], 10);
  if (flags["allow-localhost"]) config.allowLocalhost = true;

  const builtInAdapters = [
    linkinatorAdapter,
    htmlValidateAdapter,
    playwrightVisualAdapter,
    lighthouseAdapter,
    librecrawlAdapter,
  ];

  const mode: RunMode =
    command === "visual" ? "visual" : command === "live" ? "live" : "fast";

  const liveUrls =
    typeof flags["url"] === "string" ? flags["url"].split(",").map((s) => s.trim()) : undefined;

  const { report, graph } = await runBeetle({
    mode,
    config,
    adapters: builtInAdapters,
    liveUrls,
    useCache: !flags["no-cache"],
  });

  if (command === "explain") {
    const targetId = positional[0];
    if (!targetId) {
      console.error("Usage: beetle explain <FINDING_ID> [dir]");
      process.exit(1);
    }
    const found = report.findings.find(
      (f) => f.id === targetId || f.fingerprint === targetId || f.ruleId === targetId,
    );
    if (!found) {
      console.error(`No finding matched "${targetId}" (status: resolved or not present).`);
      process.exit(0);
    }
    console.log(JSON.stringify(found, null, 2));
    return;
  }

  if (command === "graph") {
    const entityFilter = typeof flags["entity"] === "string" ? flags["entity"] : undefined;
    if (entityFilter) {
      const entity = graph.entities.get(entityFilter);
      const facts = graph.getFactsByEntity(entityFilter);
      const relationships = graph.getRelationshipsForEntity(entityFilter);
      console.log(JSON.stringify({ entity: entity ?? null, facts, relationships }, null, 2));
    } else {
      console.log(JSON.stringify(graph.toJSON(), null, 2));
    }
    return;
  }

  if (command === "baseline") {
    const bPath = config.baselinePath ?? "./beetle-baseline.json";
    const existing = loadBaseline(bPath);
    const saved = saveBaseline(bPath, report.findings, existing);
    console.log(`Saved Beetle baseline (${Object.keys(saved.entries).length} entries) to ${bPath}`);
    return;
  }

  if (flags["json"]) {
    process.stdout.write(formatJsonReport(report));
  } else if (flags["sarif"]) {
    process.stdout.write(formatSarifReport(report));
  } else {
    process.stdout.write(formatMarkdownReport(report));
  }

  if (command === "gate" && !report.passed) {
    process.exit(2);
  }
}

main().catch((err) => {
  console.error("Beetle error:", err instanceof Error ? err.message : String(err));
  process.exit(1);
});
