use scenario::*;

fn sample_scenario() -> Scenario {
    Scenario {
        schema_version: SCHEMA_VERSION,
        id: "intersection".into(),
        revision: 1,
        name: "Sample signalized intersection".into(),
        road: RoadNetwork {
            nodes: vec![
                RoadNode {
                    id: "west".into(),
                    position: Point2 {
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                    },
                },
                RoadNode {
                    id: "center".into(),
                    position: Point2 {
                        x: 100.0,
                        y: 0.0,
                        z: 0.0,
                    },
                },
                RoadNode {
                    id: "east".into(),
                    position: Point2 {
                        x: 200.0,
                        y: 0.0,
                        z: 0.0,
                    },
                },
            ],
            edges: vec![RoadEdge {
                id: "in".into(),
                from_node: "west".into(),
                to_node: "center".into(),
                geometry: vec![
                    Point2 {
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                    },
                    Point2 {
                        x: 100.0,
                        y: 0.0,
                        z: 0.0,
                    },
                ],
                speed_limit_mps: 13.89,
                lanes: vec![Lane {
                    id: "car".into(),
                    use_: LaneUse::General,
                    direction: LaneDirection::Forward,
                    width_m: 3.5,
                    facility: None,
                    buffer_width_m: None,
                }],
            }],
            cross_section: None,
        },
        demand: DemandModel {
            flows: vec![DemandFlow {
                id: "commuters".into(),
                origin_edge: "in".into(),
                destination_edge: "in".into(),
                vehicle_type: VehicleType::Passenger,
                count: 10,
                start_s: 0.0,
                interval_s: 5.0,
            }],
        },
        signals: SignalModel {
            plans: vec![SignalPlan {
                id: "center-signal".into(),
                node_id: "center".into(),
                offset_s: 0.0,
                phases: vec![SignalPhase {
                    name: "green".into(),
                    duration_s: 30.0,
                    movements: vec![],
                }],
            }],
        },
        transit: TransitModel {
            stops: vec![TransitStop {
                id: "stop-a".into(),
                name: "Stop A".into(),
                edge_id: "in".into(),
                position_m: 40.0,
                length_m: 20.0,
                accessible: true,
            }],
            lines: vec![TransitLine {
                id: "bus-a".into(),
                name: "Bus A".into(),
                route_edge_ids: vec!["in".into()],
                stops: vec![TransitStopVisit {
                    stop_id: "stop-a".into(),
                    dwell_time_s: 15.0,
                }],
            }],
        },
        simulation: SimulationConfig {
            begin_s: 0.0,
            end_s: 600.0,
            step_s: 0.1,
            random_seed: 42,
        },
        context: None,
    }
}

#[test]
fn json_round_trip_preserves_the_document() {
    let scenario = sample_scenario();
    let json = scenario_to_json(&scenario).unwrap();
    let decoded = scenario_from_json(&json).unwrap();
    assert_eq!(decoded, scenario);
    assert!(json.contains("\"use\":\"general\""));
    assert_eq!(scenario.road.edges[0].length_m(), 100.0);
    assert_eq!(scenario.signals.plans[0].cycle_length_s(), 30.0);
}

#[test]
fn rejects_unknown_versions_and_fields() {
    let scenario = sample_scenario();
    let mut value = serde_json::to_value(&scenario).unwrap();
    value["schema_version"] = 2.into();
    let error = scenario_from_json(&value.to_string())
        .unwrap_err()
        .to_string();
    assert!(error.contains("unsupported schema version 2"));

    let mut value = serde_json::to_value(&scenario).unwrap();
    value["unexpected"] = true.into();
    assert!(scenario_from_json(&value.to_string()).is_err());
}

#[test]
fn reports_broken_cross_references_and_timing() {
    let mut scenario = sample_scenario();
    scenario.road.edges[0].to_node = "missing".into();
    scenario.demand.flows[0].origin_edge = "missing".into();
    scenario.signals.plans[0].node_id = "missing".into();
    scenario.transit.stops[0].edge_id = "missing".into();
    scenario.transit.lines[0].stops[0].stop_id = "missing".into();
    scenario.simulation.step_s = 0.0;

    let errors = validate_scenario(&scenario).unwrap_err().to_string();
    for path in [
        "road.edges[0].to_node",
        "demand.flows[0].origin_edge",
        "signals.plans[0].node_id",
        "transit.stops[0].edge_id",
        "transit.lines[0].stops[0].stop_id",
        "simulation.step_s",
    ] {
        assert!(errors.contains(path), "missing {path} in {errors}");
    }
}

