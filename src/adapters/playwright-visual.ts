import type {
  AdapterContext,
  AdapterResult,
  BeetleAdapter,
  Finding,
  RouteNode,
  SiteGraphView,
} from "../ir/types.js";
import { createFinding } from "../findings/fingerprint.js";

/**
 * Multidimensional extreme-route sampler per template:
 * Selects edge-case routes (longest title, highest DOM density, largest & emptiest tables,
 * missing images, highest/lowest numeric tokens) rather than arbitrary random samples.
 */
export function selectExtremeRoutes(
  graph: SiteGraphView,
  maxPerTemplate = 3,
  pinnedRoutes: string[] = [],
): RouteNode[] {
  const selected = new Map<string, RouteNode>();

  // Always include pinned routes
  for (const p of pinnedRoutes) {
    for (const r of graph.routes.values()) {
      if (r.path === p || r.url === p) selected.set(r.id, r);
    }
  }

  for (const tmpl of graph.templates.values()) {
    const routes = graph.getRoutesByTemplate(tmpl.id);
    if (!routes.length) continue;

    const picks: RouteNode[] = [];
    const pickBest = (scoreFn: (r: RouteNode) => number) => {
      let best: RouteNode | undefined;
      let bestScore = -Infinity;
      for (const r of routes) {
        const s = scoreFn(r);
        if (s > bestScore) {
          bestScore = s;
          best = r;
        }
      }
      if (best && !picks.some((x) => x.id === best!.id)) {
        picks.push(best);
      }
    };

    pickBest((r) => (r.title?.length ?? 0) + (r.h1s[0]?.length ?? 0)); // Longest title/H1
    pickBest((r) => r.domNodeCount); // Highest DOM density
    pickBest((r) => Math.max(0, ...r.tableRowCounts)); // Largest table
    pickBest((r) => r.missingImageAltCount); // Missing image metadata
    pickBest((r) => -r.wordCount); // Most incomplete / thinnest page

    for (const r of picks.slice(0, maxPerTemplate)) {
      selected.set(r.id, r);
    }
  }

  return [...selected.values()];
}

/**
 * Pure-Playwright Visual Adapter (zero axe-core dependency).
 * Checks computed WCAG contrast on headings/text, horizontal overflow (desktop + mobile),
 * broken images, and uncaught JS errors across extreme-sampled routes.
 */
