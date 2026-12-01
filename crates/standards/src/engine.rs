//! Deterministic evaluation of declarative standards profiles.

use std::collections::HashSet;
use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::{
    Check, Citation, ComparisonOperator, Predicate, Rule, RuleOutcome, RuleSeverity,
    SCHEMA_VERSION, StandardsProfile,
};

/// Validation or profile-loading failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuleError {
    UnsupportedSchemaVersion { found: u32, supported: u32 },
    DuplicateSource(String),
    DuplicateRule(String),
    EmptyField { subject: String, field: String },
    UnknownSource { rule: String, source: String },
    InvalidPredicate { rule: String, reason: String },
    InvalidJson(String),
}

impl fmt::Display for RuleError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedSchemaVersion { found, supported } => write!(
                formatter,
                "unsupported standards schema version {found}; expected {supported}"
            ),
            Self::DuplicateSource(id) => write!(formatter, "duplicate source id `{id}`"),
            Self::DuplicateRule(id) => write!(formatter, "duplicate rule id `{id}`"),
            Self::EmptyField { subject, field } => {
                write!(formatter, "{subject} has an empty {field}")
            }
            Self::UnknownSource { rule, source } => {
                write!(formatter, "rule `{rule}` cites unknown source `{source}`")
            }
            Self::InvalidPredicate { rule, reason } => {
                write!(
                    formatter,
                    "rule `{rule}` has an invalid predicate: {reason}"
                )
            }
            Self::InvalidJson(message) => write!(formatter, "invalid standards JSON: {message}"),
        }
    }
}

impl std::error::Error for RuleError {}

/// Counts that keep non-results distinct from evaluated checks.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvaluationSummary {
    /// Passed, violation, or warning results.
    pub evaluated: usize,
    pub passed: usize,
    pub violations: usize,
    pub warnings: usize,
    pub exceptions: usize,
    pub not_applicable: usize,
    pub not_evaluated: usize,
}

impl EvaluationSummary {
    fn record(&mut self, outcome: RuleOutcome) {
        match outcome {
            RuleOutcome::Passed => {
                self.evaluated += 1;
                self.passed += 1;
            }
            RuleOutcome::Violation => {
                self.evaluated += 1;
                self.violations += 1;
            }
            RuleOutcome::Warning => {
                self.evaluated += 1;
                self.warnings += 1;
            }
            RuleOutcome::Exception => self.exceptions += 1,
            RuleOutcome::NotApplicable => self.not_applicable += 1,
            RuleOutcome::NotEvaluated => self.not_evaluated += 1,
        }
    }
}

/// The result for one rule, including its citation for UI display.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RuleResult {
    pub rule_id: String,
    pub outcome: RuleOutcome,
    pub severity: RuleSeverity,
    pub citation: Citation,
    pub detail: String,
}

/// Results in profile rule order, with separate summary counts.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EvaluationReport {
    pub summary: EvaluationSummary,
    pub results: Vec<RuleResult>,
}

/// A validated profile that can be evaluated repeatedly against JSON contexts.
#[derive(Clone, Debug)]
pub struct RuleEngine {
    profile: StandardsProfile,
}

impl RuleEngine {
    /// Validate a profile and construct an engine.
    pub fn new(profile: StandardsProfile) -> Result<Self, RuleError> {
        Self::validate(&profile)?;
        Ok(Self { profile })
    }

    /// Parse and validate a JSON profile.
    pub fn from_json(input: &str) -> Result<Self, RuleError> {
        let profile = serde_json::from_str(input)
            .map_err(|error| RuleError::InvalidJson(error.to_string()))?;
        Self::new(profile)
    }

    /// Return the validated profile.
    pub fn profile(&self) -> &StandardsProfile {
        &self.profile
    }

