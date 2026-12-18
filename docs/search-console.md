# Search Console Guardrails

Beetle catches the problems Google Search Console reports **before you deploy**, so they never reach Google.

Run it as part of your build:

```bash
beetle fast public      # static checks, including sitemap and structured data
beetle gate             # fails the build on any P0 or P1 finding
```

## What each Search Console message means, and which Beetle rule catches it

### Indexing report (Pages)

| Search Console says | What it means | Beetle rule | Severity | How to fix |
|---|---|---|---|---|
| Not found (404) | A URL Google knows about returns 404. | `broken_internal_link`, `sitemap_url_missing_page` | P0 / P1 | Fix the link, build the page, or drop the URL from the sitemap. |
| Page with redirect | A URL in your sitemap or links redirects somewhere else. | `sitemap_url_missing_page`, `redirect_canonical_loop` | P1 | List the final URL in the sitemap, not the one that redirects. |
| Excluded by 'noindex' tag | Google was sent to a page that asks not to be indexed. | `noindex_in_sitemap`, `internal_link_points_to_noindex`, `llms_txt_noindex_link` | P1 / P2 | Remove noindex pages from sitemaps and internal links, or allow indexing. |
| Alternate page with proper canonical tag | The page says another URL is the main version. | `sitemap_url_not_canonical`, `internal_link_points_to_non_canonical` | P1 / P2 | Put only canonical URLs in sitemaps and links. |
| Duplicate, Google chose different canonical than user | Several pages look the same to Google. | `duplicate_content_competing_canonical`, `duplicate_title` | P2 | Make each page distinct or point duplicates at one canonical. |
| Blocked by robots.txt | robots.txt stops Google from crawling a URL you submitted. | `robots_blocks_sitemap_url` | P1 | Remove the URL from the sitemap or allow it in robots.txt. |
| Crawled / Discovered – currently not indexed | Google found the page but didn't think it was worth indexing yet. | `orphan_route`, `excessive_click_depth`, `missing_meta_description` | P2 / P3 | Link the page from strong pages, add real content, and keep sitemaps to your best pages. |

### Rich result reports (Enhancements)

| Search Console says | Beetle rule | Severity | Required fields Beetle checks |
|---|---|---|---|
| Invalid item: Missing field … | `gsc_rich_result_critical` | P0 | **Event:** name, startDate, location · **Dataset:** name, description (50+ chars) · **Article:** headline, author, datePublished · **Product:** name + offers/review/aggregateRating · **VideoObject:** name, description, thumbnailUrl, uploadDate · **JobPosting:** title, description, datePosted, hiringOrganization, jobLocation · **LocalBusiness:** name, address · **BreadcrumbList:** itemListElement · **FAQPage / QAPage / ProfilePage:** mainEntity · **Recipe:** name, image |
| Item issue (shown as a warning on valid items) | `gsc_rich_result_issue` | P1 | **Dataset:** license · **SoftwareApplication:** offers, aggregateRating, or review |
| Event dates rejected or stale | `gsc_event_dates_invalid` | P1 | endDate after startDate; past events must not still say `EventScheduled` |
| Recommended fields missing | `gsc_rich_result_warning` | P3 | Optional fields that improve how the result looks |
| Unparsable structured data | `invalid_json_ld` | P0 | Valid JSON inside every `application/ld+json` block |

Beetle reads JSON-LD in every shape Google accepts: single objects, top-level arrays, and `@graph`.

## Pages served by server code

Static mode checks the files on disk. If some sitemap URLs are rendered by server code (no file on disk), list their prefixes so Beetle doesn't report them as missing:

```toml
dynamic_route_prefixes = ["/players/", "/clubs/"]
```

Then verify those URLs against the live site:

```bash
beetle full https://your-site.example --crawl
```

## Recommended gate

```toml
[gate]
fail_on = ["P0", "P1"]
fail_on_regression = true
```

With this policy, a deploy is blocked whenever Search Console would report an invalid rich result, a sitemap URL that redirects or 404s, a noindex page in the sitemap, or stale event markup.
