//! Structural validation for scenario and experiment documents.

use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::model::{
    CrossSection, Experiment, LaneUse, RoadEdge, RoadNode, Scenario, ScenarioContext,
    ScenarioReference, SignalIndication, SignalMovement, SignalPlan, Turn, SCHEMA_VERSION,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidationIssue {
    pub path: String,
    pub message: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ValidationErrors(pub Vec<ValidationIssue>);

impl fmt::Display for ValidationErrors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, issue) in self.0.iter().enumerate() {
            if index != 0 {
                write!(f, "; ")?;
            }
            write!(f, "{}: {}", issue.path, issue.message)?;
        }
        Ok(())
    }
}

impl std::error::Error for ValidationErrors {}

#[derive(Debug)]
pub enum DocumentError {
    Json(serde_json::Error),
    Validation(ValidationErrors),
}

impl fmt::Display for DocumentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(error) => error.fmt(f),
            Self::Validation(errors) => errors.fmt(f),
        }
    }
}

impl std::error::Error for DocumentError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Json(error) => Some(error),
            Self::Validation(errors) => Some(errors),
        }
    }
}

impl From<serde_json::Error> for DocumentError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

impl From<ValidationErrors> for DocumentError {
    fn from(errors: ValidationErrors) -> Self {
        Self::Validation(errors)
    }
}

pub fn scenario_from_json(input: &str) -> Result<Scenario, DocumentError> {
    let scenario: Scenario = serde_json::from_str(input)?;
    validate_scenario(&scenario)?;
    Ok(scenario)
}

pub fn experiment_from_json(input: &str) -> Result<Experiment, DocumentError> {
    let experiment: Experiment = serde_json::from_str(input)?;
    validate_experiment(&experiment)?;
    Ok(experiment)
}

pub fn scenario_to_json(scenario: &Scenario) -> Result<String, DocumentError> {
    validate_scenario(scenario)?;
    Ok(serde_json::to_string(scenario)?)
}

pub fn experiment_to_json(experiment: &Experiment) -> Result<String, DocumentError> {
    validate_experiment(experiment)?;
    Ok(serde_json::to_string(experiment)?)
}