#[test]
fn experiment_references_must_be_distinct_and_versioned() {
    let experiment = Experiment {
        schema_version: SCHEMA_VERSION,
        id: "bus-lane-test".into(),
        name: "Bus lane experiment".into(),
        baseline: ScenarioReference {
            scenario_id: "intersection".into(),
            revision: 1,
        },
        candidate: ScenarioReference {
            scenario_id: "intersection".into(),
            revision: 2,
        },
    };
    let json = experiment_to_json(&experiment).unwrap();
    assert_eq!(experiment_from_json(&json).unwrap(), experiment);

    let mut invalid = experiment.clone();
    invalid.candidate = invalid.baseline.clone();
    assert!(validate_experiment(&invalid).is_err());

    let mut invalid = experiment;
    invalid.candidate.revision = 0;
    assert!(validate_experiment(&invalid).is_err());
}

#[test]
fn stop_extent_must_fit_on_its_edge() {
    let mut scenario = sample_scenario();
    scenario.transit.stops[0].position_m = 90.0;
    let errors = validate_scenario(&scenario).unwrap_err().to_string();
    assert!(errors.contains("stop extent lies outside its edge"));
}

#[test]
fn route_edges_must_be_connected() {
    let mut scenario = sample_scenario();
    scenario.road.nodes.push(RoadNode {
        id: "north".into(),
        position: Point2 {
            x: 100.0,
            y: 100.0,
            z: 0.0,
        },
    });
    scenario.road.edges.push(RoadEdge {
        id: "northbound".into(),
        from_node: "center".into(),
        to_node: "north".into(),
        geometry: vec![
            Point2 {
                x: 100.0,
                y: 0.0,
                z: 0.0,
            },
            Point2 {
                x: 100.0,
                y: 100.0,
                z: 0.0,
            },
        ],
        speed_limit_mps: 13.89,
        lanes: scenario.road.edges[0].lanes.clone(),
    });
    scenario.road.edges.push(RoadEdge {
        id: "unconnected".into(),
        from_node: "west".into(),
        to_node: "north".into(),
        geometry: vec![
            Point2 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            Point2 {
                x: 100.0,
                y: 100.0,
                z: 0.0,
            },
        ],
        speed_limit_mps: 13.89,
        lanes: scenario.road.edges[0].lanes.clone(),
    });
    scenario.transit.lines[0]
        .route_edge_ids
        .push("unconnected".into());
    let errors = validate_scenario(&scenario).unwrap_err().to_string();
    assert!(errors.contains("is not connected to the preceding route edge"));
}

/// Adds `center -> east` so signal movements can pass through the signal node.
fn with_outbound_edge(mut scenario: Scenario) -> Scenario {
    scenario.road.edges.push(RoadEdge {
        id: "out".into(),
        from_node: "center".into(),
        to_node: "east".into(),
        geometry: vec![
            Point2 {
                x: 100.0,
                y: 0.0,
                z: 0.0,
            },
            Point2 {
                x: 200.0,
                y: 0.0,
                z: 0.0,
            },
        ],
        speed_limit_mps: 13.89,
        lanes: vec![Lane {
            id: "out-car".into(),
            use_: LaneUse::General,
            direction: LaneDirection::Forward,
            width_m: 3.5,
            facility: None,
            buffer_width_m: None,
        }],
    });
    scenario
}

fn through_movement() -> SignalMovement {
    SignalMovement {
        from_edge: "in".into(),
        to_edge: "out".into(),
        turn: Turn::Straight,
        indication: SignalIndication::Green,
    }
}

#[test]
fn a_movement_through_the_signal_node_is_valid() {
    let mut scenario = with_outbound_edge(sample_scenario());
    scenario.signals.plans[0].phases[0].movements = vec![through_movement()];
    validate_scenario(&scenario).unwrap();
}

#[test]
fn signal_movements_must_pass_through_their_plan_node() {
    let mut scenario = with_outbound_edge(sample_scenario());
    scenario.signals.plans[0].phases[0].movements = vec![SignalMovement {
        from_edge: "in".into(),
        to_edge: "in".into(),
        turn: Turn::Straight,
        indication: SignalIndication::Green,
    }];
    let errors = validate_scenario(&scenario).unwrap_err().to_string();
    assert!(errors.contains("does not pass through the signal node"));
}