    /// Check identifiers, citations, and predicate structure.
    pub fn validate(profile: &StandardsProfile) -> Result<(), RuleError> {
        if profile.schema_version != SCHEMA_VERSION {
            return Err(RuleError::UnsupportedSchemaVersion {
                found: profile.schema_version,
                supported: SCHEMA_VERSION,
            });
        }
        require_field("profile", "id", &profile.id)?;
        require_field("profile", "name", &profile.name)?;
        require_field("profile", "jurisdiction", &profile.jurisdiction)?;
        require_field("profile", "version", &profile.version)?;

        let mut source_ids = HashSet::new();
        for source in &profile.sources {
            let subject = format!("source `{}`", source.id);
            require_field(&subject, "id", &source.id)?;
            require_field(&subject, "publisher", &source.publisher)?;
            require_field(&subject, "title", &source.title)?;
            require_field(&subject, "edition", &source.version.edition)?;
            require_field(&subject, "url", &source.url)?;
            if !source_ids.insert(source.id.as_str()) {
                return Err(RuleError::DuplicateSource(source.id.clone()));
            }
        }

        let mut rule_ids = HashSet::new();
        for rule in &profile.rules {
            let subject = format!("rule `{}`", rule.id);
            require_field(&subject, "id", &rule.id)?;
            require_field(&subject, "title", &rule.title)?;
            require_field(&subject, "requirement", &rule.requirement)?;
            require_field(&subject, "source_id", &rule.citation.source_id)?;
            require_field(&subject, "section", &rule.citation.section)?;
            if !rule_ids.insert(rule.id.as_str()) {
                return Err(RuleError::DuplicateRule(rule.id.clone()));
            }
            if !source_ids.contains(rule.citation.source_id.as_str()) {
                return Err(RuleError::UnknownSource {
                    rule: rule.id.clone(),
                    source: rule.citation.source_id.clone(),
                });
            }
            validate_predicate(&rule.id, &rule.applicability)?;
            match &rule.check {
                Check::Automatic { predicate } => validate_predicate(&rule.id, predicate)?,
                Check::Manual { reason } => {
                    require_field(&subject, "manual reason", reason)?;
                }
            }
            for exception in &rule.exceptions {
                require_field(&subject, "exception reason", &exception.reason)?;
                validate_predicate(&rule.id, &exception.when)?;
            }
        }
        Ok(())
    }

    /// Evaluate every rule without mutating the profile or context.
    pub fn evaluate(&self, context: &Value) -> EvaluationReport {
        let mut report = EvaluationReport::default();
        for rule in &self.profile.rules {
            let (outcome, detail) = evaluate_rule(rule, context);
            report.summary.record(outcome);
            report.results.push(RuleResult {
                rule_id: rule.id.clone(),
                outcome,
                severity: rule.severity,
                citation: rule.citation.clone(),
                detail,
            });
        }
        report
    }
}

fn require_field(subject: &str, field: &str, value: &str) -> Result<(), RuleError> {
    if value.trim().is_empty() {
        return Err(RuleError::EmptyField {
            subject: subject.to_owned(),
            field: field.to_owned(),
        });
    }
    Ok(())
}

fn validate_predicate(rule: &str, predicate: &Predicate) -> Result<(), RuleError> {
    let invalid = |reason: &str| RuleError::InvalidPredicate {
        rule: rule.to_owned(),
        reason: reason.to_owned(),
    };
    match predicate {
        Predicate::Always | Predicate::Never => Ok(()),
        Predicate::Exists { field } => {
            if field.trim().is_empty() {
                Err(invalid("field path must not be empty"))
            } else {
                Ok(())
            }
        }
        Predicate::Compare { field, .. } => {
            if field.trim().is_empty() {
                Err(invalid("field path must not be empty"))
            } else {
                Ok(())
            }
        }
        Predicate::CompareFields {
            field, other_field, ..
        } => {
            if field.trim().is_empty() {
                return Err(invalid("field path must not be empty"));
            }
            if other_field.trim().is_empty() {
                return Err(invalid("comparison field path must not be empty"));
            }
            Ok(())
        }
        Predicate::In { field, values } => {
            if field.trim().is_empty() {
                return Err(invalid("field path must not be empty"));
            }
            if values.is_empty() {
                return Err(invalid("membership list must not be empty"));
            }
            Ok(())
        }
        Predicate::All { predicates } | Predicate::Any { predicates } => {
            for predicate in predicates {
                validate_predicate(rule, predicate)?;
            }
            Ok(())
        }
        Predicate::Not { predicate } => validate_predicate(rule, predicate),
    }
}

