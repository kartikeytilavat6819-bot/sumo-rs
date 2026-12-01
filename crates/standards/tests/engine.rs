use serde_json::{Value, json};
use standards::{
    Check, Citation, ComparisonOperator, DocumentVersion, Predicate, Rule, RuleEngine, RuleError,
    RuleException, RuleOutcome, RuleSeverity, SCHEMA_VERSION, StandardSource, StandardsProfile,
};

fn source() -> StandardSource {
    StandardSource {
        id: "synthetic".to_owned(),
        publisher: "Test Authority".to_owned(),
        title: "Synthetic Test Standard".to_owned(),
        version: DocumentVersion {
            edition: "First".to_owned(),
            revision: Some("A".to_owned()),
            effective_on: Some("2026-01-01".to_owned()),
        },
        url: "https://example.invalid/synthetic".to_owned(),
    }
}

fn citation() -> Citation {
    Citation {
        source_id: "synthetic".to_owned(),
        section: "1.1".to_owned(),
        locator: None,
    }
}

fn rule(id: &str, severity: RuleSeverity, applicability: Predicate, check: Predicate) -> Rule {
    Rule {
        id: id.to_owned(),
        title: format!("Synthetic rule {id}"),
        requirement: "Human-authored synthetic requirement.".to_owned(),
        citation: citation(),
        severity,
        applicability,
        check: Check::Automatic { predicate: check },
        exceptions: Vec::new(),
    }
}

fn profile(rules: Vec<Rule>) -> StandardsProfile {
    StandardsProfile {
        schema_version: SCHEMA_VERSION,
        id: "synthetic-profile".to_owned(),
        name: "Synthetic Profile".to_owned(),
        jurisdiction: "US-TEST".to_owned(),
        version: "1".to_owned(),
        sources: vec![source()],
        rules,
    }
}

fn compare(field: &str, operator: ComparisonOperator, value: Value) -> Predicate {
    Predicate::Compare {
        field: field.to_owned(),
        operator,
        value,
    }
}

#[test]
fn automated_rules_report_passes_violations_and_warnings_separately() {
    let engine = RuleEngine::new(profile(vec![
        rule(
            "width",
            RuleSeverity::Error,
            Predicate::Always,
            compare("width_m", ComparisonOperator::Gte, json!(3.0)),
        ),
        rule(
            "speed",
            RuleSeverity::Warning,
            Predicate::Always,
            compare("speed_mph", ComparisonOperator::Lte, json!(30)),
        ),
    ]))
    .unwrap();

    let failing = engine.evaluate(&json!({"width_m": 2.5, "speed_mph": 31}));
    assert_eq!(failing.results[0].outcome, RuleOutcome::Violation);
    assert_eq!(failing.results[1].outcome, RuleOutcome::Warning);
    assert_eq!(failing.summary.evaluated, 2);
    assert_eq!(failing.summary.violations, 1);
    assert_eq!(failing.summary.warnings, 1);
    assert_eq!(failing.results[0].citation.source_id, "synthetic");

    let passing = engine.evaluate(&json!({"width_m": 3, "speed_mph": 30}));
    assert_eq!(passing.summary.passed, 2);
    assert_eq!(passing.summary.evaluated, 2);
    assert_eq!(passing.summary.violations, 0);
}

#[test]
fn inapplicable_unknown_and_missing_checks_are_not_evaluated() {
    let engine = RuleEngine::new(profile(vec![
        rule(
            "not-applicable",
            RuleSeverity::Error,
            compare("facility", ComparisonOperator::Eq, json!("bike_lane")),
            Predicate::Always,
        ),
        rule(
            "unknown-applicability",
            RuleSeverity::Error,
            compare("facility", ComparisonOperator::Eq, json!("bike_lane")),
            Predicate::Always,
        ),
        rule(
            "missing-check-value",
            RuleSeverity::Error,
            Predicate::Always,
            compare("width_m", ComparisonOperator::Gte, json!(3.0)),
        ),
    ]))
    .unwrap();

    let arterial = engine.evaluate(&json!({"facility": "arterial"}));
    assert_eq!(arterial.results[0].outcome, RuleOutcome::NotApplicable);
    assert_eq!(arterial.results[1].outcome, RuleOutcome::NotApplicable);
    assert_eq!(arterial.results[2].outcome, RuleOutcome::NotEvaluated);
    assert_eq!(arterial.summary.evaluated, 0);
    assert_eq!(arterial.summary.not_applicable, 2);
    assert_eq!(arterial.summary.not_evaluated, 1);

    let missing = engine.evaluate(&json!({}));
    assert_eq!(missing.results[0].outcome, RuleOutcome::NotEvaluated);
    assert_eq!(missing.results[1].outcome, RuleOutcome::NotEvaluated);
    assert_eq!(missing.results[2].outcome, RuleOutcome::NotEvaluated);
    assert_eq!(missing.summary.not_evaluated, 3);
}

