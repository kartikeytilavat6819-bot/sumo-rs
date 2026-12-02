//! The wire report the browser bridge serves: groupings, counts, citations.

use standards_adapter::{
    Adapter, REPORT_SCHEMA_VERSION, StandardsCounts, StandardsReport, evaluate_scenario_json,
};

const SAMPLE_SCENARIO: &str = include_str!("../../../data/scenarios/sample-ma-intersection.json");

fn sample_scenario() -> scenario::Scenario {
    scenario::scenario_from_json(SAMPLE_SCENARIO).unwrap()
}

fn sample_report() -> StandardsReport {
    Adapter::load_massachusetts()
        .unwrap()
        .evaluate_scenario_report(&sample_scenario())
}

#[test]
fn report_groups_every_catalog_and_names_the_scenario_revision() {
    let report = sample_report();
    assert_eq!(report.schema_version, REPORT_SCHEMA_VERSION);
    assert_eq!(report.scenario.id, "ma-intersection");
    assert_eq!(report.scenario.revision, 1);
    assert_eq!(
        report
            .catalogs
            .iter()
            .map(|catalog| catalog.id.as_str())
            .collect::<Vec<_>>(),
        ["ma-design", "ma-mutcd", "mbta", "ma-bike", "ma-streetscape"]
    );
    assert!(report.catalogs.iter().all(|catalog| !catalog.results.is_empty()));
    assert!(report.catalogs.iter().all(|catalog| !catalog.version.is_empty()));
}

#[test]
fn headline_counts_add_up_and_keep_warnings_separate() {
    let report = sample_report();
    let mut summed = StandardsCounts::default();
    let mut rules = 0;
    for catalog in &report.catalogs {
        let mut own = StandardsCounts::default();
        for result in &catalog.results {
            own.record(outcome_of(&result.outcome));
        }
        assert_eq!(own, catalog.counts, "catalog `{}` counts drifted", catalog.id);
        summed.add(&own);
        rules += catalog.results.len();
    }
    assert_eq!(report.counts, summed);
    assert_eq!(report.counts.evaluated, report.counts.passed + report.counts.error);
    assert_eq!(
        rules,
        report.counts.evaluated
            + report.counts.warning
            + report.counts.exception
            + report.counts.not_evaluated_total()
    );
}

#[test]
fn every_result_names_its_source_edition_and_section() {
    for catalog in sample_report().catalogs {
        for result in &catalog.results {
            assert!(!result.rule_id.is_empty(), "{} has a rule id", catalog.id);
            assert!(!result.title.is_empty());
            assert!(!result.requirement.is_empty());
            assert!(!result.applicability.is_empty());
            assert!(!result.section.is_empty(), "{} cites a section", result.rule_id);
            assert!(!result.detail.is_empty());
            let source = &result.source;
            assert!(!source.id.is_empty());
            assert!(!source.publisher.is_empty());
            assert!(!source.title.is_empty());
            assert!(!source.edition.is_empty());
            assert!(
                source.url.starts_with("https://"),
                "{} lacks a public source url",
                result.rule_id
            );
            assert!(matches!(result.severity.as_str(), "error" | "warning"));
        }
    }
}

#[test]
fn automated_rules_record_the_scenario_inputs_they_read() {
    let report = sample_report();
    let mut automated = 0;
    for catalog in &report.catalogs {
        for result in &catalog.results {
            if result.detail.starts_with("Manual review required") {
                continue;
            }
            automated += 1;
            assert!(
                !result.inputs.is_empty(),
                "{} reads no scenario field, yet ran an automated check",
                result.rule_id
            );
            let mut paths: Vec<&str> = Vec::new();
            for input in &result.inputs {
                assert!(!input.path.is_empty());
                assert!(!paths.contains(&input.path.as_str()), "duplicate input path");
                paths.push(&input.path);
            }
        }
    }
    assert!(automated > 0, "no automated rule was reported");
}

#[test]
fn json_report_is_deterministic_and_round_trips() {
    let first = evaluate_scenario_json(SAMPLE_SCENARIO).unwrap();
    let second = evaluate_scenario_json(SAMPLE_SCENARIO).unwrap();
    assert_eq!(first, second);

    let parsed: StandardsReport = serde_json::from_str(&first).unwrap();
    assert_eq!(parsed, sample_report());
    let value: serde_json::Value = serde_json::from_str(&first).unwrap();
    assert_eq!(value["schemaVersion"], serde_json::json!(1));
    assert!(value["counts"]["notApplicable"].is_number());
    assert!(value["counts"]["notEvaluated"].is_number());
    assert!(value["catalogs"][0]["results"][0]["ruleId"].is_string());
    assert!(value["catalogs"][0]["results"][0]["source"]["url"].is_string());
}

