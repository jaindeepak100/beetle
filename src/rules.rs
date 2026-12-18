use crate::ir::DetectionMethod;

/// Single source of truth for every built-in Beetle rule.
/// Reporters (Markdown, SARIF, Agent Manifest) and anti-cheating baseline guards
/// all read from this catalog so rule metadata never drifts across modules.
#[derive(Debug, Clone, Copy)]
pub struct RuleSpec {
    pub id: &'static str,
    pub category: &'static str,
    pub impact: &'static str,
    pub default_method: DetectionMethod,
    pub always_non_suppressible: bool,
}

const DEFAULT_SPEC: RuleSpec = RuleSpec {
    id: "general",
    category: "General Site Integrity",
    impact: "Degrades overall website reliability, crawlability, or user experience.",
    default_method: DetectionMethod::Deterministic,
    always_non_suppressible: false,
};

pub fn rule_spec(rule_id: &str) -> RuleSpec {
    if rule_id.starts_with("invariant_") {
        return RuleSpec {
            id: "invariant",
            category: "Site-Level Property Invariants",
            impact: "A declared site-wide invariant in beetle.toml was violated — indicating a broken build pipeline, missing critical pages, or zeroed-out data.",
            default_method: DetectionMethod::Deterministic,
            always_non_suppressible: true,
        };
    }

    match rule_id {
        "cross_route_fact_contradiction" => RuleSpec {
            id: "cross_route_fact_contradiction",
            category: "Data & Factual Consistency",
            impact: "Visitors and AI answer engines see conflicting numbers or facts for the same entity on different pages, directly eroding trust and authority.",
            default_method: DetectionMethod::Deterministic,
            always_non_suppressible: false,
        },
        "missing_entity_reference" => RuleSpec {
            id: "missing_entity_reference",
            category: "Data & Factual Consistency",
            impact: "Pages reference entities missing from your SiteGraph, creating dead-end user journeys.",
            default_method: DetectionMethod::Deterministic,
            always_non_suppressible: false,
        },
        "sibling_fallback_stat_leak" => RuleSpec {
            id: "sibling_fallback_stat_leak",
            category: "Data & Factual Consistency",
            impact: "A hardcoded fallback number is leaking across multiple cards/pages, destroying analytical credibility across the template.",
            default_method: DetectionMethod::Heuristic,
            always_non_suppressible: false,
        },
        "gsc_rich_result_critical" => RuleSpec {
            id: "gsc_rich_result_critical",
            category: "Google Rich Results & Structured Data",
            impact: "Google Search Console will reject this page's Rich Result and send critical error alerts, costing you rich snippets and CTR.",
            default_method: DetectionMethod::Deterministic,
            always_non_suppressible: false,
        },
        "gsc_rich_result_warning" => RuleSpec {
            id: "gsc_rich_result_warning",
            category: "Google Rich Results & Structured Data",
            impact: "Google Search Console flags yellow enhancement warnings, limiting how prominently your page appears in search results.",
            default_method: DetectionMethod::Deterministic,
            always_non_suppressible: false,
        },
        "invalid_json_ld" => RuleSpec {
            id: "invalid_json_ld",
            category: "Google Rich Results & Structured Data",
            impact: "Search engines cannot parse your structured data at all, disqualifying the page from Rich Results.",
            default_method: DetectionMethod::Deterministic,
            always_non_suppressible: false,
        },
        "schema_missing_entity_id" => RuleSpec {
            id: "schema_missing_entity_id",
            category: "Google Rich Results & Structured Data",
            impact: "Without a stable @id URI, Google's Knowledge Graph treats repeated Organization/WebSite declarations on different pages as separate entities, weakening brand authority.",
            default_method: DetectionMethod::Deterministic,
            always_non_suppressible: false,
        },
        "broken_internal_link"
        | "http_error_status"
        | "broken_fragment_anchor"
        | "broken_static_asset"
        | "link_promise_mismatch" => RuleSpec {
            id: "broken_link_or_asset",
            category: "Broken Links, Anchors & Static Assets",
            impact: "Broken internal links, missing #fragment targets, missing static assets, and 4xx/5xx pages frustrate visitors, leak internal PageRank, and waste search crawl budget.",
            default_method: DetectionMethod::Deterministic,
            always_non_suppressible: false,
        },
        "broken_runtime_image" | "failed_runtime_asset" | "failed_webfont_load" => RuleSpec {
            id: "runtime_asset",
            category: "Runtime Assets, CDNs & Webfonts",
            impact: "Failed external CDN requests, broken @font-face loads, and unloaded images (naturalWidth === 0) break page rendering in real browsers.",
            default_method: DetectionMethod::Deterministic,
            always_non_suppressible: false,
        },
        "runtime_console_error" => RuleSpec {
            id: "runtime_console_error",
            category: "Runtime JavaScript & Console Errors",
            impact: "Uncaught exceptions and console.error calls indicate broken client hydration, failing API fetches, or dead UI code paths.",
            default_method: DetectionMethod::Deterministic,
            always_non_suppressible: false,
        },
        "placeholder_href_leak" => RuleSpec {
            id: "placeholder_href_leak",
            category: "Unfinished Design & LLM Breadcrumbs",
            impact: "Stubbed links like href=\"#\", empty href=\"\", javascript:void(0), or hardcoded localhost URLs trap visitors on dead CTAs.",
            default_method: DetectionMethod::Deterministic,
            always_non_suppressible: false,
        },
        "placeholder_content_leak" => RuleSpec {
            id: "placeholder_content_leak",
            category: "Unfinished Design & LLM Breadcrumbs",
            impact: "Leftover Lorem ipsum, TODO/FIXME markers, or dummy contact details make a live site look unfinished and erode trust.",
            default_method: DetectionMethod::Heuristic,
            always_non_suppressible: false,
        },
        "zero_currency_placeholder_leak" => RuleSpec {
            id: "zero_currency_placeholder_leak",
            category: "Unfinished Design & LLM Breadcrumbs",
            impact: "Visible $0.00 / ₹0.00 / €0.00 / £0.00 placeholders expose missing pricing or valuation data to visitors and search engines.",
            default_method: DetectionMethod::Deterministic,
            always_non_suppressible: false,
        },
        "shared_stylesheet_drift"
        | "theme_toggle_parity"
        | "asset_version_drift"
        | "unicode_tofu_icon_risk"
        | "header_implementation_drift"
        | "footer_implementation_drift"
        | "mobile_header_height_variance" => RuleSpec {
            id: "shared_stylesheet_drift",
            category: "Design System & Shared Chrome Consistency",
            impact: "Routes diverge from the site's shared stylesheet, cache-busting asset version, header/footer layout, or theme toggle, causing visual drift and broken dark/light mode continuity.",
            default_method: DetectionMethod::Deterministic,
            always_non_suppressible: false,
        },
        "a11y_missing_accessible_name" | "a11y_small_tap_target" | "a11y_low_contrast" => RuleSpec {
            id: "wcag_a11y",
            category: "Accessibility (WCAG 2.2 AA)",
            impact: "Controls missing accessible names, failing WCAG AA contrast, or shrinking below 24x24px mobile tap targets hurt usability and accessibility compliance.",
            default_method: DetectionMethod::Deterministic,
            always_non_suppressible: false,
        },
        "oversized_static_svg" | "oversized_raster_image" | "small_blocking_stylesheet" => RuleSpec {
            id: "static_asset_perf",
            category: "Static Asset Hygiene & Performance",
            impact: "Bloated SVGs/rasters and tiny render-blocking stylesheets waste 4G round-trips and inflate LCP.",
            default_method: DetectionMethod::Deterministic,
            always_non_suppressible: false,
        },
        "html_duplicate_id" => RuleSpec {
            id: "html_duplicate_id",
            category: "HTML & Markup Quality",
            impact: "Duplicate HTML id attributes break DOM queries, fragment anchor navigation, and screen-reader label bindings.",
            default_method: DetectionMethod::Deterministic,
            always_non_suppressible: false,
        },
        "redirect_canonical_loop"
        | "duplicate_h1"
        | "duplicate_title"
        | "missing_title"
        | "missing_h1"
        | "noindex_in_sitemap"
        | "internal_link_points_to_non_canonical"
        | "internal_link_points_to_noindex"
        | "duplicate_content_competing_canonical"
        | "robots_blocks_sitemap_url"
        | "title_too_long"
        | "missing_meta_description"
        | "description_too_long"
        | "missing_open_graph" => RuleSpec {
            id: "seo_metadata",
            category: "SEO Structure, Crawlability & Metadata",
            impact: "Conflicting canonicals, robots/sitemap contradictions, duplicate or missing meta tags, and missing OpenGraph cards hurt SERP rankings and social CTR.",
            default_method: DetectionMethod::Deterministic,
            always_non_suppressible: false,
        },
        "orphan_route" | "excessive_click_depth" => RuleSpec {
            id: "link_topology",
            category: "Internal Link Topology & Discovery",
            impact: "Orphan pages and deeply buried routes receive minimal internal PageRank and are frequently ignored by search engine crawlers.",
            default_method: DetectionMethod::Deterministic,
            always_non_suppressible: false,
        },
        "llms_txt_malformed" | "llms_txt_broken_link" | "llms_txt_noindex_link" => RuleSpec {
            id: "llms_txt_parity",
            category: "AI Discovery & llms.txt Parity",
            impact: "Malformed or stale /llms.txt manifests send AI crawlers and coding agents to dead or noindex URLs, degrading LLM citations.",
            default_method: DetectionMethod::Deterministic,
            always_non_suppressible: false,
        },
        "missing_security_headers" => RuleSpec {
            id: "missing_security_headers",
            category: "HTTP Security Headers",
            impact: "Missing HSTS, X-Content-Type-Options, or clickjacking protection weakens transport and browser security posture.",
            default_method: DetectionMethod::Deterministic,
            always_non_suppressible: false,
        },
        "homepage_soft_404"
        | "unstyled_shared_chrome"
        | "missing_shared_footer"
        | "template_artifact_leak"
        | "empty_ssr_table" => RuleSpec {
            id: "template_structural_integrity",
            category: "Template, Layout & Visual Integrity",
            impact: "Soft-404 fallbacks, unstyled nav bars, unresolved template leaks, or empty SSR tables immediately break user trust.",
            default_method: DetectionMethod::Deterministic,
            always_non_suppressible: false,
        },
        "nav_set_divergence"
        | "ssr_empty_state_leak"
        | "duplicate_table_rows"
        | "thin_content_page"
        | "color_token_sprawl"
        | "computed_style_outlier" => RuleSpec {
            id: "template_visual_integrity",
            category: "Template, Layout & Visual Integrity",
            impact: "Broken templates, thin/empty shells, unstyled nav bars, computed-style outliers, or soft-404 fallbacks immediately erode visitor trust.",
            default_method: DetectionMethod::Heuristic,
            always_non_suppressible: false,
        },
        "dead_interactive_control" => RuleSpec {
            id: "dead_interactive_control",
            category: "Runtime Interactivity & Dead Controls",
            impact: "Visible buttons, tabs, or toggles that trigger zero DOM, URL, or network state changes trap users in broken workflows.",
            default_method: DetectionMethod::Heuristic,
            always_non_suppressible: false,
        },
        "high_layout_shift" => RuleSpec {
            id: "high_layout_shift",
            category: "Layout Stability (CLS)",
            impact: "Cumulative Layout Shift (CLS) causes buttons and text to jump while loading, hurting Core Web Vitals rankings and causing mis-clicks.",
            default_method: DetectionMethod::Deterministic,
            always_non_suppressible: false,
        },
        "header_geometry_drift"
        | "navigation_wrapped"
        | "sticky_header_lost"
        | "theme_transition_failed"
        | "component_clipped"
        | "foreground_contrast"
        | "responsive_horizontal_overflow"
        | "responsive_text_clipping"
        | "responsive_element_overlap" => RuleSpec {
            id: "responsive_layout",
            category: "Responsive Layout & Viewport Integrity",
            impact: "Horizontal overflow, clipped text, or overlapping controls across desktop/tablet/mobile viewports break usability on smaller screens.",
            default_method: DetectionMethod::Deterministic,
            always_non_suppressible: false,
        },
        "missing_main_landmark"
        | "skipped_heading_levels"
        | "unlabeled_form_control"
        | "label_content_name_mismatch" => RuleSpec {
            id: "accessibility_structure",
            category: "Accessibility & Semantic Structure",
            impact: "Missing landmarks, unlabeled controls, or WCAG 2.5.3 label mismatches block keyboard, voice, and screen-reader users.",
            default_method: DetectionMethod::Deterministic,
            always_non_suppressible: false,
        },
        "diff_dropped_route"
        | "diff_noindex_added"
        | "diff_canonical_changed"
        | "diff_heading_or_title_lost"
        | "diff_template_changed"
        | "diff_entity_dropped"
        | "diff_fact_value_mutated" => RuleSpec {
            id: "differential_oracle",
            category: "Differential SiteGraph Oracle (Regressions vs Reference)",
            impact: "Compared against your reference build, snapshot, or live production site, this candidate dropped routes, changed canonical/indexing signals, or mutated entity values.",
            default_method: DetectionMethod::Deterministic,
            always_non_suppressible: false,
        },
        "broken_english_ordinal"
        | "currency_sign_typo"
        | "grammar_plural_bug"
        | "duplicate_word_phrase" => RuleSpec {
            id: "copy_polish",
            category: "Copy & Formatting Polish",
            impact: "Glitches like '82th', '$-2.95', or '1 items' make automated data pages look unpolished.",
            default_method: DetectionMethod::Heuristic,
            always_non_suppressible: false,
        },
        _ => DEFAULT_SPEC,
    }
}
