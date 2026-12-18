# Comparing local templates against Home

Use a trusted static build. The optional profile clicks the configured standalone theme button, scrolls the document and captures viewport pixels in Beetle's temporary browser. It does not run on remote URL scans. The ordinary visual checks also remain active.

```sh
BEETLE_LAYOUT_PROFILE=layout.json beetle visual ./public --max-routes 2 --json
```

```json
{
  "routes": ["/", "/directory"],
  "header": "header",
  "links": "header nav a",
  "toggle": "#theme-switch",
  "themeAttribute": "data-theme",
  "fit": [".cards > article:first-child", "header nav"],
  "contrast": [".photo h1", ".tabs button"]
}
```

Put Home first. List paths as Beetle sees them, without a trailing slash except at the root. Set the route budget at least as high as the number of requested paths. The audit visits these routes first. Any remaining budget goes to normal route discovery.

At 320, 390, 768 and 1440 CSS pixels the checks measure header height against Home (1 px tolerance), link wrapping, scroll persistence and whether two theme clicks restore the initial root attribute. Use fit selectors for components expected to fit in their parent and the viewport. Select the first visible tile of a carousel, not every offscreen child.

Contrast checks apply to selected text within the first viewport. They temporarily hide the glyphs, sample the rendered backdrop at 27 points and compare the third-lowest ratio to 3 for large text or 4.5 for smaller text. Samples include underlying photos and gradients. This is a screening test, not a full accessibility audit. Use simple text leaf elements with RGB or RGBA foregrounds. Avoid selecting containers with mixed text styles. Review flagged screenshots manually.

Run the regression fixture separately on machines with local Chromium.

```sh
cargo test --test integration_tests rendered_layout_contract -- --ignored
```
