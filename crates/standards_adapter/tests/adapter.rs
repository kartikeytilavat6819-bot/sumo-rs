use serde_json::{Map, Value, json};
use standards::{RuleEngine, RuleOutcome, StandardsProfile};
use standards_adapter::{Adapter, scenario_to_context};

const MBTA_CATALOG: &str = include_str!("../../../data/standards/mbta/catalog.json");
const BIKE_CATALOG: &str = include_str!("../../../data/standards/ma-bike/catalog.json");
const MUTCD_CASES: &str = include_str!("../../../data/standards/ma-mutcd/tests/sample_cases.json");
const SAMPLE_SCENARIO: &str = include_str!("../../../data/scenarios/sample-ma-intersection.json");

fn sample_scenario() -> scenario::Scenario {
    scenario::scenario_from_json(SAMPLE_SCENARIO).unwrap()
}

fn catalog_report<'a>(
    reports: &'a [standards_adapter::AdapterReport],
    catalog: &str,
) -> &'a standards_adapter::AdapterReport {
    reports
        .iter()
        .find(|report| report.catalog == catalog)
        .unwrap_or_else(|| panic!("catalog `{catalog}` was not evaluated"))
}

fn rule_engine(profile: &StandardsProfile, rule_id: &str) -> RuleEngine {
    let mut single = profile.clone();
    single.rules = vec![
        single
            .rules
            .iter()
            .find(|rule| rule.id == rule_id)
            .unwrap_or_else(|| panic!("rule `{rule_id}` is not in the profile"))
            .clone(),
    ];
    RuleEngine::new(single).unwrap()
}

/// Merge `patch` into `base`, expanding dotted keys such as `stop.placement`
/// into the nested objects the engine looks up. The catalogs state their test
/// contexts and inputs that way.
fn merge(base: &mut Value, patch: &Value) {
    let (Some(base), Some(patch)) = (base.as_object_mut(), patch.as_object()) else {
        return;
    };
    for (key, value) in patch {
        match key.split_once('.') {
            Some((head, tail)) => {
                let slot = base.entry(head.to_owned()).or_insert_with(|| json!({}));
                let mut nested = Map::new();
                nested.insert(tail.to_owned(), value.clone());
                merge(slot, &Value::Object(nested));
            }
            None => {
                let slot = base.entry(key.to_owned()).or_insert(Value::Null);
                if slot.is_object() && value.is_object() {
                    merge(slot, value);
                } else {
                    *slot = value.clone();
                }
            }
        }
    }
}

fn outcome_name(outcome: RuleOutcome) -> &'static str {
    match outcome {
        RuleOutcome::Passed => "pass",
        RuleOutcome::Violation => "error",
        RuleOutcome::Warning => "warning",
        RuleOutcome::Exception => "exception",
        RuleOutcome::NotApplicable => "not_applicable",
        RuleOutcome::NotEvaluated => "not_evaluated",
    }
}

#[test]
fn loads_all_massachusetts_catalogs() {
    let adapter = Adapter::load_massachusetts().unwrap();
    assert_eq!(
        adapter.catalog_ids(),
        ["ma-design", "ma-mutcd", "mbta", "ma-bike", "ma-streetscape"]
    );
    for catalog in adapter.catalog_ids() {
        let profile = adapter.profile(catalog).unwrap();
        assert!(!profile.sources.is_empty(), "{catalog} has no sources");
        assert!(!profile.rules.is_empty(), "{catalog} has no rules");
        for rule in &profile.rules {
            assert!(
                profile.sources.iter().any(|s| s.id == rule.citation.source_id),
                "{} cites unknown source {}",
                rule.id,
                rule.citation.source_id
            );
        }
    }
}