#[test]
fn a_phase_cannot_list_the_same_movement_twice() {
    let mut scenario = with_outbound_edge(sample_scenario());
    scenario.signals.plans[0].phases[0].movements = vec![through_movement(), through_movement()];
    let errors = validate_scenario(&scenario).unwrap_err().to_string();
    assert!(errors.contains("duplicates an edge pair and turn in this phase"));
}

#[test]
fn one_node_cannot_be_controlled_by_two_plans() {
    let mut scenario = sample_scenario();
    let mut duplicate = scenario.signals.plans[0].clone();
    duplicate.id = "center-signal-copy".into();
    scenario.signals.plans.push(duplicate);
    let errors = validate_scenario(&scenario).unwrap_err().to_string();
    assert!(errors.contains("duplicates a node controlled by another signal plan"));
}

#[test]
fn signal_offset_must_be_shorter_than_the_cycle() {
    let mut scenario = sample_scenario();
    scenario.signals.plans[0].offset_s = scenario.signals.plans[0].cycle_length_s();
    let errors = validate_scenario(&scenario).unwrap_err().to_string();
    assert!(errors.contains("must be less than the cycle length"));
}

#[test]
fn duplicate_ids_and_non_finite_numbers_are_rejected() {
    let mut scenario = sample_scenario();
    let lane = scenario.road.edges[0].lanes[0].clone();
    scenario.road.edges[0].lanes.push(lane);
    scenario.road.nodes[1].id = scenario.road.nodes[0].id.clone();
    scenario.road.edges[0].speed_limit_mps = f64::NAN;

    let errors = validate_scenario(&scenario).unwrap_err().to_string();
    for fragment in [
        "road.nodes[1]: duplicates an id in the same collection",
        "road.edges[0].lanes[1]: duplicates an id in the same collection",
        "road.edges[0].speed_limit_mps: must be finite",
    ] {
        assert!(errors.contains(fragment), "missing {fragment} in {errors}");
    }
}

#[test]
fn serialization_rejects_unsupported_schema_versions() {
    let mut scenario = sample_scenario();
    scenario.schema_version = SCHEMA_VERSION + 1;
    let error = scenario_to_json(&scenario).unwrap_err().to_string();
    assert!(error.contains("unsupported schema version 2"));

    let mut experiment = Experiment {
        schema_version: SCHEMA_VERSION,
        id: "experiment".into(),
        name: "Experiment".into(),
        baseline: ScenarioReference {
            scenario_id: "intersection".into(),
            revision: 1,
        },
        candidate: ScenarioReference {
            scenario_id: "intersection".into(),
            revision: 2,
        },
    };
    experiment.schema_version = SCHEMA_VERSION + 1;
    assert!(experiment_to_json(&experiment).is_err());
}


#[test]
fn context_is_optional_round_trips_and_is_validated() {
    let mut scenario = sample_scenario();
    assert!(!scenario_to_json(&scenario).unwrap().contains("context"));
    scenario.context = Some(ScenarioContext {
        area_type: Some(AreaType::UrbanResidential),
        urbanized: Some(true),
        sidewalk_left: Some(true),
        sidewalk_right_width_m: Some(1.8),
        inferred: vec!["area_type".into(), "urbanized".into()],
        ..ScenarioContext::default()
    });
    let json = scenario_to_json(&scenario).unwrap();
    assert!(json.contains("\"area_type\":\"urban_residential\""));
    assert!(!json.contains("place_class"), "missing values stay missing");
    assert_eq!(scenario_from_json(&json).unwrap(), scenario);
    validate_scenario(&scenario).unwrap();

    let context = scenario.context.as_mut().unwrap();
    context.sidewalk_left_width_m = Some(-1.0);
    context.inferred.push("guesswork".into());
    context.inferred.push("urbanized".into());
    let paths: Vec<_> = validate_scenario(&scenario)
        .unwrap_err()
        .0
        .into_iter()
        .map(|issue| issue.path)
        .collect();
    assert_eq!(
        paths,
        [
            "context.sidewalk_left_width_m",
            "context.inferred[2]",
            "context.inferred[3]"
        ]
    );
    assert!(scenario_from_json(&json.replace("\"urbanized\"", "\"surveyed\"")).is_err());
}