pub fn validate_scenario(scenario: &Scenario) -> Result<(), ValidationErrors> {
    let mut v = Validator::default();
    v.schema(scenario.schema_version, "schema_version");
    v.text(&scenario.id, "id");
    v.text(&scenario.name, "name");
    if scenario.revision == 0 {
        v.error("revision", "must be greater than zero");
    }

    let simulation = &scenario.simulation;
    v.finite(simulation.begin_s, "simulation.begin_s");
    v.finite(simulation.end_s, "simulation.end_s");
    v.finite(simulation.step_s, "simulation.step_s");
    if simulation.begin_s < 0.0 {
        v.error("simulation.begin_s", "must not be negative");
    }
    if simulation.end_s <= simulation.begin_s {
        v.error("simulation.end_s", "must be after simulation.begin_s");
    }
    if simulation.step_s <= 0.0 {
        v.error("simulation.step_s", "must be greater than zero");
    }

    let mut node_ids = HashSet::new();
    let mut nodes = HashMap::new();
    for (index, node) in scenario.road.nodes.iter().enumerate() {
        let path = format!("road.nodes[{index}]");
        v.unique(&mut node_ids, &node.id, &path);
        v.text(&node.id, &format!("{path}.id"));
        v.point(&node.position, &format!("{path}.position"));
        nodes.insert(node.id.as_str(), node);
    }

    let mut edge_ids = HashSet::new();
    let mut edges = HashMap::new();
    for (index, edge) in scenario.road.edges.iter().enumerate() {
        let path = format!("road.edges[{index}]");
        v.unique(&mut edge_ids, &edge.id, &path);
        v.text(&edge.id, &format!("{path}.id"));
        match nodes.get(edge.from_node.as_str()) {
            Some(node) => v.endpoint(edge, node, &format!("{path}.geometry[0]"), true),
            None => v.error(format!("{path}.from_node"), "references an unknown node"),
        }
        match nodes.get(edge.to_node.as_str()) {
            Some(node) => v.endpoint(edge, node, &format!("{path}.geometry[last]"), false),
            None => v.error(format!("{path}.to_node"), "references an unknown node"),
        }
        v.edge_geometry(edge, &path);
        v.positive(edge.speed_limit_mps, &format!("{path}.speed_limit_mps"));
        if edge.lanes.is_empty() {
            v.error(format!("{path}.lanes"), "must contain at least one lane");
        }
        let mut lane_ids = HashSet::new();
        for (lane_index, lane) in edge.lanes.iter().enumerate() {
            let lane_path = format!("{path}.lanes[{lane_index}]");
            v.unique(&mut lane_ids, &lane.id, &lane_path);
            v.text(&lane.id, &format!("{lane_path}.id"));
            v.positive(lane.width_m, &format!("{lane_path}.width_m"));
            v.bike_facility(lane, &lane_path);
        }
        edges.insert(edge.id.as_str(), edge);
    }

    if let Some(cross_section) = &scenario.road.cross_section {
        // The median sits between the two directions: it cannot be wider than
        // the widest approach's whole carriageway split in half.
        let carriageway: f64 = scenario
            .road
            .edges
            .iter()
            .map(|edge| edge.lanes.iter().map(|lane| lane.width_m).sum::<f64>())
            .fold(0.0, f64::max);
        v.cross_section(cross_section, carriageway);
    }

    let mut flow_ids = HashSet::new();
    for (index, flow) in scenario.demand.flows.iter().enumerate() {
        let path = format!("demand.flows[{index}]");
        v.unique(&mut flow_ids, &flow.id, &path);
        v.text(&flow.id, &format!("{path}.id"));
        if !edges.contains_key(flow.origin_edge.as_str()) {
            v.error(format!("{path}.origin_edge"), "references an unknown edge");
        }
        if !edges.contains_key(flow.destination_edge.as_str()) {
            v.error(format!("{path}.destination_edge"), "references an unknown edge");
        }
        if flow.count == 0 {
            v.error(format!("{path}.count"), "must be greater than zero");
        }
        v.finite(flow.start_s, &format!("{path}.start_s"));
        if flow.start_s < 0.0 {
            v.error(format!("{path}.start_s"), "must not be negative");
        }
        v.positive(flow.interval_s, &format!("{path}.interval_s"));
    }

    let mut plan_ids = HashSet::new();
    let mut plan_nodes = HashSet::new();
    for (index, plan) in scenario.signals.plans.iter().enumerate() {
        let path = format!("signals.plans[{index}]");
        v.unique(&mut plan_ids, &plan.id, &path);
        v.text(&plan.id, &format!("{path}.id"));
        if !plan_nodes.insert(plan.node_id.as_str()) {
            v.error(
                format!("{path}.node_id"),
                "duplicates a node controlled by another signal plan",
            );
        }
        if !nodes.contains_key(plan.node_id.as_str()) {
            v.error(format!("{path}.node_id"), "references an unknown node");
        }
        v.finite(plan.offset_s, &format!("{path}.offset_s"));
        if plan.offset_s < 0.0 {
            v.error(format!("{path}.offset_s"), "must not be negative");
        }
        if plan.phases.is_empty() {
            v.error(format!("{path}.phases"), "must contain at least one phase");
        }
        let mut phase_names = HashSet::new();
        for (phase_index, phase) in plan.phases.iter().enumerate() {
            let phase_path = format!("{path}.phases[{phase_index}]");
            v.unique(&mut phase_names, &phase.name, &phase_path);
            v.text(&phase.name, &format!("{phase_path}.name"));
            v.positive(phase.duration_s, &format!("{phase_path}.duration_s"));
            let mut movements = HashSet::new();
            for (movement_index, movement) in phase.movements.iter().enumerate() {
                let movement_path = format!("{phase_path}.movements[{movement_index}]");
                let key = (
                    movement.from_edge.as_str(),
                    movement.to_edge.as_str(),
                    movement.turn,
                );
                if !movements.insert(key) {
                    v.error(&movement_path, "duplicates an edge pair and turn in this phase");
                }
                match (
                    edges.get(movement.from_edge.as_str()),
                    edges.get(movement.to_edge.as_str()),
                ) {
                    (Some(from), Some(to)) => {
                        if from.to_node != plan.node_id || to.from_node != plan.node_id {
                            v.error(&movement_path, "does not pass through the signal node");
                        }
                    }
                    _ => v.error(&movement_path, "references an unknown edge"),
                }
            }
        }
        for issue in signal_plan_issues(plan, &path, &edges) {
            v.errors.push(issue);
        }
        let cycle = plan.cycle_length_s();
        if !cycle.is_finite() {
            v.error(format!("{path}.phases"), "cycle length must be finite");
        } else {
            if cycle > MAX_CYCLE_S {
                v.error(
                    format!("{path}.phases"),
                    format!("cycle length must not exceed {MAX_CYCLE_S} s"),
                );
            }
            if plan.offset_s >= cycle {
                v.error(format!("{path}.offset_s"), "must be less than the cycle length");
            }
        }
    }

    let mut stop_ids = HashSet::new();
    let mut stops = HashMap::new();
    for (index, stop) in scenario.transit.stops.iter().enumerate() {
        let path = format!("transit.stops[{index}]");
        v.unique(&mut stop_ids, &stop.id, &path);
        v.text(&stop.id, &format!("{path}.id"));
        v.text(&stop.name, &format!("{path}.name"));
        v.finite(stop.position_m, &format!("{path}.position_m"));
        if stop.position_m < 0.0 {
            v.error(format!("{path}.position_m"), "must not be negative");
        }
        v.positive(stop.length_m, &format!("{path}.length_m"));
        if let Some(edge) = edges.get(stop.edge_id.as_str()) {
            let end = stop.position_m + stop.length_m;
            if !end.is_finite() || end > edge.length_m() {
                v.error(&path, "stop extent lies outside its edge");
            }
        } else {
            v.error(format!("{path}.edge_id"), "references an unknown edge");
        }
        stops.insert(stop.id.as_str(), stop);
    }

    let mut line_ids = HashSet::new();
    for (index, line) in scenario.transit.lines.iter().enumerate() {
        let path = format!("transit.lines[{index}]");
        v.unique(&mut line_ids, &line.id, &path);
        v.text(&line.id, &format!("{path}.id"));
        v.text(&line.name, &format!("{path}.name"));
        if line.route_edge_ids.is_empty() {
            v.error(format!("{path}.route_edge_ids"), "must contain at least one edge");
        }
        let mut route_edges = HashSet::new();
        for (route_index, edge_id) in line.route_edge_ids.iter().enumerate() {
            let route_path = format!("{path}.route_edge_ids[{route_index}]");
            route_edges.insert(edge_id.as_str());
            match edges.get(edge_id.as_str()) {
                Some(edge) if route_index > 0 => {
                    let previous = &line.route_edge_ids[route_index - 1];
                    if let Some(previous) = edges.get(previous.as_str()) {
                        if previous.to_node != edge.from_node {
                            v.error(&route_path, "is not connected to the preceding route edge");
                        }
                    }
                }
                Some(_) => {}
                None => v.error(&route_path, "references an unknown edge"),
            }
        }
        for (visit_index, visit) in line.stops.iter().enumerate() {
            let visit_path = format!("{path}.stops[{visit_index}]");
            v.finite(visit.dwell_time_s, &format!("{visit_path}.dwell_time_s"));
            if visit.dwell_time_s < 0.0 {
                v.error(format!("{visit_path}.dwell_time_s"), "must not be negative");
            }
            match stops.get(visit.stop_id.as_str()) {
                Some(stop) if !route_edges.contains(stop.edge_id.as_str()) => {
                    v.error(format!("{visit_path}.stop_id"), "stop is not on the line route");
                }
                Some(_) => {}
                None => v.error(format!("{visit_path}.stop_id"), "references an unknown stop"),
            }
        }
    }

    if let Some(context) = &scenario.context {
        for (value, path) in [
            (context.sidewalk_left_width_m, "context.sidewalk_left_width_m"),
            (context.sidewalk_right_width_m, "context.sidewalk_right_width_m"),
            (context.posted_speed_mps, "context.posted_speed_mps"),
        ] {
            if let Some(value) = value {
                v.positive(value, path);
            }
        }
        if let Some(place) = &context.place_class {
            v.text(place, "context.place_class");
        }
        let mut inferred = HashSet::new();
        for (index, field) in context.inferred.iter().enumerate() {
            let path = format!("context.inferred[{index}]");
            if !ScenarioContext::FIELDS.contains(&field.as_str()) {
                v.error(&path, "names an unknown context field");
            }
            v.unique(&mut inferred, field, &path);
        }
    }

    v.finish()
}

