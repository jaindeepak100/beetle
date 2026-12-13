pub mod entity;
pub mod gsc_schema;
pub mod invariants;
pub mod structural;
pub mod template;

use crate::config::BeetleConfig;
use crate::ingest::{LlmsTxtDoc, RobotsRules};
use crate::ir::{Finding, SiteGraph};
use std::collections::BTreeSet;
use std::path::Path;

/// Immutable audit context passed to every Beetle checker.
/// Prevents ad-hoc parameter threading as new site-wide artifacts are added.
pub struct AuditContext<'a> {
    pub graph: &'a SiteGraph,
    pub config: &'a BeetleConfig,
    pub sitemap_urls: &'a BTreeSet<String>,
    pub static_root: Option<&'a Path>,
    pub robots_rules: Option<&'a RobotsRules>,
    pub llms_txt: Option<&'a LlmsTxtDoc>,
}

/// Uniform trait implemented by every built-in Beetle check module.
pub trait Checker {
    fn name(&self) -> &'static str;
    fn run(&self, ctx: &AuditContext<'_>) -> Vec<Finding>;
}

struct StructuralChecker;
impl Checker for StructuralChecker {
    fn name(&self) -> &'static str {
        "structural"
    }
    fn run(&self, ctx: &AuditContext<'_>) -> Vec<Finding> {
        structural::check(
            ctx.graph,
            ctx.config,
            ctx.sitemap_urls,
            ctx.static_root,
            ctx.robots_rules,
            ctx.llms_txt,
        )
    }
}

struct EntityChecker;
impl Checker for EntityChecker {
    fn name(&self) -> &'static str {
        "entity"
    }
    fn run(&self, ctx: &AuditContext<'_>) -> Vec<Finding> {
        entity::check(ctx.graph, ctx.config)
    }
}

struct TemplateChecker;
impl Checker for TemplateChecker {
    fn name(&self) -> &'static str {
        "template"
    }
    fn run(&self, ctx: &AuditContext<'_>) -> Vec<Finding> {
        template::check(ctx.graph)
    }
}

struct GscSchemaChecker;
impl Checker for GscSchemaChecker {
    fn name(&self) -> &'static str {
        "gsc_schema"
    }
    fn run(&self, ctx: &AuditContext<'_>) -> Vec<Finding> {
        gsc_schema::check(ctx.graph)
    }
}

struct InvariantChecker;
impl Checker for InvariantChecker {
    fn name(&self) -> &'static str {
        "invariants"
    }
    fn run(&self, ctx: &AuditContext<'_>) -> Vec<Finding> {
        invariants::check(ctx.graph, ctx.config)
    }
}

pub fn run_all_checks(
    graph: &SiteGraph,
    config: &BeetleConfig,
    sitemap_urls: &BTreeSet<String>,
    static_root: Option<&Path>,
    robots_rules: Option<&RobotsRules>,
    llms_txt: Option<&LlmsTxtDoc>,
) -> Vec<Finding> {
    let ctx = AuditContext {
        graph,
        config,
        sitemap_urls,
        static_root,
        robots_rules,
        llms_txt,
    };
    let checkers: [&dyn Checker; 5] = [
        &StructuralChecker,
        &EntityChecker,
        &TemplateChecker,
        &GscSchemaChecker,
        &InvariantChecker,
    ];
    let mut all = Vec::new();
    for checker in checkers {
        let _ = checker.name();
        all.extend(checker.run(&ctx));
    }
    all
}
