#!/usr/bin/env python3
"""Generate a deterministic 1,500-route static site fixture for Beetle benchmarks.

Mirrors a realistic Cloudflare Workers / static site repo layout:
  fixture-1500/wrangler.jsonc
  fixture-1500/public/...

Plants four realistic pre-deploy defects inside an otherwise clean 1,500-page site:
  1. Cross-route price contradiction (Product JSON-LD: $19 on /pricing vs $29 on /faq)
  2. Hosting trailing-slash vs. canonical loop (wrangler.jsonc drop-trailing-slash vs /pricing/)
  3. Broken internal link (/blog/launch -> /pricing-old)
  4. Template asset version drift (5 legacy docs pages loading /core.css?v=1 vs ?v=4)
"""

from __future__ import annotations
import json
import shutil
import sys
from pathlib import Path

BASE_URL = "https://acme.example"

FILLER_PARAGRAPH = (
    "Acme Cloud provides globally distributed compute, static asset hosting, "
    "edge key-value storage, and deterministic deployment previews for engineering "
    "teams shipping production web applications. Every deployment is validated "
    "against strict schema contracts, canonical URL rules, and template consistency "
    "checks before traffic is routed to edge regions worldwide."
)


def render_page(
    *,
    title: str,
    canonical: str,
    body: str,
    css_version: int = 4,
    json_ld: dict | None = None,
) -> str:
    ld_block = ""
    if json_ld is not None:
        ld_block = (
            '\n  <script type="application/ld+json">\n'
            + json.dumps(json_ld, indent=2)
            + "\n  </script>"
        )
    return f"""<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <title>{title} | Acme Cloud</title>
  <meta name="description" content="{title} — Acme Cloud developer platform documentation and pricing." />
  <meta property="og:title" content="{title} | Acme Cloud" />
  <meta property="og:image" content="{BASE_URL}/og-card.png" />
  <link rel="canonical" href="{canonical}" />
  <link rel="stylesheet" href="/core.css?v={css_version}" />{ld_block}
</head>
<body>
  <header class="site-nav"><a href="/">Acme</a> <a href="/pricing">Pricing</a> <a href="/faq">FAQ</a> <a href="/blog/launch">Blog</a></header>
  <main>
    <h1>{title}</h1>
    {body}
    <p>{FILLER_PARAGRAPH}</p>
  </main>
  <footer class="site-foot">© 2026 Acme Cloud</footer>
</body>
</html>
"""


