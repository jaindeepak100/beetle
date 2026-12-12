pub mod entity;
pub mod gsc_schema;
pub mod structural;
pub mod template;

use crate::config::BeetleConfig;
use crate::ingest::{LlmsTxtDoc, RobotsRules};
use crate::ir::{Finding, SiteGraph};
use std::collections::BTreeSet;
use std::path::Path;

pub fn run_all_checks(
    graph: &SiteGraph,
    config: &BeetleConfig,
    sitemap_urls: &BTreeSet<String>,
    static_root: Option<&Path>,
    robots_rules: Option<&RobotsRules>,
    llms_txt: Option<&LlmsTxtDoc>,
) -> Vec<Finding> {
    let mut all = Vec::new();
    all.extend(structural::check(
        graph,
        config,
        sitemap_urls,
        static_root,
        robots_rules,
        llms_txt,
    ));
    all.extend(entity::check(graph, config));
    all.extend(template::check(graph));
    all.extend(gsc_schema::check(graph));
    all
}