pub fn validate_experiment(experiment: &Experiment) -> Result<(), ValidationErrors> {
    let mut v = Validator::default();
    v.schema(experiment.schema_version, "schema_version");
    v.text(&experiment.id, "id");
    v.text(&experiment.name, "name");
    v.reference(&experiment.baseline, "baseline");
    v.reference(&experiment.candidate, "candidate");
    if experiment.baseline == experiment.candidate {
        v.error("candidate", "must differ from the baseline scenario revision");
    }
    v.finish()
}

/// Longest cycle a fixed-time plan may declare (MVP spec section 5).
const MAX_CYCLE_S: f64 = 240.0;

/// Headings within this angle are the same travel direction (a straight-through
/// movement); headings within `180 - this` of each other face each other (opposing
/// approaches).
const HEADING_TOLERANCE_DEG: f64 = 30.0;

/// Signal-plan semantics from MVP spec section 5: duplicate greens, green movements that
/// conflict in one phase, movements the plan never covers, and phase sanity.
fn signal_plan_issues(
    plan: &SignalPlan,
    path: &str,
    edges: &HashMap<&str, &RoadEdge>,
) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    let declares_movements = plan.phases.iter().any(|phase| !phase.movements.is_empty());
    let mut first_green: HashMap<(&str, &str, Turn), usize> = HashMap::new();
    let mut green_pairs: HashSet<(&str, &str)> = HashSet::new();

    for (phase_index, phase) in plan.phases.iter().enumerate() {
        let phase_path = format!("{path}.phases[{phase_index}]");
        // The model has no phase-level indication, so a phase is "green" only by name: a
        // movement-less phase whose name says green controls nothing it announces.
        if declares_movements
            && phase.movements.is_empty()
            && phase.name.to_lowercase().contains("green")
        {
            issues.push(ValidationIssue {
                path: format!("{phase_path}.movements"),
                message: "a green phase must list the movements it controls".into(),
            });
        }
        let greens: Vec<(usize, &SignalMovement)> = phase
            .movements
            .iter()
            .enumerate()
            .filter(|(_, movement)| movement.indication == SignalIndication::Green)
            .collect();
        for (movement_index, movement) in &greens {
            let key = (
                movement.from_edge.as_str(),
                movement.to_edge.as_str(),
                movement.turn,
            );
            match first_green.get(&key) {
                Some(&earlier) if earlier != phase_index => issues.push(ValidationIssue {
                    path: format!("{phase_path}.movements[{movement_index}]"),
                    message: format!("is already green in phases[{earlier}] of this plan"),
                }),
                Some(_) => {}
                None => {
                    first_green.insert(key, phase_index);
                }
            }
            green_pairs.insert((movement.from_edge.as_str(), movement.to_edge.as_str()));
        }
        for (position, (_, movement)) in greens.iter().enumerate() {
            for (other_index, other) in &greens[position + 1..] {
                if let Some(message) = green_conflict(edges, movement, other) {
                    issues.push(ValidationIssue {
                        path: format!("{phase_path}.movements[{other_index}]"),
                        message: message.into(),
                    });
                }
            }
        }
    }

    // A plan that lists no movements gets its programs from the compiler (the OSM import
    // emits empty green/clearance phases), so its coverage cannot be judged here.
    if declares_movements
        && let Some(pairs) = through_pairs(plan, edges)
    {
        let uncovered: Vec<String> = pairs
            .iter()
            .filter(|(from, to)| !green_pairs.contains(&(from.as_str(), to.as_str())))
            .map(|(from, to)| format!("'{from}' -> '{to}'"))
            .collect();
        if !uncovered.is_empty() {
            issues.push(ValidationIssue {
                path: format!("{path}.phases"),
                message: format!(
                    "no phase gives a green indication to the through movement {}",
                    uncovered.join(", ")
                ),
            });
        }
    }
    issues
}