#[test]
fn unusable_value_types_do_not_create_violations() {
    let engine = RuleEngine::new(profile(vec![rule(
        "width",
        RuleSeverity::Error,
        Predicate::Always,
        compare("width_m", ComparisonOperator::Gte, json!(3.0)),
    )]))
    .unwrap();

    let report = engine.evaluate(&json!({"width_m": "wide"}));
    assert_eq!(report.results[0].outcome, RuleOutcome::NotEvaluated);
    assert_eq!(report.summary.violations, 0);
}

#[test]
fn exceptions_and_manual_checks_have_distinct_outcomes() {
    let mut excepted = rule(
        "excepted",
        RuleSeverity::Error,
        Predicate::Always,
        compare("width_m", ComparisonOperator::Gte, json!(3.0)),
    );
    excepted.exceptions.push(RuleException {
        reason: "Authorized test variance".to_owned(),
        when: compare("variance_approved", ComparisonOperator::Eq, json!(true)),
    });

    let mut manual = rule(
        "manual",
        RuleSeverity::Error,
        Predicate::Always,
        Predicate::Always,
    );
    manual.check = Check::Manual {
        reason: "Requires professional review".to_owned(),
    };

    let mut unknown_exception = rule(
        "unknown-exception",
        RuleSeverity::Error,
        Predicate::Always,
        compare("width_m", ComparisonOperator::Gte, json!(3.0)),
    );
    unknown_exception.exceptions.push(RuleException {
        reason: "Approval status is unavailable".to_owned(),
        when: compare("variance_approved", ComparisonOperator::Eq, json!(true)),
    });

    let engine = RuleEngine::new(profile(vec![excepted, manual, unknown_exception])).unwrap();
    let approved = engine.evaluate(&json!({
        "width_m": 2.5,
        "variance_approved": true
    }));
    assert_eq!(approved.results[0].outcome, RuleOutcome::Exception);
    assert_eq!(approved.results[1].outcome, RuleOutcome::NotEvaluated);
    assert_eq!(approved.results[2].outcome, RuleOutcome::Exception);
    assert_eq!(approved.summary.exceptions, 2);
    assert_eq!(approved.summary.not_evaluated, 1);

    let declined = engine.evaluate(&json!({
        "width_m": 2.5,
        "variance_approved": false
    }));
    assert_eq!(declined.results[0].outcome, RuleOutcome::Violation);
    assert_eq!(declined.results[2].outcome, RuleOutcome::Violation);
    assert_eq!(declined.summary.violations, 2);

    let missing_approval = engine.evaluate(&json!({"width_m": 2.5}));
    assert_eq!(
        missing_approval.results[0].outcome,
        RuleOutcome::NotEvaluated
    );
    assert_eq!(
        missing_approval.results[2].outcome,
        RuleOutcome::NotEvaluated
    );
}

#[test]
fn boolean_composition_preserves_unknown_values() {
    let engine = RuleEngine::new(profile(vec![
        rule(
            "all-unknown",
            RuleSeverity::Error,
            Predicate::All {
                predicates: vec![
                    Predicate::Always,
                    compare("missing", ComparisonOperator::Eq, json!(true)),
                ],
            },
            Predicate::Always,
        ),
        rule(
            "any-true",
            RuleSeverity::Error,
            Predicate::Any {
                predicates: vec![
                    Predicate::Always,
                    Predicate::Exists {
                        field: "missing".to_owned(),
                    },
                ],
            },
            Predicate::Always,
        ),
        rule(
            "not",
            RuleSeverity::Error,
            Predicate::Always,
            Predicate::Not {
                predicate: Box::new(compare("mode", ComparisonOperator::Eq, json!("car"))),
            },
        ),
        rule(
            "any-check-true",
            RuleSeverity::Error,
            Predicate::Always,
            Predicate::Any {
                predicates: vec![
                    compare("width_m", ComparisonOperator::Gte, json!(3.0)),
                    compare("mode", ComparisonOperator::Eq, json!("bus")),
                ],
            },
        ),
    ]))
    .unwrap();

    let report = engine.evaluate(&json!({"mode": "bus"}));
    assert_eq!(report.results[0].outcome, RuleOutcome::NotEvaluated);
    assert_eq!(report.results[1].outcome, RuleOutcome::Passed);
    assert_eq!(report.results[2].outcome, RuleOutcome::Passed);
    assert_eq!(report.results[3].outcome, RuleOutcome::Passed);
}

