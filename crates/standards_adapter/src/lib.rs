//! Adapter mapping a scenario/design case into the standards rule engine.
//!
//! Loads the Massachusetts MUTCD, MassDOT design, MBTA, bike, and streetscape catalogs as
//! `standards::StandardsProfile`s and evaluates them against a context derived
//! from a `scenario::Scenario`. Every result carries the citation and the
//! source document (title, edition, URL) that the reviewer needs to check it.

pub mod catalogs;
pub mod context;
pub mod los;
pub mod wire;

pub use catalogs::{CatalogSet, load_massachusetts};
pub use context::scenario_to_context;
pub use wire::{
    CatalogWire, REPORT_SCHEMA_VERSION, ResultWire, ScenarioReferenceWire, SourceWire,
    StandardsCounts, StandardsReport,
};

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

    /// Evaluate the Massachusetts catalogs against a scenario and return the
    /// source-linked wire report the browser bridge serves.
    pub fn evaluate_scenario_report(&self, scenario: &Scenario) -> StandardsReport {
        self.report_for(scenario, &scenario_to_context(scenario))
    }

    /// Like [`Self::evaluate_scenario_report`], plus context the scenario
    /// document cannot carry yet (e.g. `landscape`). An overlay key may not
    /// replace a value derived from the scenario.
    pub fn evaluate_scenario_report_with(
        &self,
        scenario: &Scenario,
        overlay: &Value,
    ) -> Result<StandardsReport, ReportError> {
        let mut context = scenario_to_context(scenario);
        merge_overlay(&mut context, overlay)?;
        Ok(self.report_for(scenario, &context))
    }

    fn report_for(&self, scenario: &Scenario, context: &Value) -> StandardsReport {
        let reports = self.evaluate(context);
        let mut counts = StandardsCounts::default();
        let mut catalogs = Vec::with_capacity(reports.len());
        for report in &reports {
            let profile = self
                .profile(&report.catalog)
                .unwrap_or_else(|| panic!("catalog `{}` was not loaded", report.catalog));
            let catalog = wire::catalog_wire(profile, report, context);
            counts.add(&catalog.counts);
            catalogs.push(catalog);
        }
        StandardsReport {
            schema_version: REPORT_SCHEMA_VERSION,
            scenario: ScenarioReferenceWire {
                id: scenario.id.clone(),
                revision: scenario.revision,
                name: scenario.name.clone(),
            },
            counts,
            catalogs,
            delay_quality: los::delay_quality(!scenario.signals.plans.is_empty()),
        }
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

/// A standards evaluation failure with a stable code for the bridge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportError {
    pub code: &'static str,
    pub message: String,
}

impl std::fmt::Display for ReportError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for ReportError {}

/// Parse a scenario document and evaluate the Massachusetts catalogs into the
/// compact JSON wire report consumed by the browser bridge.
pub fn evaluate_scenario_json(document: &str) -> Result<String, ReportError> {
    evaluate_scenario_json_with_context(document, None)
}

/// [`evaluate_scenario_json`] plus an optional JSON object of extra context.
pub fn evaluate_scenario_json_with_context(
    document: &str,
    overlay: Option<&str>,
) -> Result<String, ReportError> {
    let scenario = scenario::scenario_from_json(document).map_err(|error| ReportError {
        code: "invalid_scenario",
        message: error.to_string(),
    })?;
    let adapter = Adapter::load_massachusetts().map_err(|error| ReportError {
        code: "invalid_catalog",
        message: error.to_string(),
    })?;
    let report = match overlay {
        None => adapter.evaluate_scenario_report(&scenario),
        Some(text) => {
            let overlay: Value = serde_json::from_str(text).map_err(|error| ReportError {
                code: "invalid_context",
                message: error.to_string(),
            })?;
            adapter.evaluate_scenario_report_with(&scenario, &overlay)?
        }
    };
    serde_json::to_string(&report).map_err(|error| ReportError {
        code: "report_failed",
        message: error.to_string(),
    })
}

/// Add overlay keys to the derived context, refusing to replace derived ones.
fn merge_overlay(context: &mut Value, overlay: &Value) -> Result<(), ReportError> {
    let (Value::Object(context), Value::Object(overlay)) = (context, overlay) else {
        return Err(ReportError {
            code: "invalid_context",
            message: "extra context must be a JSON object".to_owned(),
        });
    };
    for (key, value) in overlay {
        if context.contains_key(key) {
            return Err(ReportError {
                code: "invalid_context",
                message: format!("context key `{key}` is derived from the scenario and cannot be overridden"),
            });
        }
        context.insert(key.clone(), value.clone());
    }
    Ok(())
}