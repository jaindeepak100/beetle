#!/usr/bin/env node
/**
 * Example opt-in CSR/SPA renderer for Beetle (`--render-cmd "node ./examples/custom-plugin/render-spa.mjs"`).
 *
 * Beetle validates the URL with its SSRF guard first, then pipes `{"url": "..."}` to stdin
 * and expects the post-hydration HTML on stdout.
 *
 * Requires `playwright` only in the user's project — Beetle's Rust core stays 100% dependency-free.
 */
import fs from "node:fs";

const raw = fs.readFileSync(0, "utf8").trim();
const { url } = JSON.parse(raw);

const { chromium } = await import("playwright");
const browser = await chromium.launch({ headless: true });
try {
  const page = await browser.newPage();
  await page.goto(url, { waitUntil: "networkidle", timeout: 20000 });
  const html = await page.content();
  process.stdout.write(html);
} finally {
  await browser.close();
}
