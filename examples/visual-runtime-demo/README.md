# Visual & Runtime Demo — Zero-Dependency Pure-Rust CDP (`beetle visual`)

## What This Example Means (Real-World Story)

Your build passes and every route returns HTTP 200 — yet when a real visitor opens the site in Chrome:
1. Clicking **"Start Free Trial"** does literally nothing (someone forgot to wire the click handler).
2. The hero architecture diagram renders as a broken image icon (`naturalWidth === 0`).
3. On a phone (`375px` wide), a hardcoded `680px` comparison box breaks the layout and forces horizontal scrolling.
4. On `/pricing`, a stray CSS rule turned the main `<h1>` into giant red Georgia serif while the rest of the site uses dark `system-ui`.

**This example proves Beetle catches all four real-browser failures directly from its single Rust binary (`beetle visual`) — without installing Node.js or Playwright** — while leaving working buttons alone.

## What's Planted in This Example

| Route | Planted Defect (or Control) | Expected Beetle Result |
|---|---|---|
| `/` (`index.html`) | `<button id="dead-trial-btn">Start Free Trial</button>` has no click handler | **[P1] `dead_interactive_control`** |
| `/` (`index.html`) | `<img id="hero-diagram" src="/missing-hero.png">` returns 404 (`naturalWidth === 0`) | **[P1] `broken_runtime_image`** + **`failed_runtime_asset`** |
| `/` (`index.html`) | `.wide-table { width: 680px }` overflows `375×812` mobile viewport | **[P1] `responsive_horizontal_overflow`** (`+357px` mobile) |
| `/features` (`features/index.html`) | Working `Show Specs` button that mutates `#details` | **Zero false positive** |
| `/pricing` (`pricing/index.html`) | `<h1>` styled in `Georgia 52px red` while `/` and `/features` use `system-ui 36px dark` | **[P2] `computed_style_outlier`** |

## Run It

```bash
beetle visual ./examples/visual-runtime-demo --base-url https://app.example.com --screenshots ./shots
```

## Expected Output (Excerpt)

```text
• [P1] dead_interactive_control — Dead interactive control "Start Free Trial" on /
• [P1] broken_runtime_image — Broken rendered image (naturalWidth=0) on /
• [P1] failed_runtime_asset — Failed runtime Image asset (404) on /
• [P1] responsive_horizontal_overflow — Horizontal overflow (+357px) at mobile (375x812) on /
• [P2] computed_style_outlier — Computed CSS outlier on <h1> at /pricing
```