#[test]
fn scenario_maps_to_nested_context_in_catalog_units() {
    let context = scenario_to_context(&sample_scenario());

    assert_eq!(context["roadway"]["pedestrians_legally_allowed"], json!(true));
    assert_eq!(
        context["roadway"]["posted_speed_mph"].as_f64().unwrap(),
        13.89 * 2.2369362920544
    );
    assert_eq!(context["street"]["through_lanes"], json!(1));
    assert_eq!(context["intersection"]["signalized"], json!(true));
    assert_eq!(context["signal"]["signalized"], json!(true));
    assert_eq!(context["facility"]["operation"], json!("one-way"));
    assert_eq!(
        context["facility"]["bike_lane_width_ft"].as_f64().unwrap(),
        2.0 * 3.2808399
    );
    // One bicycle every 10 s is 360 bicycles per peak hour.
    assert_eq!(context["facility"]["peak_bike_volume"], json!(360.0));
    assert_eq!(context["cross_section"]["bike"]["width_ft"], context["facility"]["bike_lane_width_ft"]);
    assert_eq!(context["fleet"]["bus_length_ft"], json!(40.0));
    assert_eq!(
        context["design"]["dwell_zone_length_ft"].as_f64().unwrap(),
        20.0 * 3.2808399
    );
    assert_eq!(context["transit"]["stop"]["exists"], json!(true));
    assert_eq!(context["bus"]["stop_present"], json!(true));
}

#[test]
fn every_result_is_linked_to_its_source_document() {
    let adapter = Adapter::load_massachusetts().unwrap();
    let reports = adapter.evaluate_scenario(&sample_scenario());
    assert_eq!(reports.len(), 5);

    for report in &reports {
        assert_eq!(report.summary.evaluated, report.summary.passed + report.summary.violations + report.summary.warnings);
        let counted = report.summary.evaluated
            + report.summary.exceptions
            + report.summary.not_applicable
            + report.summary.not_evaluated;
        assert_eq!(counted, report.results.len(), "{}", report.catalog);
        for result in &report.results {
            assert!(!result.section.is_empty(), "{} has no section", result.rule_id);
            assert!(!result.source.url.is_empty(), "{} has no source url", result.rule_id);
            assert!(!result.source.edition.is_empty(), "{} has no edition", result.rule_id);
            assert!(!result.title.is_empty(), "{} has no title", result.rule_id);
        }
    }

    let mut evaluated = 0;
    for report in &reports {
        evaluated += report.summary.evaluated;
        assert!(
            report.summary.not_evaluated > 0,
            "{} evaluated everything",
            report.catalog
        );
    }
    assert!(
        evaluated > 0,
        "the sample scenario should produce at least some evaluated checks"
    );
}

#[test]
fn a_narrow_bike_lane_warns_with_its_citation() {
    let adapter = Adapter::load_massachusetts().unwrap();
    let reports = adapter.evaluate(&json!({
        "facility": {"operation": "one-way", "bike_lane_width_ft": 6.0, "peak_bike_volume": 100},
        "design": {"design_tier": "recommended"}
    }));
    let bike = catalog_report(&reports, "ma-bike");
    let result = bike
        .results
        .iter()
        .find(|result| result.rule_id == "MA-BIKE-WIDTH-001")
        .unwrap();
    assert_eq!(result.outcome, RuleOutcome::Warning);
    assert_eq!(result.severity, standards::RuleSeverity::Warning);
    assert_eq!(result.section, "Chapter 3, Section 3.3.2, Exhibit 3H, p. 30-31");
    assert!(result.source.url.starts_with("https://www.mass.gov/"));
    assert_eq!(result.source.edition, "2015");
}

#[test]
fn an_empty_context_never_claims_a_pass_or_a_violation() {
    let adapter = Adapter::load_massachusetts().unwrap();
    for report in adapter.evaluate(&json!({})) {
        if report.catalog == "ma-design" {
            // The design profile is authored directly in the schema and may use
            // existence predicates that are decidable without any input.
            continue;
        }
        assert_eq!(report.summary.violations, 0, "{}", report.catalog);
        assert_eq!(report.summary.warnings, 0, "{}", report.catalog);
        assert_eq!(report.summary.passed, 0, "{}", report.catalog);
    }
}