export const playwrightVisualAdapter: BeetleAdapter = {
  name: "playwright-visual",
  version: "1.0.0",
  capabilities: ["computed-contrast", "responsive-overflow", "broken-images", "js-errors"],
  modes: ["visual"],

  async run(ctx: AdapterContext): Promise<AdapterResult> {
    const start = Date.now();
    // Dynamically import optional peer `playwright` or `playwright-core`
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    let pw: any;
    for (const candidate of ["playwright", "playwright-core"]) {
      try {
        pw = await import(candidate);
        break;
      } catch {
        // try next
      }
    }
    if (!pw) {
      return {
        adapter: "playwright-visual",
        version: "1.0.0",
        findings: [],
        skipped: true,
        skipReason: "optional peer 'playwright' or 'playwright-core' is not installed",
        durationMs: Date.now() - start,
      };
    }

    const routes = selectExtremeRoutes(
      ctx.graph,
      ctx.config.visual?.maxSamplesPerTemplate ?? 1,
      ctx.config.visual?.pinnedRoutes ?? [],
    );

    const viewports = ctx.config.visual?.viewports ?? [
      { name: "desktop", width: 1440, height: 900 },
      { name: "mobile", width: 390, height: 844 },
    ];

    const findings: Finding[] = [];
    // Prefer bundled Chromium, fall back seamlessly to system Chrome channel
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    let browser: any;
    try {
      browser = await pw.chromium.launch({ headless: true });
    } catch {
      browser = await pw.chromium.launch({ headless: true, channel: "chrome" });
    }

    try {
      for (const vp of viewports) {
        const page = await browser.newPage({ viewport: { width: vp.width, height: vp.height } });
        for (const route of routes) {
          const jsErrors: string[] = [];
          const onErr = (e: Error) => jsErrors.push(e.message);
          page.on("pageerror", onErr);

          try {
            await page.goto(route.url, { waitUntil: "domcontentloaded", timeout: 12_000 });
            const metrics = await page.evaluate(() => {
              const parseRgb = (str: string): [number, number, number] | null => {
                const m = str.match(/rgba?\((\d+),\s*(\d+),\s*(\d+)/);
                if (!m) return null;
                return [Number(m[1]), Number(m[2]), Number(m[3])];
              };
              const relLum = ([r, g, b]: [number, number, number]) => {
                const f = (c: number) => {
                  const s = c / 255;
                  return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
                };
                return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
              };
              const contrast = (c1: [number, number, number], c2: [number, number, number]) => {
                const l1 = relLum(c1);
                const l2 = relLum(c2);
                return (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
              };
              const effectiveBg = (el: Element | null): [number, number, number] => {
                let cur: Element | null = el;
                while (cur) {
                  const bg = getComputedStyle(cur).backgroundColor;
                  if (bg && bg !== "rgba(0, 0, 0, 0)" && bg !== "transparent") {
                    const rgb = parseRgb(bg);
                    if (rgb) return rgb;
                  }
                  cur = cur.parentElement;
                }
                return [255, 255, 255];
              };

              const overflow = document.documentElement.scrollWidth > document.documentElement.clientWidth + 2;
              const brokenImages: string[] = [];
              document.querySelectorAll("img").forEach((img) => {
                if (img.complete && img.naturalWidth === 0) brokenImages.push(img.getAttribute("src") ?? "img");
              });

              const lowContrast: { tag: string; text: string; ratio: number }[] = [];
              document.querySelectorAll("h1, h2, h3").forEach((el) => {
                const text = (el.textContent ?? "").trim();
                if (!text) return;
                const style = getComputedStyle(el);
                if (style.display === "none" || style.visibility === "hidden") return;
                const fg = parseRgb(style.color);
                if (!fg) return;
                const bg = effectiveBg(el);
                const ratio = contrast(fg, bg);
                if (ratio < 3.0) {
                  lowContrast.push({ tag: el.tagName.toLowerCase(), text: text.slice(0, 40), ratio: Number(ratio.toFixed(2)) });
                }
              });

              return { overflow, brokenImages: brokenImages.slice(0, 5), lowContrast: lowContrast.slice(0, 5) };
            });

            if (metrics.overflow) {
              findings.push(
                createFinding({
                  ruleId: "responsive_horizontal_overflow",
                  severity: "P1",
                  subjectKey: `${route.id}::overflow::${vp.name}`,
                  title: `Horizontal overflow on ${route.path} (${vp.name} ${vp.width}px)`,
                  description: `Rendered document scrollWidth exceeds viewport clientWidth (${vp.width}px).`,
                  evidence: [{ route: route.path, sourceType: "browser", observedValue: vp }],
                  affectedRoutes: [route.path],
                  remediation: "Add responsive wrapping or overflow-x handling for wide tables/containers.",
                  source: "adapter:playwright-visual",
                }),
              );
            }

            for (const lc of metrics.lowContrast) {
              findings.push(
                createFinding({
                  ruleId: lc.ratio < 1.5 ? "computed_contrast_invisible" : "computed_contrast_low",
                  severity: lc.ratio < 1.5 ? "P0" : "P2",
                  subjectKey: `${route.id}::contrast::${vp.name}::${lc.tag}::${lc.text}`,
                  title: `Low contrast <${lc.tag}> (${lc.ratio}:1) on ${route.path} (${vp.name})`,
                  description: `Heading "${lc.text}" rendered with computed contrast ratio ${lc.ratio}:1 (< 3.0:1).`,
                  evidence: [{ route: route.path, selector: lc.tag, excerpt: lc.text, observedValue: lc.ratio, sourceType: "browser" }],
                  affectedRoutes: [route.path],
                  remediation: "Fix foreground/background color tokens so large headings meet >= 3.0:1 contrast.",
                  source: "adapter:playwright-visual",
                }),
              );
            }

            if (metrics.brokenImages.length) {
              findings.push(
                createFinding({
                  ruleId: "broken_rendered_image",
                  severity: "P1",
                  subjectKey: `${route.id}::broken-img::${vp.name}`,
                  title: `Broken rendered image(s) on ${route.path} (${vp.name})`,
                  description: `${metrics.brokenImages.length} <img> element(s) failed to load (naturalWidth === 0).`,
                  evidence: [{ route: route.path, observedValue: metrics.brokenImages, sourceType: "browser" }],
                  affectedRoutes: [route.path],
                  remediation: "Fix missing image asset paths or add fallback handling.",
                  source: "adapter:playwright-visual",
                }),
              );
            }

            if (jsErrors.length) {
              findings.push(
                createFinding({
                  ruleId: "browser_uncaught_js_error",
                  severity: "P1",
                  subjectKey: `${route.id}::js-err::${vp.name}`,
                  title: `Uncaught JS error on ${route.path} (${vp.name})`,
                  description: jsErrors.slice(0, 3).join(" | "),
                  evidence: [{ route: route.path, observedValue: jsErrors, sourceType: "browser" }],
                  affectedRoutes: [route.path],
                  remediation: "Resolve runtime JavaScript exceptions on this route.",
                  source: "adapter:playwright-visual",
                }),
              );
            }
          } finally {
            page.off("pageerror", onErr);
          }
        }
        await page.close();
      }
    } finally {
      await browser.close();
    }

    return {
      adapter: "playwright-visual",
      version: "1.0.0",
      findings,
      durationMs: Date.now() - start,
    };
  },
};
