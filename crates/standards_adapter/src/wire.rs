//! JSON contract for a standards evaluation report.
//!
//! One report per evaluation, grouped by catalog, with headline counts kept
//! separate (evaluated / warning / exception / not evaluated) as the MVP spec
//! requires. Every result carries its citation, source document, and the
//! scenario field paths and values the rule read.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use standards::{Predicate, Rule, RuleOutcome, RuleSeverity, StandardsProfile};

use crate::{AdapterReport, LinkedResult};

/// Version of the wire report this module produces.
pub const REPORT_SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StandardsReport {
    pub schema_version: u32,
    pub scenario: ScenarioReferenceWire,
    /// Totals over every catalog.
    pub counts: StandardsCounts,
    pub catalogs: Vec<CatalogWire>,
    /// LOS thresholds for the scenario's control type; additive, so v1 readers ignore it.
    pub delay_quality: crate::los::DelayQualityWire,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScenarioReferenceWire {
    pub id: String,
    pub revision: u32,
    pub name: String,
}

/// Headline counts. Warnings are never folded into `evaluated`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StandardsCounts {
    /// `passed + error`.
    pub evaluated: usize,
    pub passed: usize,
    pub error: usize,
    pub warning: usize,
    pub exception: usize,
    pub not_applicable: usize,
    pub not_evaluated: usize,
}

impl StandardsCounts {
    pub fn record(&mut self, outcome: RuleOutcome) {
        match outcome {
            RuleOutcome::Passed => {
                self.evaluated += 1;
                self.passed += 1;
            }
            RuleOutcome::Violation => {
                self.evaluated += 1;
                self.error += 1;
            }
            RuleOutcome::Warning => self.warning += 1,
            RuleOutcome::Exception => self.exception += 1,
            RuleOutcome::NotApplicable => self.not_applicable += 1,
            RuleOutcome::NotEvaluated => self.not_evaluated += 1,
        }
    }

    pub fn add(&mut self, other: &StandardsCounts) {
        self.evaluated += other.evaluated;
        self.passed += other.passed;
        self.error += other.error;
        self.warning += other.warning;
        self.exception += other.exception;
        self.not_applicable += other.not_applicable;
        self.not_evaluated += other.not_evaluated;
    }