#[test]
fn bike_facility_and_buffer_round_trip_and_are_validated() {
    let mut scenario = sample_scenario();
    let bike = Lane {
        id: "bike".into(),
        use_: LaneUse::Bicycle,
        direction: LaneDirection::Forward,
        width_m: 1.8,
        facility: Some(BikeFacility::Buffered),
        buffer_width_m: Some(0.6),
    };
    scenario.road.edges[0].lanes.push(bike);
    let json = scenario_to_json(&scenario).unwrap();
    assert!(json.contains("\"facility\":\"buffered\""));
    assert_eq!(scenario_from_json(&json).unwrap(), scenario);

    // Only a bicycle lane carries a facility and a buffer.
    scenario.road.edges[0].lanes[0].buffer_width_m = Some(0.6);
    scenario.road.edges[0].lanes[0].facility = Some(BikeFacility::Painted);
    let errors = validate_scenario(&scenario).unwrap_err().to_string();
    assert!(errors.contains("road.edges[0].lanes[0].facility: is only set on a bicycle lane"), "{errors}");
    assert!(errors.contains("road.edges[0].lanes[0].buffer_width_m: is only set on a bicycle lane"), "{errors}");

    // A buffer wider than the lane it buffers, or a buffered lane without one, is a data error.
    scenario.road.edges[0].lanes[0].buffer_width_m = None;
    scenario.road.edges[0].lanes[0].facility = None;
    scenario.road.edges[0].lanes[1].buffer_width_m = Some(2.0);
    let errors = validate_scenario(&scenario).unwrap_err().to_string();
    assert!(errors.contains("road.edges[0].lanes[1].buffer_width_m: must not be wider than the lane it buffers"), "{errors}");
    scenario.road.edges[0].lanes[1].buffer_width_m = None;
    let errors = validate_scenario(&scenario).unwrap_err().to_string();
    assert!(errors.contains("road.edges[0].lanes[1].buffer_width_m: is required by a buffered bike lane"), "{errors}");

    // Unknown facility values are rejected.
    let json = scenario_to_json(&sample_scenario()).unwrap();
    assert!(scenario_from_json(&json.replace("\"width_m\":3.5", "\"facility\":\"sharrows\",\"width_m\":3.5")).is_err());
}

#[test]
fn cross_section_round_trips_and_is_validated() {
    let mut scenario = sample_scenario();
    scenario.road.cross_section = Some(CrossSection {
        median: Some(Median {
            type_: MedianType::Raised,
            width_m: 1.5,
        }),
        sidewalk: Some(Sidewalk {
            left_present: true,
            left_width_m: Some(1.5),
            right_present: false,
            right_width_m: None,
        }),
        curb: Some(Curb {
            present: true,
            height_m: Some(0.15),
        }),
    });
    let json = scenario_to_json(&scenario).unwrap();
    assert!(json.contains("\"median\":{\"type\":\"raised\",\"width_m\":1.5}"));
    assert_eq!(scenario_from_json(&json).unwrap(), scenario);

    let cross_section = scenario.road.cross_section.as_mut().unwrap();
    // The single 3.5 m lane leaves a 1.75 m half carriageway.
    cross_section.median = Some(Median {
        type_: MedianType::Painted,
        width_m: 2.0,
    });
    cross_section.sidewalk = Some(Sidewalk {
        left_present: false,
        left_width_m: Some(1.5),
        right_present: true,
        right_width_m: Some(0.0),
    });
    cross_section.curb = Some(Curb {
        present: false,
        height_m: Some(0.15),
    });
    let errors = validate_scenario(&scenario).unwrap_err().to_string();
    for fragment in [
        "road.cross_section.median.width_m: must not exceed half the carriageway width",
        "road.cross_section.sidewalk.left_width_m: must not be set when the sidewalk is not present",
        "road.cross_section.sidewalk.right_width_m: must be greater than zero",
        "road.cross_section.curb.height_m: must not be set when the curb is not present",
    ] {
        assert!(errors.contains(fragment), "missing {fragment} in {errors}");
    }

    // An unknown median type is not a median the model understands.
    let json = scenario_to_json(&sample_scenario()).unwrap();
    assert!(scenario_from_json(&json.replace("\"edges\"", "\"cross_section\":{\"median\":{\"type\":\"trees\",\"width_m\":1}},\"edges\"")).is_err());
}
