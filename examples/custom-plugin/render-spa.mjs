#!/usr/bin/env node
/**
 * Persistent NDJSON CSR/SPA renderer for Beetle (`--render-cmd "node ./examples/custom-plugin/render-spa.mjs"`).
 *
 * Launches Chromium ONCE per crawl and reuses it across all routes:
 *   - Reads one JSON line per URL from stdin:  {"url": "http://localhost:3000/pricing"}
 *   - Writes one JSON line per URL to stdout: {"html": "<!doctype html>..."}
 *
 * Requires `playwright` only in the user's project — Beetle's Rust core stays 100% dependency-free.
 */
import readline from "node:readline";
import { chromium } from "playwright";

const browser = await chromium.launch({ headless: true });
const context = await browser.newContext();
const page = await context.newPage();

const rl = readline.createInterface({ input: process.stdin, crlfDelay: Infinity });

try {
  for await (const line of rl) {
    const trimmed = line.trim();
    if (!trimmed) continue;
    try {
      const { url } = JSON.parse(trimmed);
      await page.goto(url, { waitUntil: "networkidle", timeout: 20000 });
      const html = await page.content();
      process.stdout.write(`${JSON.stringify({ html })}\n`);
    } catch (err) {
      process.stdout.write(`${JSON.stringify({ error: String(err) })}\n`);
    }
  }
} finally {
  await browser.close();
}
