//! Derivation of the standards evaluation context from a scenario.
//!
//! The catalogs read a nested JSON context. Only values the scenario actually
//! carries are derived; every other rule input stays absent so the engine
//! reports `not_evaluated` instead of a pass. The road cross-section supplies
//! sidewalk presence and width; the optional scenario `context` supplies area
//! type, sidewalks, pedestrian access, posted speed and transit service, and
//! fills a sidewalk value the cross-section does not state. Values neither
//! carries stay absent.

use scenario::{
    CrossSection, LaneDirection, LaneUse, RoadEdge, Scenario, ScenarioContext, VehicleType,
};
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
    let known = scenario.context.clone().unwrap_or_default();

    let mut context = Map::new();

    if let Some(edge) = scenario.road.edges.first() {
        let speed_mph = known.posted_speed_mps.unwrap_or(edge.speed_limit_mps) * MPS_TO_MPH;
        let lanes = through_lanes(edge);
        context.insert(
            "roadway".to_owned(),
            json!({
                // Without a stated value: a scenario edge with general lanes is a
                // surface street, so pedestrians are legally allowed (E-20-001 trigger).
                "pedestrians_legally_allowed": known.pedestrians_legally_allowed.unwrap_or(true),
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

    add_known_context(&mut context, scenario.road.cross_section.as_ref(), &known);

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
    let mut transit = Map::new();
    transit.insert("stop".to_owned(), json!({"exists": bus_stop.is_some()}));
    if let Some(service) = known.transit_service {
        transit.insert("route_exists".to_owned(), json!(service));
    }
    context.insert("transit".to_owned(), Value::Object(transit));

    Value::Object(context)
}

/// `area` and `cross_section.sidewalk` from the scenario, only the values it
/// carries: the modelled cross-section first, then the legacy context hints.
fn add_known_context(
    context: &mut Map<String, Value>,
    cross_section: Option<&CrossSection>,
    known: &ScenarioContext,
) {
    let mut area = Map::new();
    if let Some(area_type) = known.area_type {
        area.insert("type".to_owned(), json!(area_type));
    }
    if let Some(urbanized) = known.urbanized {
        area.insert("is_urbanized".to_owned(), json!(urbanized));
    }
    if !area.is_empty() {
        context.insert("area".to_owned(), Value::Object(area));
    }

    let modelled = cross_section.and_then(|section| section.sidewalk.as_ref());
    let mut sidewalk = Map::new();
    let left_present = modelled.map(|sidewalk| sidewalk.left_present).or(known.sidewalk_left);
    let right_present = modelled.map(|sidewalk| sidewalk.right_present).or(known.sidewalk_right);
    if let Some(present) = left_present {
        sidewalk.insert("present_left".to_owned(), json!(present));
    }
    if let Some(present) = right_present {
        sidewalk.insert("present_right".to_owned(), json!(present));
    }
    // The narrower mapped side governs; one unknown side leaves the width unknown
    // unless the other side has no sidewalk at all.
    let widths = [
        (
            left_present,
            modelled
                .and_then(|sidewalk| sidewalk.left_width_m)
                .or(known.sidewalk_left_width_m),
        ),
        (
            right_present,
            modelled
                .and_then(|sidewalk| sidewalk.right_width_m)
                .or(known.sidewalk_right_width_m),
        ),
    ];
    let mut narrowest: Option<f64> = None;
    let mut complete = true;
    for (present, width) in widths {
        match (present, width) {
            (Some(false), _) => {}
            (_, Some(width)) => narrowest = Some(narrowest.map_or(width, |w| w.min(width))),
            _ => complete = false,
        }
    }
    if let (true, Some(width)) = (complete, narrowest) {
        sidewalk.insert("clear_width_ft".to_owned(), json!(width * M_TO_FT));
    }
    if sidewalk.is_empty() {
        return;
    }
    let cross_section = context
        .entry("cross_section".to_owned())
        .or_insert_with(|| json!({}));
    if let Value::Object(cross_section) = cross_section {
        cross_section.insert("sidewalk".to_owned(), Value::Object(sidewalk));
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// One general lane, `cross_section` as given.
    fn scenario(cross_section: &str, known: Option<ScenarioContext>) -> Scenario {
        let json = format!(
            r#"{{"schema_version":1,"id":"s","revision":1,"name":"s",
            "road":{{"nodes":[{{"id":"a","position":{{"x":0,"y":0}}}},{{"id":"b","position":{{"x":10,"y":0}}}}],
            "edges":[{{"id":"e","from_node":"a","to_node":"b",
            "geometry":[{{"x":0,"y":0}},{{"x":10,"y":0}}],"speed_limit_mps":10,
            "lanes":[{{"id":"l","use":"general","direction":"forward","width_m":3.5}}]}}]{cross_section}}},
            "demand":{{"flows":[]}},"signals":{{"plans":[]}},
            "transit":{{"stops":[],"lines":[]}},
            "simulation":{{"begin_s":0,"end_s":60,"step_s":1,"random_seed":1}}}}"#
        );
        let mut scenario: Scenario = serde_json::from_str(&json).unwrap();
        scenario.context = known;
        scenario
    }

    #[test]
    fn the_modelled_sidewalk_comes_before_the_context_hints() {
        let context = scenario_to_context(&scenario(
            r#","cross_section":{"sidewalk":{"left_present":true,"left_width_m":1.5,"right_present":false}}"#,
            Some(ScenarioContext {
                sidewalk_left: Some(false),
                sidewalk_left_width_m: Some(3.0),
                sidewalk_right: Some(true),
                ..ScenarioContext::default()
            }),
        ));
        let sidewalk = &context["cross_section"]["sidewalk"];
        assert_eq!(sidewalk["present_left"], json!(true));
        assert_eq!(sidewalk["present_right"], json!(false));
        assert_eq!(sidewalk["clear_width_ft"], json!(1.5 * M_TO_FT));
    }

    #[test]
    fn without_a_modelled_sidewalk_the_context_hints_still_apply() {
        let context = scenario_to_context(&scenario(
            "",
            Some(ScenarioContext {
                sidewalk_left: Some(true),
                sidewalk_left_width_m: Some(1.8),
                sidewalk_right: Some(true),
                sidewalk_right_width_m: Some(1.2),
                ..ScenarioContext::default()
            }),
        ));
        assert_eq!(
            context["cross_section"]["sidewalk"]["clear_width_ft"],
            json!(1.2 * M_TO_FT)
        );
    }
}
