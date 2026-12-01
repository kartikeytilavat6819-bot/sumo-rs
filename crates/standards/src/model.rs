//! Serializable schema for a versioned standards profile.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Current standards profile schema version.
pub const SCHEMA_VERSION: u32 = 1;

/// A named collection of sources and rules for one jurisdiction and version.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StandardsProfile {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub jurisdiction: String,
    pub version: String,
    pub sources: Vec<StandardSource>,
    pub rules: Vec<Rule>,
}

/// A public standards document used by a profile.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StandardSource {
    pub id: String,
    pub publisher: String,
    pub title: String,
    pub version: DocumentVersion,
    pub url: String,
}

/// The exact edition and revision represented by a source.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DocumentVersion {
    pub edition: String,
    #[serde(default)]
    pub revision: Option<String>,
    #[serde(default)]
    pub effective_on: Option<String>,
}

/// A pinpoint reference within a source.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Citation {
    pub source_id: String,
    pub section: String,
    #[serde(default)]
    pub locator: Option<String>,
}

/// One reviewable standards requirement.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub id: String,
    pub title: String,
    /// A human-authored summary, not copied publication text.
    pub requirement: String,
    pub citation: Citation,
    pub severity: RuleSeverity,
    pub applicability: Predicate,
    pub check: Check,
    #[serde(default)]
    pub exceptions: Vec<RuleException>,
}

/// Consequence assigned to a failed automated check.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleSeverity {
    Error,
    Warning,
}

/// A condition under which a documented exception applies.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RuleException {
    pub reason: String,
    pub when: Predicate,
}

/// How a rule is evaluated.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Check {
    Automatic { predicate: Predicate },
    Manual { reason: String },
}

/// A safe, declarative predicate over a JSON evaluation context.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Predicate {
    Always,
    Never,
    Exists {
        field: String,
    },
    Compare {
        field: String,
        operator: ComparisonOperator,
        value: Value,
    },
    /// Compare one context field against another, for rules such as
    /// "the dwell zone is at least one bus length".
    CompareFields {
        field: String,
        operator: ComparisonOperator,
        other_field: String,
    },
    In {
        field: String,
        values: Vec<Value>,
    },
    All {
        predicates: Vec<Predicate>,
    },
    Any {
        predicates: Vec<Predicate>,
    },
    Not {
        predicate: Box<Predicate>,
    },
}

/// Operators supported by [`Predicate::Compare`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComparisonOperator {
    Eq,
    Ne,
    Lt,
    Lte,
    Gt,
    Gte,
}

/// A mutually exclusive result for one rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleOutcome {
    Passed,
    Violation,
    Warning,
    Exception,
    NotApplicable,
    NotEvaluated,
}
