//! Versioned traffic-planning scenarios and baseline experiments.
//!
//! This crate defines product data only; it does not change SUMO behaviour.

pub mod model;
pub mod validation;

pub use model::*;
pub use validation::{
    experiment_from_json, experiment_to_json, scenario_from_json, scenario_to_json,
    validate_experiment, validate_scenario, DocumentError, ValidationErrors, ValidationIssue,
};