/// The conservative conflict rule for two movements that are green in one phase.
///
/// Only which edges meet the plan's node is known, not lane-level turn permissions, so
/// anything that shares an approach or an exit is treated as a physical conflict:
/// - two movements leaving the same approach towards different exits;
/// - two movements entering the same exit from different approaches;
/// - two opposing left turns (their approaches face each other).
///
/// Straight-through movements on different approaches, and a movement against its
/// reverse, do not conflict.
fn green_conflict(
    edges: &HashMap<&str, &RoadEdge>,
    movement: &SignalMovement,
    other: &SignalMovement,
) -> Option<&'static str> {
    if movement.from_edge == other.from_edge && movement.to_edge != other.to_edge {
        return Some("conflicts with another green movement leaving the same approach");
    }
    if movement.to_edge == other.to_edge && movement.from_edge != other.from_edge {
        return Some("conflicts with another green movement entering the same exit");
    }
    if movement.turn == Turn::Left && other.turn == Turn::Left {
        let approach = approach_heading(edges, &movement.from_edge)?;
        let opposing = approach_heading(edges, &other.from_edge)?;
        if heading_gap(approach, opposing) >= 180.0 - HEADING_TOLERANCE_DEG {
            return Some("conflicts with an opposing left turn that is also green");
        }
    }
    None
}

