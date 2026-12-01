//! Adapter mapping a scenario/design case into the standards rule engine.
//!
//! Loads the Massachusetts MUTCD, MassDOT design, MBTA, and bike catalogs as
//! `standards::StandardsProfile`s and evaluates them against a context derived
//! from a `scenario::Scenario`. Every result carries the citation and the
//! source document (title, edition, URL) that the reviewer needs to check it.

pub mod catalogs;
pub mod context;

pub use catalogs::{CatalogSet, load_massachusetts};
pub use context::scenario_to_context;

use scenario::Scenario;
use serde_json::Value;
use standards::{
    EvaluationSummary, RuleEngine, RuleError, RuleOutcome, RuleSeverity, StandardSource,
    StandardsProfile,
};

/// The source document behind one evaluation result.
#[derive(Debug, Clone)]
pub struct LinkedSource {
    pub id: String,
    pub publisher: String,
    pub title: String,
    pub edition: String,
    pub revision: Option<String>,
    pub effective_on: Option<String>,
    pub url: String,
}

/// One rule outcome with its pinpoint citation and source document.
#[derive(Debug, Clone)]
pub struct LinkedResult {
    pub rule_id: String,
    pub title: String,
    pub requirement: String,
    pub outcome: RuleOutcome,
    pub severity: RuleSeverity,
    pub section: String,
    pub locator: Option<String>,
    pub source: LinkedSource,
    pub detail: String,
}

/// Results for one catalog, with the summary counts kept separate.
#[derive(Debug, Clone)]
pub struct AdapterReport {
    pub catalog: String,
    pub name: String,
    pub version: String,
    pub summary: EvaluationSummary,
    pub results: Vec<LinkedResult>,
}

/// A bundle of loaded rule engines, one per catalog.
pub struct Adapter {
    engines: Vec<(String, RuleEngine)>,
}

impl Adapter {
    pub fn load_massachusetts() -> Result<Self, RuleError> {
        let set = load_massachusetts()?;
        let mut engines = Vec::new();
        for (name, profile) in set.profiles {
            engines.push((name, RuleEngine::new(profile)?));
        }
        Ok(Self { engines })
    }

    pub fn catalog_ids(&self) -> Vec<&str> {
        self.engines
            .iter()
            .map(|(name, _)| name.as_str())
            .collect()
    }

    /// The validated profile behind a loaded catalog.
    pub fn profile(&self, catalog: &str) -> Option<&StandardsProfile> {
        self.engines
            .iter()
            .find(|(name, _)| name == catalog)
            .map(|(_, engine)| engine.profile())
    }

    pub fn evaluate_scenario(&self, scenario: &Scenario) -> Vec<AdapterReport> {
        self.evaluate(&scenario_to_context(scenario))
    }

    pub fn evaluate(&self, context: &Value) -> Vec<AdapterReport> {
        self.engines
            .iter()
            .map(|(catalog, engine)| {
                let profile = engine.profile();
                let report = engine.evaluate(context);
                debug_assert_eq!(report.results.len(), profile.rules.len());
                let results = profile
                    .rules
                    .iter()
                    .zip(&report.results)
                    .map(|(rule, result)| LinkedResult {
                        rule_id: result.rule_id.clone(),
                        title: rule.title.clone(),
                        requirement: rule.requirement.clone(),
                        outcome: result.outcome,
                        severity: result.severity,
                        section: result.citation.section.clone(),
                        locator: result.citation.locator.clone(),
                        source: link_source(&profile.sources, &result.citation.source_id),
                        detail: result.detail.clone(),
                    })
                    .collect();
                AdapterReport {
                    catalog: catalog.clone(),
                    name: profile.name.clone(),
                    version: profile.version.clone(),
                    summary: report.summary,
                    results,
                }
            })
            .collect()
    }
}

fn link_source(sources: &[StandardSource], source_id: &str) -> LinkedSource {
    // Profile validation guarantees every citation names a declared source.
    let source = sources
        .iter()
        .find(|source| source.id == source_id)
        .unwrap_or_else(|| panic!("rule cites undeclared source `{source_id}`"));
    LinkedSource {
        id: source.id.clone(),
        publisher: source.publisher.clone(),
        title: source.title.clone(),
        edition: source.version.edition.clone(),
        revision: source.version.revision.clone(),
        effective_on: source.version.effective_on.clone(),
        url: source.url.clone(),
    }
}