fn evaluate_rule(rule: &Rule, context: &Value) -> (RuleOutcome, String) {
    match evaluate_predicate(&rule.applicability, context) {
        Some(false) => {
            return (
                RuleOutcome::NotApplicable,
                "Rule does not apply to this context.".to_owned(),
            );
        }
        None => {
            return (
                RuleOutcome::NotEvaluated,
                "Applicability could not be determined from the supplied context.".to_owned(),
            );
        }
        Some(true) => {}
    }

    let mut exception_unknown = false;
    for exception in &rule.exceptions {
        match evaluate_predicate(&exception.when, context) {
            Some(true) => {
                return (
                    RuleOutcome::Exception,
                    format!("Exception: {}", exception.reason),
                );
            }
            None => exception_unknown = true,
            Some(false) => {}
        }
    }
    if exception_unknown {
        return (
            RuleOutcome::NotEvaluated,
            "Exception applicability could not be determined from the supplied context.".to_owned(),
        );
    }

    match &rule.check {
        Check::Manual { reason } => (
            RuleOutcome::NotEvaluated,
            format!("Manual review required: {reason}"),
        ),
        Check::Automatic { predicate } => match evaluate_predicate(predicate, context) {
            Some(true) => (RuleOutcome::Passed, "Automated check passed.".to_owned()),
            Some(false) => match rule.severity {
                RuleSeverity::Error => {
                    (RuleOutcome::Violation, "Automated check failed.".to_owned())
                }
                RuleSeverity::Warning => (
                    RuleOutcome::Warning,
                    "Automated check produced a warning.".to_owned(),
                ),
            },
            None => (
                RuleOutcome::NotEvaluated,
                "Automated check could not be evaluated from the supplied context.".to_owned(),
            ),
        },
    }
}

/// Three-valued evaluation: `None` means the context lacks usable data.
fn evaluate_predicate(predicate: &Predicate, context: &Value) -> Option<bool> {
    match predicate {
        Predicate::Always => Some(true),
        Predicate::Never => Some(false),
        Predicate::Exists { field } => Some(lookup(context, field).is_some()),
        Predicate::Compare {
            field,
            operator,
            value,
        } => {
            let actual = lookup(context, field)?;
            compare(actual, *operator, value)
        }
        Predicate::CompareFields {
            field,
            operator,
            other_field,
        } => compare(
            lookup(context, field)?,
            *operator,
            lookup(context, other_field)?,
        ),
        Predicate::In { field, values } => {
            let actual = lookup(context, field)?;
            Some(values.iter().any(|value| values_equal(actual, value)))
        }
        Predicate::All { predicates } => evaluate_all(predicates, context),
        Predicate::Any { predicates } => evaluate_any(predicates, context),
        Predicate::Not { predicate } => evaluate_predicate(predicate, context).map(|value| !value),
    }
}

fn evaluate_all(predicates: &[Predicate], context: &Value) -> Option<bool> {
    let mut unknown = false;
    for predicate in predicates {
        match evaluate_predicate(predicate, context) {
            Some(false) => return Some(false),
            None => unknown = true,
            Some(true) => {}
        }
    }
    (!unknown).then_some(true)
}

fn evaluate_any(predicates: &[Predicate], context: &Value) -> Option<bool> {
    let mut unknown = false;
    for predicate in predicates {
        match evaluate_predicate(predicate, context) {
            Some(true) => return Some(true),
            None => unknown = true,
            Some(false) => {}
        }
    }
    if unknown { None } else { Some(false) }
}

pub fn lookup<'a>(context: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.')
        .try_fold(context, |value, component| match value {
            Value::Object(object) => object.get(component),
            Value::Array(array) => component
                .parse::<usize>()
                .ok()
                .and_then(|index| array.get(index)),
            _ => None,
        })
}

fn compare(actual: &Value, operator: ComparisonOperator, expected: &Value) -> Option<bool> {
    match operator {
        ComparisonOperator::Eq => Some(values_equal(actual, expected)),
        ComparisonOperator::Ne => Some(!values_equal(actual, expected)),
        ComparisonOperator::Lt
        | ComparisonOperator::Lte
        | ComparisonOperator::Gt
        | ComparisonOperator::Gte => {
            let actual = actual.as_f64()?;
            let expected = expected.as_f64()?;
            Some(match operator {
                ComparisonOperator::Lt => actual < expected,
                ComparisonOperator::Lte => actual <= expected,
                ComparisonOperator::Gt => actual > expected,
                ComparisonOperator::Gte => actual >= expected,
                ComparisonOperator::Eq | ComparisonOperator::Ne => unreachable!(),
            })
        }
    }
}

fn values_equal(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Number(left), Value::Number(right)) => {
            if let (Some(left), Some(right)) = (left.as_i64(), right.as_i64()) {
                left == right
            } else if let (Some(left), Some(right)) = (left.as_u64(), right.as_u64()) {
                left == right
            } else if let (Some(left), Some(right)) = (left.as_f64(), right.as_f64()) {
                left == right
            } else {
                false
            }
        }
        _ => left == right,
    }
}
