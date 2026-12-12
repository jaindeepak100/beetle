import { defineConfig } from "beetle-qa";

export default defineConfig({
  dir: "./public",
  baseUrl: "https://example.com",
  baselinePath: "./beetle-baseline.json",
  cacheDir: "./.beetle-cache",
  maxPages: 5000,
  numericTolerance: 0.05,
  enabledAdapters: {
    linkinator: true,
    htmlValidate: true,
    playwrightVisual: false,
    lighthouse: false,
  },
  visual: {
    maxSamplesPerTemplate: 2,
    pinnedRoutes: ["/"],
    viewports: [
      { name: "desktop", width: 1440, height: 900 },
      { name: "mobile", width: 390, height: 844 },
    ],
  },
  gate: {
    failOn: ["P0"],
    failOnNewFindings: false,
    failOnRegression: true,
  },
});
