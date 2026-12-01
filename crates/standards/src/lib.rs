//! Declarative standards profiles and deterministic rule evaluation.
//!
//! This crate does not contain standards text. Catalogs supply human-authored
//! rule summaries, citations, and machine-readable predicates.

pub mod engine;
pub mod model;

pub use engine::{EvaluationReport, EvaluationSummary, RuleEngine, RuleError, RuleResult, lookup};
pub use model::{
    Check, Citation, ComparisonOperator, DocumentVersion, Predicate, Rule, RuleException,
    RuleOutcome, RuleSeverity, SCHEMA_VERSION, StandardSource, StandardsProfile,
};
