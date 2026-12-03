//! Signal-plan validation (MVP spec section 5, gap G3): duplicate greens, conflicts
//! inside a phase, uncovered movements and phase sanity.

use scenario::*;

fn node(id: &str, x: f64, y: f64) -> RoadNode {
    RoadNode {
        id: id.into(),
        position: Point2 { x, y, z: 0.0 },
    }
}

fn edge(id: &str, from: &str, to: &str, start: (f64, f64), end: (f64, f64)) -> RoadEdge {
    RoadEdge {
        id: id.into(),
        from_node: from.into(),
        to_node: to.into(),
        geometry: vec![
            Point2 {
                x: start.0,
                y: start.1,
                z: 0.0,
            },
            Point2 {
                x: end.0,
                y: end.1,
                z: 0.0,
            },
        ],
        speed_limit_mps: 13.89,
        lanes: vec![Lane {
            id: format!("{id}-lane"),
            use_: LaneUse::General,
            direction: LaneDirection::Forward,
            width_m: 3.5,
            facility: None,
            buffer_width_m: None,
        }],
    }
}

/// A four-arm intersection: one inbound and one outbound edge per approach.
fn four_arm_network() -> RoadNetwork {
    RoadNetwork {
        nodes: vec![
            node("west", -150.0, 0.0),
            node("center", 0.0, 0.0),
            node("east", 150.0, 0.0),
            node("north", 0.0, 150.0),
            node("south", 0.0, -150.0),
        ],
        edges: vec![
            edge("west_in", "west", "center", (-150.0, 0.0), (0.0, 0.0)),
            edge("east_in", "east", "center", (150.0, 0.0), (0.0, 0.0)),
            edge("north_in", "north", "center", (0.0, 150.0), (0.0, 0.0)),
            edge("south_in", "south", "center", (0.0, -150.0), (0.0, 0.0)),
            edge("west_out", "center", "west", (0.0, 0.0), (-150.0, 0.0)),
            edge("east_out", "center", "east", (0.0, 0.0), (150.0, 0.0)),
            edge("north_out", "center", "north", (0.0, 0.0), (0.0, 150.0)),
            edge("south_out", "center", "south", (0.0, 0.0), (0.0, -150.0)),
        ],
        cross_section: None,
    }
}

fn movement(from: &str, to: &str, turn: Turn, indication: SignalIndication) -> SignalMovement {
    SignalMovement {
        from_edge: from.into(),
        to_edge: to.into(),
        turn,
        indication,
    }
}

fn phase(name: &str, duration_s: f64, movements: Vec<SignalMovement>) -> SignalPhase {
    SignalPhase {
        name: name.into(),
        duration_s,
        movements,
    }
}

/// Two protected through greens on each axis, separated by all-red clearance.
fn two_green_plan() -> Vec<SignalPhase> {
    vec![
        phase(
            "north-south green",
            24.0,
            vec![
                movement("south_in", "north_out", Turn::Straight, SignalIndication::Green),
                movement("north_in", "south_out", Turn::Straight, SignalIndication::Green),
            ],
        ),
        phase("all red", 3.0, vec![]),
        phase(
            "east-west green",
            24.0,
            vec![
                movement("west_in", "east_out", Turn::Straight, SignalIndication::Green),
                movement("east_in", "west_out", Turn::Straight, SignalIndication::Green),
            ],
        ),
        phase("all red clearance", 3.0, vec![]),
    ]
}

fn scenario_with(phases: Vec<SignalPhase>) -> Scenario {
    Scenario {
        schema_version: SCHEMA_VERSION,
        id: "four-arm".into(),
        revision: 1,
        name: "Four-arm signalized intersection".into(),
        road: four_arm_network(),
        demand: DemandModel { flows: vec![] },
        signals: SignalModel {
            plans: vec![SignalPlan {
                id: "center-signal".into(),
                node_id: "center".into(),
                offset_s: 0.0,
                phases,
            }],
        },
        transit: TransitModel {
            stops: vec![],
            lines: vec![],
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

fn issues(phases: Vec<SignalPhase>) -> Vec<ValidationIssue> {
    match validate_scenario(&scenario_with(phases)) {
        Ok(()) => vec![],
        Err(errors) => errors.0,
    }
}

#[test]
fn the_bundled_bridge_sample_validates_in_the_model_too() {
    // The bridge ships this four-approach, two-green, clearance plan as its sample; both
    // validators must keep accepting it.
    let scenario = scenario_from_json(include_str!(
        "../../../tools/sumo_bridge/samples/ma-intersection.json"
    ))
    .expect("the bundled four-approach sample stays valid");
    assert_eq!(scenario.signals.plans[0].phases.len(), 4);
}

#[test]
fn a_four_approach_plan_with_two_greens_and_clearance_is_valid() {
    assert_eq!(issues(two_green_plan()), vec![]);
}

#[test]
fn a_movement_cannot_be_green_in_two_phases() {
    let mut phases = two_green_plan();
    phases[2]
        .movements
        .push(movement("south_in", "north_out", Turn::Straight, SignalIndication::Green));
    let issues = issues(phases);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].path, "signals.plans[0].phases[2].movements[2]");
    assert_eq!(
        issues[0].message,
        "is already green in phases[0] of this plan"
    );
}

#[test]
fn the_same_movement_green_twice_in_one_phase_is_not_a_plan_duplicate() {
    // The in-phase repeat already has its own message; the plan-level check must not add one.
    let mut phases = two_green_plan();
    let repeated = phases[0].movements[0].clone();
    phases[0].movements.push(repeated);
    let messages: Vec<String> = issues(phases).into_iter().map(|issue| issue.message).collect();
    assert!(messages.contains(&"duplicates an edge pair and turn in this phase".to_string()));
    assert!(!messages.iter().any(|message| message.contains("is already green")));
}

#[test]
fn movements_leaving_the_same_approach_cannot_both_be_green() {
    let mut phases = two_green_plan();
    phases[0]
        .movements
        .push(movement("south_in", "west_out", Turn::Left, SignalIndication::Green));
    let issues = issues(phases);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].path, "signals.plans[0].phases[0].movements[2]");
    assert_eq!(
        issues[0].message,
        "conflicts with another green movement leaving the same approach"
    );
}