/// Straight-through movements the network around the plan's node implies: an inbound edge
/// paired with an outbound edge whose travel headings differ by at most
/// `HEADING_TOLERANCE_DEG`, without the U-turn back along the approach.
///
/// Left and right turns are not inferred: the scenario carries no lane-level turn
/// permissions, so treating every pair of edges meeting at the node as a movement would
/// reject normal plans. Returns `None` when the geometry cannot be derived (the node has
/// no inbound or no outbound edge), so coverage is skipped instead of guessed.
fn through_pairs(
    plan: &SignalPlan,
    edges: &HashMap<&str, &RoadEdge>,
) -> Option<Vec<(String, String)>> {
    let mut inbound = Vec::new();
    let mut outbound = Vec::new();
    for edge in edges.values() {
        if edge.to_node == plan.node_id {
            inbound.push(*edge);
        }
        if edge.from_node == plan.node_id {
            outbound.push(*edge);
        }
    }
    // determinism: HashMap iteration order is not stable, so the reported movements and
    // their order are fixed by sorting the edges by id.
    inbound.sort_by(|a, b| a.id.cmp(&b.id));
    outbound.sort_by(|a, b| a.id.cmp(&b.id));
    if inbound.is_empty() || outbound.is_empty() {
        return None;
    }
    let mut pairs = Vec::new();
    for from in &inbound {
        let Some(approach) = edge_heading(from, true) else {
            continue;
        };
        for to in &outbound {
            if to.id == from.id || to.to_node == from.from_node {
                continue;
            }
            let Some(exit) = edge_heading(to, false) else {
                continue;
            };
            if heading_gap(approach, exit) <= HEADING_TOLERANCE_DEG {
                pairs.push((from.id.clone(), to.id.clone()));
            }
        }
    }
    Some(pairs)
}

/// Travel heading of the approach into the plan's node, in degrees.
fn approach_heading(edges: &HashMap<&str, &RoadEdge>, edge_id: &str) -> Option<f64> {
    edge_heading(edges.get(edge_id)?, true)
}

/// Travel heading of the edge at its end (the last segment) or its start (the first).
fn edge_heading(edge: &RoadEdge, at_end: bool) -> Option<f64> {
    let (from, to) = if at_end {
        let last = edge.geometry.len().checked_sub(1)?;
        (edge.geometry.get(last.checked_sub(1)?)?, edge.geometry.get(last)?)
    } else {
        (edge.geometry.first()?, edge.geometry.get(1)?)
    };
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    if !dx.is_finite() || !dy.is_finite() || (dx == 0.0 && dy == 0.0) {
        return None;
    }
    Some(dy.atan2(dx).to_degrees())
}

/// Angle between two headings in degrees, in `[0, 180]`.
fn heading_gap(first: f64, second: f64) -> f64 {
    let gap = (first - second).abs() % 360.0;
    if gap > 180.0 { 360.0 - gap } else { gap }
}

#[derive(Default)]
struct Validator {
    errors: Vec<ValidationIssue>,
}

impl Validator {
    fn error(&mut self, path: impl Into<String>, message: impl Into<String>) {
        self.errors.push(ValidationIssue {
            path: path.into(),
            message: message.into(),
        });
    }

    fn finish(self) -> Result<(), ValidationErrors> {
        if self.errors.is_empty() {
            Ok(())
        } else {
            Err(ValidationErrors(self.errors))
        }
    }

    fn schema(&mut self, version: u32, path: &str) {
        if version != SCHEMA_VERSION {
            self.error(path, format!("unsupported schema version {version}"));
        }
    }

    fn text(&mut self, value: &str, path: &str) {
        if value.trim().is_empty() {
            self.error(path, "must not be empty");
        }
    }