def main() -> int:
    repo_dir = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).parent / "fixture-1500"
    total_routes = int(sys.argv[2]) if len(sys.argv) > 2 else 1500

    if repo_dir.exists():
        shutil.rmtree(repo_dir)
    pub_dir = repo_dir / "public"
    pub_dir.mkdir(parents=True)

    # Hosting config in repo root (intentionally conflicts with /pricing/ trailing-slash canonical)
    (repo_dir / "wrangler.jsonc").write_text(
        json.dumps(
            {
                "name": "acme-cloud",
                "assets": {"directory": "./public", "html_handling": "drop-trailing-slash"},
            },
            indent=2,
        )
        + "\n",
        encoding="utf-8",
    )

    # Realistic >4 KB stylesheet and 1x1 PNG so static asset checks pass cleanly
    css_body = "body{margin:0;font-family:system-ui,sans-serif;line-height:1.6;}\n" + (
        ".card{padding:16px;border:1px solid #e2e8f0;border-radius:8px;}\n" * 80
    )
    (pub_dir / "core.css").write_text(css_body, encoding="utf-8")
    (pub_dir / "og-card.png").write_bytes(
        b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x01\x00\x00\x00\x01"
        b"\x08\x06\x00\x00\x00\x1f\x15\xc4\x89\x00\x00\x00\nIDATx\x9cc\x00\x01"
        b"\x00\x00\x05\x00\x01\r\n-\xb4\x00\x00\x00\x00IEND\xaeB`\x82"
    )

    # 1. Homepage
    (pub_dir / "index.html").write_text(
        render_page(
            title="Acme Cloud",
            canonical=f"{BASE_URL}/",
            body='<p>Fast cloud infrastructure. See <a href="/pricing">Pricing</a> or <a href="/faq">FAQ</a>.</p>',
        ),
        encoding="utf-8",
    )

    # 2. /pricing — Pro Plan is $19/mo + intentional trailing-slash canonical loop
    pricing_dir = pub_dir / "pricing"
    pricing_dir.mkdir()
    (pricing_dir / "index.html").write_text(
        render_page(
            title="Pricing",
            canonical=f"{BASE_URL}/pricing/",
            body='<p>Acme Pro Plan starts at $19/mo. Read the <a href="/faq">FAQ</a>.</p>',
            json_ld={
                "@context": "https://schema.org",
                "@type": "Product",
                "@id": f"{BASE_URL}/products/pro",
                "name": "Acme Pro Plan",
                "description": "Production cloud tier for growing engineering teams.",
                "image": f"{BASE_URL}/og-card.png",
                "offers": {
                    "@type": "Offer",
                    "price": "19",
                    "priceCurrency": "USD",
                },
            },
        ),
        encoding="utf-8",
    )

    # 3. /faq — Stale price ($29/mo) for the same Product @id -> cross_route_fact_contradiction
    faq_dir = pub_dir / "faq"
    faq_dir.mkdir()
    (faq_dir / "index.html").write_text(
        render_page(
            title="Frequently Asked Questions",
            canonical=f"{BASE_URL}/faq/",
            body='<p>How much is Acme Pro Plan? $29/mo billed monthly. See <a href="/pricing">Pricing</a>.</p>',
            json_ld={
                "@context": "https://schema.org",
                "@type": "Product",
                "@id": f"{BASE_URL}/products/pro",
                "name": "Acme Pro Plan",
                "description": "Production cloud tier for growing engineering teams.",
                "image": f"{BASE_URL}/og-card.png",
                "offers": {
                    "@type": "Offer",
                    "price": "29",
                    "priceCurrency": "USD",
                },
            },
        ),
        encoding="utf-8",
    )

    # 4. /blog/launch — Broken internal link to /pricing-old
    blog_dir = pub_dir / "blog" / "launch"
    blog_dir.mkdir(parents=True)
    (blog_dir / "index.html").write_text(
        render_page(
            title="Launching Acme v2",
            canonical=f"{BASE_URL}/blog/launch/",
            body='<p>Check our updated tiers on <a href="/pricing-old">old pricing</a>.</p>',
        ),
        encoding="utf-8",
    )

    # 5. Remaining routes: /docs/page-0001 .. /docs/page-(N-4)
    #    First 5 legacy docs pages load /core.css?v=1 -> asset_version_drift
    docs_count = max(0, total_routes - 4)
    docs_root = pub_dir / "docs"
    docs_root.mkdir()
    for i in range(1, docs_count + 1):
        slug = f"page-{i:04d}"
        pdir = docs_root / slug
        pdir.mkdir()
        prev_link = f'<a href="/docs/page-{i - 1:04d}">Previous</a>' if i > 1 else '<a href="/">Home</a>'
        next_link = f'<a href="/docs/page-{i + 1:04d}">Next</a>' if i < docs_count else '<a href="/pricing">Pricing</a>'
        (pdir / "index.html").write_text(
            render_page(
                title=f"Documentation Guide {i}",
                canonical=f"{BASE_URL}/docs/{slug}",
                body=f"<p>Reference documentation section {i}.</p><nav>{prev_link} | {next_link}</nav>",
                css_version=1 if i <= 5 else 4,
            ),
            encoding="utf-8",
        )

    print(f"Generated {4 + docs_count} HTML routes in {pub_dir}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