    /// `not_applicable + not_evaluated`, the "not evaluated" headline.
    pub fn not_evaluated_total(&self) -> usize {
        self.not_applicable + self.not_evaluated
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogWire {
    pub id: String,
    pub name: String,
    pub version: String,
    pub counts: StandardsCounts,
    pub results: Vec<ResultWire>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultWire {
    pub rule_id: String,
    pub title: String,
    pub requirement: String,
    /// `pass`, `error`, `warning`, `exception`, `not_applicable`, `not_evaluated`.
    pub outcome: String,
    pub severity: String,
    pub section: String,
    pub locator: Option<String>,
    /// Human-authored rendering of the rule's applicability predicate.
    pub applicability: String,
    pub inputs: Vec<RuleInputWire>,
    pub detail: String,
    pub source: SourceWire,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleInputWire {
    pub path: String,
    /// `null` when the context does not carry the field.
    pub value: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceWire {
    pub id: String,
    pub publisher: String,
    pub title: String,
    pub edition: String,
    pub revision: Option<String>,
    pub effective_on: Option<String>,
    pub url: String,
}

pub fn outcome_name(outcome: RuleOutcome) -> &'static str {
    match outcome {
        RuleOutcome::Passed => "pass",
        RuleOutcome::Violation => "error",
        RuleOutcome::Warning => "warning",
        RuleOutcome::Exception => "exception",
        RuleOutcome::NotApplicable => "not_applicable",
        RuleOutcome::NotEvaluated => "not_evaluated",
    }
}

fn severity_name(severity: RuleSeverity) -> &'static str {
    match severity {
        RuleSeverity::Error => "error",
        RuleSeverity::Warning => "warning",
    }
}

/// Build the wire form of one evaluated catalog. `results` and the profile
/// rules are in the same order (`Adapter::evaluate` guarantees it).
pub fn catalog_wire(
    profile: &StandardsProfile,
    report: &AdapterReport,
    context: &Value,
) -> CatalogWire {
    debug_assert_eq!(profile.rules.len(), report.results.len());
    let mut counts = StandardsCounts::default();
    let mut results = Vec::with_capacity(report.results.len());
    for (rule, result) in profile.rules.iter().zip(&report.results) {
        counts.record(result.outcome);
        results.push(result_wire(rule, result, context));
    }
    CatalogWire {
        id: report.catalog.clone(),
        name: report.name.clone(),
        version: report.version.clone(),
        counts,
        results,
    }
}

fn result_wire(rule: &Rule, result: &LinkedResult, context: &Value) -> ResultWire {
    ResultWire {
        rule_id: result.rule_id.clone(),
        title: result.title.clone(),
        requirement: result.requirement.clone(),
        outcome: outcome_name(result.outcome).to_owned(),
        severity: severity_name(result.severity).to_owned(),
        section: result.section.clone(),
        locator: result.locator.clone(),
        applicability: describe_predicate(&rule.applicability),
        inputs: rule_inputs(rule, context),
        detail: result.detail.clone(),
        source: SourceWire {
            id: result.source.id.clone(),
            publisher: result.source.publisher.clone(),
            title: result.source.title.clone(),
            edition: result.source.edition.clone(),
            revision: result.source.revision.clone(),
            effective_on: result.source.effective_on.clone(),
            url: result.source.url.clone(),
        },
    }
}

/// Every context field the rule reads, in first-use order, with its value.
pub fn rule_inputs(rule: &Rule, context: &Value) -> Vec<RuleInputWire> {
    let mut paths = Vec::new();
    collect_fields(&rule.applicability, &mut paths);
    for exception in &rule.exceptions {
        collect_fields(&exception.when, &mut paths);
    }
    if let standards::Check::Automatic { predicate } = &rule.check {
        collect_fields(predicate, &mut paths);
    }

    let mut inputs: Vec<RuleInputWire> = Vec::with_capacity(paths.len());
    for path in paths {
        if inputs.iter().any(|input| input.path == path) {
            continue;
        }
        let value = standards::engine::lookup(context, &path)
            .cloned()
            .unwrap_or(Value::Null);
        inputs.push(RuleInputWire { path, value });
    }
    inputs
}

fn collect_fields(predicate: &Predicate, out: &mut Vec<String>) {
    match predicate {
        Predicate::Always | Predicate::Never => {}
        Predicate::Exists { field }
        | Predicate::Compare { field, .. }
        | Predicate::In { field, .. } => out.push(field.clone()),
        Predicate::CompareFields {
            field, other_field, ..
        } => {
            out.push(field.clone());
            out.push(other_field.clone());
        }
        Predicate::All { predicates } | Predicate::Any { predicates } => {
            for predicate in predicates {
                collect_fields(predicate, out);
            }
        }
        Predicate::Not { predicate } => collect_fields(predicate, out),
    }
}

/// Render a predicate as reviewer-facing text, never as compliance language.
pub fn describe_predicate(predicate: &Predicate) -> String {
    match predicate {
        Predicate::Always => "any scenario".to_owned(),
        Predicate::Never => "no scenario".to_owned(),
        Predicate::Exists { field } => format!("{field} is present"),
        Predicate::Compare {
            field,
            operator,
            value,
        } => format!("{field} {} {}", operator_name(*operator), describe_value(value)),
        Predicate::CompareFields {
            field,
            operator,
            other_field,
        } => format!("{field} {} {other_field}", operator_name(*operator)),
        Predicate::In { field, values } => {
            let list: Vec<String> = values.iter().map(describe_value).collect();
            format!("{field} is one of {}", list.join(", "))
        }
        Predicate::All { predicates } => {
            format!("all of: {}", describe_list(predicates))
        }
        Predicate::Any { predicates } => {
            format!("any of: {}", describe_list(predicates))
        }
        Predicate::Not { predicate } => format!("not ({})", describe_predicate(predicate)),
    }
}

fn describe_list(predicates: &[Predicate]) -> String {
    predicates
        .iter()
        .map(describe_predicate)
        .collect::<Vec<_>>()
        .join("; ")
}

fn operator_name(operator: standards::ComparisonOperator) -> &'static str {
    use standards::ComparisonOperator::*;
    match operator {
        Eq => "==",
        Ne => "!=",
        Lt => "<",
        Lte => "<=",
        Gt => ">",
        Gte => ">=",
    }
}

fn describe_value(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use standards::{ComparisonOperator, Predicate};

    #[test]
    fn counts_keep_warnings_out_of_evaluated() {
        let mut counts = StandardsCounts::default();
        for outcome in [
            RuleOutcome::Passed,
            RuleOutcome::Violation,
            RuleOutcome::Warning,
            RuleOutcome::Exception,
            RuleOutcome::NotApplicable,
            RuleOutcome::NotEvaluated,
        ] {
            counts.record(outcome);
        }
        assert_eq!(counts.evaluated, 2);
        assert_eq!(counts.passed, 1);
        assert_eq!(counts.error, 1);
        assert_eq!(counts.warning, 1);
        assert_eq!(counts.exception, 1);
        assert_eq!(counts.not_evaluated_total(), 2);

        let mut total = StandardsCounts::default();
        total.add(&counts);
        total.add(&counts);
        assert_eq!(total.evaluated, 4);
        assert_eq!(total.not_evaluated_total(), 4);
    }

    #[test]
    fn describes_compound_applicability() {
        let predicate = Predicate::All {
            predicates: vec![
                Predicate::Compare {
                    field: "roadway.posted_speed_mph".to_owned(),
                    operator: ComparisonOperator::Lte,
                    value: json!(35),
                },
                Predicate::In {
                    field: "facility.operation".to_owned(),
                    values: vec![json!("one-way"), json!("two-way")],
                },
            ],
        };
        assert_eq!(
            describe_predicate(&predicate),
            "all of: roadway.posted_speed_mph <= 35; facility.operation is one of one-way, two-way"
        );
    }

    #[test]
    fn inputs_report_missing_fields_as_null() {
        let rule: Rule = serde_json::from_value(json!({
            "id": "r1",
            "title": "t",
            "requirement": "r",
            "citation": {"source_id": "s", "section": "1"},
            "severity": "error",
            "applicability": {"kind": "exists", "field": "roadway.posted_speed_mph"},
            "check": {"kind": "automatic", "predicate": {
                "kind": "compare_fields",
                "field": "design.dwell_zone_length_ft",
                "operator": "gte",
                "other_field": "fleet.bus_length_ft"
            }}
        }))
        .unwrap();
        let context = json!({"roadway": {"posted_speed_mph": 30.0}});
        let inputs = rule_inputs(&rule, &context);
        assert_eq!(
            inputs,
            vec![
                RuleInputWire {
                    path: "roadway.posted_speed_mph".to_owned(),
                    value: json!(30.0),
                },
                RuleInputWire {
                    path: "design.dwell_zone_length_ft".to_owned(),
                    value: Value::Null,
                },
                RuleInputWire {
                    path: "fleet.bus_length_ft".to_owned(),
                    value: Value::Null,
                },
            ]
        );
    }
}