#[test]
fn nested_paths_array_indexes_and_membership_are_supported() {
    let engine = RuleEngine::new(profile(vec![rule(
        "lane-mode",
        RuleSeverity::Error,
        Predicate::In {
            field: "mode".to_owned(),
            values: vec![json!("bus"), json!("bike")],
        },
        compare(
            "facility.lanes.0.width_m",
            ComparisonOperator::Gte,
            json!(3.0),
        ),
    )]))
    .unwrap();

    let report = engine.evaluate(&json!({
        "mode": "bus",
        "facility": {"lanes": [{"width_m": 3.5}]}
    }));
    assert_eq!(report.results[0].outcome, RuleOutcome::Passed);
}

#[test]
fn field_to_field_comparison_uses_both_values() {
    let engine = RuleEngine::new(profile(vec![rule(
        "dwell-zone",
        RuleSeverity::Error,
        Predicate::Always,
        Predicate::CompareFields {
            field: "design.dwell_zone_length_ft".to_owned(),
            operator: ComparisonOperator::Gte,
            other_field: "fleet.bus_length_ft".to_owned(),
        },
    )]))
    .unwrap();

    let report = engine.evaluate(&json!({
        "design": {"dwell_zone_length_ft": 40},
        "fleet": {"bus_length_ft": 40}
    }));
    assert_eq!(report.results[0].outcome, RuleOutcome::Passed);

    let short = engine.evaluate(&json!({
        "design": {"dwell_zone_length_ft": 39.9},
        "fleet": {"bus_length_ft": 40}
    }));
    assert_eq!(short.results[0].outcome, RuleOutcome::Violation);

    let missing = engine.evaluate(&json!({"fleet": {"bus_length_ft": 40}}));
    assert_eq!(missing.results[0].outcome, RuleOutcome::NotEvaluated);
}

#[test]
fn invalid_profiles_are_rejected() {
    let mut unsupported = profile(Vec::new());
    unsupported.schema_version = 99;
    assert!(matches!(
        RuleEngine::new(unsupported),
        Err(RuleError::UnsupportedSchemaVersion {
            found: 99,
            supported: 1
        })
    ));

    let mut duplicate_source = profile(Vec::new());
    duplicate_source.sources.push(source());
    assert!(matches!(
        RuleEngine::new(duplicate_source),
        Err(RuleError::DuplicateSource(id)) if id == "synthetic"
    ));

    let mut duplicate_rule = profile(vec![rule(
        "same",
        RuleSeverity::Error,
        Predicate::Always,
        Predicate::Always,
    )]);
    duplicate_rule.rules.push(duplicate_rule.rules[0].clone());
    assert!(matches!(
        RuleEngine::new(duplicate_rule),
        Err(RuleError::DuplicateRule(id)) if id == "same"
    ));

    let mut unknown_source = profile(vec![rule(
        "citation",
        RuleSeverity::Error,
        Predicate::Always,
        Predicate::Always,
    )]);
    unknown_source.rules[0].citation.source_id = "missing".to_owned();
    assert!(matches!(
        RuleEngine::new(unknown_source),
        Err(RuleError::UnknownSource { .. })
    ));

    let invalid_predicate = profile(vec![rule(
        "bad-predicate",
        RuleSeverity::Error,
        Predicate::Exists {
            field: String::new(),
        },
        Predicate::Always,
    )]);
    assert!(matches!(
        RuleEngine::new(invalid_predicate),
        Err(RuleError::InvalidPredicate { .. })
    ));
}

#[test]
fn profiles_round_trip_through_json() {
    let original = profile(vec![rule(
        "width",
        RuleSeverity::Error,
        Predicate::Always,
        compare("width_m", ComparisonOperator::Gte, json!(3.0)),
    )]);
    let encoded = serde_json::to_string_pretty(&original).unwrap();
    let engine = RuleEngine::from_json(&encoded).unwrap();
    assert_eq!(engine.profile(), &original);
    assert_eq!(
        engine.evaluate(&json!({"width_m": 3.0})).results[0].outcome,
        RuleOutcome::Passed
    );
    assert!(matches!(
        RuleEngine::from_json("{"),
        Err(RuleError::InvalidJson(_))
    ));
}