#[test]
fn json_entry_point_rejects_an_invalid_document() {
    let error = evaluate_scenario_json("{}").unwrap_err();
    assert_eq!(error.code, "invalid_scenario");
    assert!(!error.message.is_empty());
}

fn greenery_outcomes(report: &StandardsReport) -> Vec<(String, String)> {
    report
        .catalogs
        .iter()
        .find(|catalog| catalog.id == "ma-streetscape")
        .unwrap()
        .results
        .iter()
        .map(|result| (result.rule_id.clone(), result.outcome.clone()))
        .collect()
}

#[test]
fn greenery_is_not_evaluated_without_a_recorded_requirement() {
    let outcomes = greenery_outcomes(&sample_report());
    assert_eq!(
        outcomes,
        [
            ("MA-GREEN-001".to_owned(), "not_evaluated".to_owned()),
            ("MA-GREEN-002".to_owned(), "not_evaluated".to_owned()),
            ("MA-GREEN-003".to_owned(), "not_evaluated".to_owned()),
        ]
    );
}

#[test]
fn greenery_compares_only_against_a_sourced_local_requirement() {
    let adapter = Adapter::load_massachusetts().unwrap();
    let overlay = serde_json::json!({"landscape": {
        "requirement_source": "Town tree bylaw s.4 (example)",
        "street_trees_required": 6,
        "street_trees_provided": 4,
        "planted_area_required_sq_ft": 400,
        "planted_area_provided_sq_ft": 450,
        "public_shade_trees_removed": 2,
        "tree_warden_hearing_held": true,
        "within_state_highway": false
    }});
    let report = adapter
        .evaluate_scenario_report_with(&sample_scenario(), &overlay)
        .unwrap();
    assert_eq!(
        greenery_outcomes(&report),
        [
            ("MA-GREEN-001".to_owned(), "error".to_owned()),
            ("MA-GREEN-002".to_owned(), "pass".to_owned()),
            ("MA-GREEN-003".to_owned(), "pass".to_owned()),
        ]
    );

    // A required amount without its source is not evaluated, never assumed.
    let unsourced = serde_json::json!({"landscape": {
        "street_trees_required": 6,
        "street_trees_provided": 4
    }});
    let report = adapter
        .evaluate_scenario_report_with(&sample_scenario(), &unsourced)
        .unwrap();
    assert_eq!(greenery_outcomes(&report)[0].1, "not_evaluated");
}

#[test]
fn context_overlay_cannot_replace_scenario_values() {
    let adapter = Adapter::load_massachusetts().unwrap();
    let error = adapter
        .evaluate_scenario_report_with(&sample_scenario(), &serde_json::json!({"signal": {}}))
        .unwrap_err();
    assert_eq!(error.code, "invalid_context");
    assert!(error.message.contains("`signal`"));
    let error = standards_adapter::evaluate_scenario_json_with_context(SAMPLE_SCENARIO, Some("[]"))
        .unwrap_err();
    assert_eq!(error.code, "invalid_context");
}

#[test]
fn signalized_sample_ships_cited_los_thresholds() {
    let report = sample_report();
    let model = &report.delay_quality;
    assert_eq!(model.control, "signalized");
    assert_eq!(model.bands.len(), 6);
    assert_eq!(model.bands[0].max_delay_s, Some(10.0));
    assert_eq!(model.bands[5].max_delay_s, None);
    assert!(model.source.url.starts_with("https://"));
    let value: serde_json::Value =
        serde_json::from_str(&evaluate_scenario_json(SAMPLE_SCENARIO).unwrap()).unwrap();
    assert_eq!(value["delayQuality"]["bands"][4]["maxDelayS"], serde_json::json!(80.0));
}

fn outcome_of(name: &str) -> standards::RuleOutcome {
    match name {
        "pass" => standards::RuleOutcome::Passed,
        "error" => standards::RuleOutcome::Violation,
        "warning" => standards::RuleOutcome::Warning,
        "exception" => standards::RuleOutcome::Exception,
        "not_applicable" => standards::RuleOutcome::NotApplicable,
        "not_evaluated" => standards::RuleOutcome::NotEvaluated,
        other => panic!("unexpected outcome `{other}`"),
    }
}
