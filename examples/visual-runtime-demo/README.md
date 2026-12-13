# Visual & Runtime Demo — Zero-Dependency Pure-Rust CDP (`beetle visual`)

This 3-page SaaS site demonstrates Beetle v0.3.0's **native pure-Rust Chrome DevTools Protocol engine** — zero Node.js, zero Playwright, zero `node_modules`.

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