    fn unique<'a>(&mut self, ids: &mut HashSet<&'a str>, id: &'a str, path: &str) {
        if !ids.insert(id) {
            self.error(path, "duplicates an id in the same collection");
        }
    }

    fn finite(&mut self, value: f64, path: &str) {
        if !value.is_finite() {
            self.error(path, "must be finite");
        }
    }

    fn positive(&mut self, value: f64, path: &str) {
        self.finite(value, path);
        if value <= 0.0 {
            self.error(path, "must be greater than zero");
        }
    }

    fn point(&mut self, point: &crate::model::Point2, path: &str) {
        self.finite(point.x, &format!("{path}.x"));
        self.finite(point.y, &format!("{path}.y"));
        self.finite(point.z, &format!("{path}.z"));
    }

    fn endpoint(&mut self, edge: &RoadEdge, node: &RoadNode, path: &str, start: bool) {
        let point = if start {
            edge.geometry.first()
        } else {
            edge.geometry.last()
        };
        let Some(point) = point else {
            return;
        };
        if point != &node.position {
            self.error(path, "does not match its referenced node position");
        }
    }

    fn edge_geometry(&mut self, edge: &RoadEdge, path: &str) {
        if edge.geometry.len() < 2 {
            self.error(format!("{path}.geometry"), "must contain at least two points");
        }
        for (index, point) in edge.geometry.iter().enumerate() {
            self.point(point, &format!("{path}.geometry[{index}]"));
        }
        let length = edge.length_m();
        if !length.is_finite() {
            self.error(format!("{path}.geometry"), "length must be finite");
        } else if length <= 0.0 {
            self.error(format!("{path}.geometry"), "length must be greater than zero");
        }
    }

    fn reference(&mut self, reference: &ScenarioReference, path: &str) {
        self.text(&reference.scenario_id, &format!("{path}.scenario_id"));
        if reference.revision == 0 {
            self.error(format!("{path}.revision"), "must be greater than zero");
        }
    }

    /// Bike facility and buffer, which only a bicycle lane may carry.
    fn bike_facility(&mut self, lane: &crate::model::Lane, path: &str) {
        let facility_path = format!("{path}.facility");
        let buffer_path = format!("{path}.buffer_width_m");
        if !matches!(lane.use_, LaneUse::Bicycle) {
            if lane.facility.is_some() {
                self.error(&facility_path, "is only set on a bicycle lane");
            }
            if lane.buffer_width_m.is_some() {
                self.error(&buffer_path, "is only set on a bicycle lane");
            }
            return;
        }
        if let Some(buffer) = lane.buffer_width_m {
            self.positive(buffer, &buffer_path);
            if buffer > lane.width_m {
                self.error(&buffer_path, "must not be wider than the lane it buffers");
            }
        }
        match lane.facility {
            Some(crate::model::BikeFacility::Buffered) if lane.buffer_width_m.is_none() => {
                self.error(&buffer_path, "is required by a buffered bike lane");
            }
            Some(crate::model::BikeFacility::Painted) if lane.buffer_width_m.is_some() => {
                self.error(&buffer_path, "is not used by a painted bike lane");
            }
            _ => {}
        }
    }

    /// Median, sidewalk and curb of the road cross-section.
    fn cross_section(&mut self, cross_section: &CrossSection, carriageway_m: f64) {
        if let Some(median) = &cross_section.median {
            let path = "road.cross_section.median.width_m";
            self.positive(median.width_m, path);
            if median.width_m > carriageway_m / 2.0 {
                self.error(path, "must not exceed half the carriageway width");
            }
        }
        if let Some(sidewalk) = &cross_section.sidewalk {
            self.sidewalk_side("left", sidewalk.left_present, sidewalk.left_width_m);
            self.sidewalk_side("right", sidewalk.right_present, sidewalk.right_width_m);
        }
        if let Some(curb) = &cross_section.curb {
            let path = "road.cross_section.curb.height_m";
            match (curb.present, curb.height_m) {
                (true, Some(height)) => self.positive(height, path),
                (false, Some(_)) => {
                    self.error(path, "must not be set when the curb is not present");
                }
                _ => {}
            }
        }
    }

    /// One side of the sidewalk: a width is only meaningful where it is present.
    fn sidewalk_side(&mut self, side: &str, present: bool, width: Option<f64>) {
        let path = format!("road.cross_section.sidewalk.{side}_width_m");
        match (present, width) {
            (true, Some(width)) => self.positive(width, &path),
            (false, Some(_)) => {
                self.error(&path, "must not be set when the sidewalk is not present");
            }
            _ => {}
        }
    }
}