#[test]
fn mbta_and_bike_catalog_cases_produce_the_expected_outcomes() {
    let adapter = Adapter::load_massachusetts().unwrap();
    let mut checked = 0;

    for (catalog, json) in [("mbta", MBTA_CATALOG), ("ma-bike", BIKE_CATALOG)] {
        let file: Value = serde_json::from_str(json).unwrap();
        let defaults = &file["test_defaults"]["context"];
        let profile = adapter.profile(catalog).unwrap();
        for rule in file["rules"].as_array().unwrap() {
            let rule_id = rule["id"].as_str().unwrap();
            let engine = rule_engine(profile, rule_id);
            for case in rule["tests"].as_array().unwrap() {
                let mut context = json!({});
                merge(&mut context, defaults);
                merge(&mut context, &case["context"]);
                merge(&mut context, &case["input"]);
                let outcome = engine.evaluate(&context).results[0].outcome;
                let name = case["name"].as_str().unwrap_or_default();
                let expected = case["expected"].as_str().unwrap();
                if expected == "information" {
                    // Planning factors carry no pass/fail verdict, so the adapter
                    // reports them as a manual item.
                    assert_eq!(
                        outcome,
                        RuleOutcome::NotEvaluated,
                        "{rule_id} / {name} is an information rule"
                    );
                } else {
                    assert_eq!(outcome_name(outcome), expected, "{rule_id} / {name}");
                }
                checked += 1;
            }
        }
    }

    assert!(checked > 200, "only {checked} catalog cases ran");
}

#[test]
fn mutcd_sample_cases_produce_the_expected_outcomes() {
    let adapter = Adapter::load_massachusetts().unwrap();
    let profile = adapter.profile("ma-mutcd").unwrap();
    let file: Value = serde_json::from_str(MUTCD_CASES).unwrap();

    for case in file["cases"].as_array().unwrap() {
        let rule_id = case["rule"].as_str().unwrap();
        let engine = rule_engine(profile, rule_id);
        let context = case["inputs"].clone();
        let outcome = engine.evaluate(&context).results[0].outcome;
        let case_name = format!(
            "{}: {}",
            case["id"].as_str().unwrap_or_default(),
            case["description"].as_str().unwrap_or_default()
        );
        // The sample cases say "fail" for any design that does not meet the
        // amendment; the catalog's own severity decides whether that is a
        // violation (standard) or a warning (guidance).
        match case["expect"].as_str().unwrap() {
            "pass" => assert_eq!(outcome, RuleOutcome::Passed, "{case_name}"),
            "fail" => assert!(
                matches!(outcome, RuleOutcome::Violation | RuleOutcome::Warning),
                "{case_name} gave {outcome:?}"
            ),
            other => panic!("unknown MUTCD expectation `{other}`"),
        }
    }
}

fn rule_outcome(reports: &[standards_adapter::AdapterReport], rule_id: &str) -> RuleOutcome {
    reports
        .iter()
        .flat_map(|report| &report.results)
        .find(|result| result.rule_id == rule_id)
        .unwrap_or_else(|| panic!("rule `{rule_id}` was not evaluated"))
        .outcome
}

#[test]
fn scenario_context_lets_area_and_sidewalk_rules_evaluate() {
    let adapter = Adapter::load_massachusetts().unwrap();
    let mut scenario = sample_scenario();
    assert!(scenario.context.is_none());
    let before = adapter.evaluate_scenario(&scenario);
    assert_eq!(rule_outcome(&before, "MA-PED-001"), RuleOutcome::NotEvaluated);

    scenario.context = Some(scenario::ScenarioContext {
        area_type: Some(scenario::AreaType::UrbanResidential),
        urbanized: Some(true),
        sidewalk_left: Some(true),
        sidewalk_right: Some(false),
        pedestrians_legally_allowed: Some(true),
        transit_service: Some(true),
        inferred: vec!["area_type".into(), "urbanized".into()],
        ..scenario::ScenarioContext::default()
    });
    scenario::validate_scenario(&scenario).unwrap();
    let context = scenario_to_context(&scenario);
    assert_eq!(context["area"]["type"], json!("urban_residential"));
    assert_eq!(context["cross_section"]["sidewalk"]["present_right"], json!(false));
    assert_eq!(context["transit"]["route_exists"], json!(true));
    // A missing right sidewalk in an urbanized area is now a reported violation.
    let after = adapter.evaluate_scenario(&scenario);
    assert_eq!(rule_outcome(&after, "MA-PED-001"), RuleOutcome::Violation);

    scenario.context.as_mut().unwrap().sidewalk_right = Some(true);
    let after = adapter.evaluate_scenario(&scenario);
    assert_eq!(rule_outcome(&after, "MA-PED-001"), RuleOutcome::Passed);
}