#[test]
fn movements_entering_the_same_exit_cannot_both_be_green() {
    let mut phases = two_green_plan();
    phases[2]
        .movements
        .push(movement("south_in", "east_out", Turn::Left, SignalIndication::Green));
    let issues = issues(phases);
    let conflict = issues
        .iter()
        .find(|issue| issue.message.contains("entering the same exit"))
        .expect("the shared exit must be reported");
    assert_eq!(conflict.path, "signals.plans[0].phases[2].movements[2]");
}

#[test]
fn opposing_left_turns_cannot_both_be_green() {
    let mut phases = two_green_plan();
    phases.push(phase(
        "protected lefts",
        10.0,
        vec![
            movement("south_in", "west_out", Turn::Left, SignalIndication::Green),
            movement("north_in", "east_out", Turn::Left, SignalIndication::Green),
        ],
    ));
    let issues = issues(phases);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].path, "signals.plans[0].phases[4].movements[1]");
    assert_eq!(
        issues[0].message,
        "conflicts with an opposing left turn that is also green"
    );
}

#[test]
fn non_opposing_left_turns_do_not_conflict() {
    // A westbound left and a southbound left leave on adjacent arms, which is a normal
    // protected-left pair on a four-arm intersection.
    let mut phases = two_green_plan();
    phases.push(phase(
        "protected lefts",
        10.0,
        vec![
            movement("west_in", "south_out", Turn::Left, SignalIndication::Green),
            movement("south_in", "east_out", Turn::Left, SignalIndication::Green),
        ],
    ));
    assert_eq!(issues(phases), vec![]);
}

#[test]
fn a_left_turn_against_an_opposing_through_is_not_flagged() {
    // The model has no protected/permissive flag, so a permitted left and the opposing
    // through cannot be told apart from a protected left that was mistimed. shortcut:
    // report it once movements carry a protected/permissive indication.
    let mut phases = two_green_plan();
    phases[0].movements.pop(); // split phasing: the opposing through is green only later
    phases.push(phase(
        "permissive left",
        10.0,
        vec![
            movement("south_in", "west_out", Turn::Left, SignalIndication::Green),
            movement("north_in", "south_out", Turn::Straight, SignalIndication::Green),
        ],
    ));
    assert_eq!(issues(phases), vec![]);
}

#[test]
fn a_through_movement_without_a_green_phase_is_uncovered() {
    let mut phases = two_green_plan();
    for movement in &mut phases[2].movements {
        movement.indication = SignalIndication::Yellow;
    }
    let issues = issues(phases);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].path, "signals.plans[0].phases");
    assert_eq!(
        issues[0].message,
        "no phase gives a green indication to the through movement 'east_in' -> 'west_out', \
         'west_in' -> 'east_out'"
    );
}

#[test]
fn a_plan_without_movements_is_accepted_like_the_osm_import() {
    // osm.py writes empty green/clearance phases and lets netconvert build the program.
    let phases = vec![
        phase("green 1", 24.0, vec![]),
        phase("clearance 1", 3.0, vec![]),
        phase("green 2", 24.0, vec![]),
        phase("clearance 2", 3.0, vec![]),
    ];
    assert_eq!(issues(phases), vec![]);
}

#[test]
fn a_green_named_phase_must_list_its_movements() {
    let mut phases = two_green_plan();
    phases.push(phase("late green", 5.0, vec![]));
    let issues = issues(phases);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].path, "signals.plans[0].phases[4].movements");
    assert_eq!(
        issues[0].message,
        "a green phase must list the movements it controls"
    );
}

#[test]
fn a_phase_duration_must_be_greater_than_zero() {
    let mut phases = two_green_plan();
    phases[1].duration_s = 0.0;
    let issues = issues(phases);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].path, "signals.plans[0].phases[1].duration_s");
    assert_eq!(issues[0].message, "must be greater than zero");
}

#[test]
fn a_cycle_longer_than_240_seconds_is_rejected() {
    let mut phases = two_green_plan();
    phases[2].duration_s = 211.0;
    let issues = issues(phases);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].path, "signals.plans[0].phases");
    assert_eq!(issues[0].message, "cycle length must not exceed 240 s");
}
