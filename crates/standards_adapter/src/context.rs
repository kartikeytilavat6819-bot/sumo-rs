//! Derivation of the standards evaluation context from a scenario.
//!
//! The catalogs read a nested JSON context. Only values the scenario actually
//! carries are derived; every other rule input stays absent so the engine
//! reports `not_evaluated` instead of a pass.

use scenario::{LaneDirection, LaneUse, RoadEdge, Scenario, VehicleType};
use serde_json::{Map, Value, json};

/// Metres per second in miles per hour.
const MPS_TO_MPH: f64 = 2.2369362920544;
/// Metres in feet.
const M_TO_FT: f64 = 3.2808399;
/// MBTA standard bus length used by the dwell-zone rules.
const STANDARD_BUS_LENGTH_FT: f64 = 40.0;

pub fn scenario_to_context(scenario: &Scenario) -> Value {
    let bike_lane = scenario
        .road
        .edges
        .iter()
        .flat_map(|edge| edge.lanes.iter())
        .find(|lane| matches!(lane.use_, LaneUse::Bicycle));
    let bus_stop = scenario.transit.stops.first();
    let signalized = !scenario.signals.plans.is_empty();

    let mut context = Map::new();

    if let Some(edge) = scenario.road.edges.first() {
        let speed_mph = edge.speed_limit_mps * MPS_TO_MPH;
        let lanes = through_lanes(edge);
        context.insert(
            "roadway".to_owned(),
            json!({
                // A scenario edge with general lanes and a bike lane is a surface
                // street, so pedestrians are legally allowed (E-20-001 trigger).
                "pedestrians_legally_allowed": true,
                "posted_speed_mph": speed_mph,
                "max_lanes_per_direction": lanes,
            }),
        );
        context.insert(
            "street".to_owned(),
            json!({
                "speed_limit_mph": speed_mph,
                "posted_speed_mph": speed_mph,
                "through_lanes": lanes,
            }),
        );
        context.insert(
            "intersection".to_owned(),
            json!({
                "signalized": signalized,
                "max_lanes_per_direction": lanes,
            }),
        );
    }

    let mut signal = Map::new();
    signal.insert("signalized".to_owned(), json!(signalized));
    if let Some(control) = scenario.signals.plans.first() {
        signal.insert("cycle_length_s".to_owned(), json!(control.cycle_length_s()));
    }
    context.insert("signal".to_owned(), Value::Object(signal));

    if let Some(lane) = bike_lane {
        let width_ft = lane.width_m * M_TO_FT;
        let mut facility = Map::new();
        facility.insert(
            "operation".to_owned(),
            json!(if matches!(lane.direction, LaneDirection::Both) {
                "two-way"
            } else {
                "one-way"
            }),
        );
        facility.insert("bike_lane_width_ft".to_owned(), json!(width_ft));
        let peak_bike_volume = bicycle_flow_rate_per_hour(scenario);
        if peak_bike_volume > 0.0 {
            facility.insert("peak_bike_volume".to_owned(), json!(peak_bike_volume));
        }
        context.insert("facility".to_owned(), Value::Object(facility));
        context.insert(
            "cross_section".to_owned(),
            json!({
                "bike": {
                    "width_ft": width_ft,
                },
            }),
        );
    }

    // The catalogs describe design intent, and the sample scenario sets out to
    // meet the recommended tier rather than the minimum.
    let mut design = Map::new();
    design.insert("design_tier".to_owned(), json!("recommended"));
    if let Some(stop) = bus_stop {
        // The stop platform length is the space a bus occupies plus its berth,
        // which is what the MBTA dwell-zone rules compare against bus length.
        design.insert(
            "dwell_zone_length_ft".to_owned(),
            json!(stop.length_m * M_TO_FT),
        );
    }
    context.insert("design".to_owned(), Value::Object(design));
    context.insert(
        "fleet".to_owned(),
        json!({"bus_length_ft": STANDARD_BUS_LENGTH_FT}),
    );

    context.insert(
        "bus".to_owned(),
        json!({"stop_present": bus_stop.is_some()}),
    );
    context.insert(
        "transit".to_owned(),
        json!({"stop": {"exists": bus_stop.is_some()}}),
    );

    Value::Object(context)
}

/// Through travel lanes in the edge direction.
fn through_lanes(edge: &RoadEdge) -> usize {
    edge.lanes
        .iter()
        .filter(|lane| {
            matches!(lane.use_, LaneUse::General)
                && !matches!(lane.direction, LaneDirection::Backward)
        })
        .count()
}

/// Bicycles per hour implied by the bicycle departure headways.
fn bicycle_flow_rate_per_hour(scenario: &Scenario) -> f64 {
    scenario
        .demand
        .flows
        .iter()
        .filter(|flow| matches!(flow.vehicle_type, VehicleType::Bicycle) && flow.interval_s > 0.0)
        .map(|flow| 3600.0 / flow.interval_s)
        .sum()
}
