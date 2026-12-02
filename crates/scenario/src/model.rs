//! Versioned, JSON-serializable traffic planning documents.
//!
//! Lengths are metres, times are seconds, and speeds are metres per second.
//! Lane and route vectors preserve their authored order.

use serde::{Deserialize, Serialize};

/// Schema version shared by scenario and experiment documents.
pub const SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct Scenario {
    pub schema_version: u32,
    pub id: String,
    pub revision: u32,
    pub name: String,
    pub road: RoadNetwork,
    pub demand: DemandModel,
    pub signals: SignalModel,
    pub transit: TransitModel,
    pub simulation: SimulationConfig,
    /// Planning context around the study area; absent when nothing is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<ScenarioContext>,
}

/// PDDG Chapter 3 area types, as the MassDOT design catalog names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AreaType {
    RuralNatural,
    RuralVillage,
    RuralDeveloped,
    SuburbanLowDensity,
    SuburbanHighDensity,
    SuburbanTownCenter,
    UrbanPark,
    UrbanResidential,
    Cbd,
}

/// Land-use, pedestrian and transit context of the study area.
///
/// Every value is optional: a missing value is unknown, never "no". Fields
/// named in `inferred` come from a documented heuristic, not mapped or surveyed
/// data, and must be presented as estimates.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ScenarioContext {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area_type: Option<AreaType>,
    /// Inside a census urbanized area or urban cluster.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub urbanized: Option<bool>,
    /// The nearest OSM `place` class (city, town, suburb, village, ...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place_class: Option<String>,
    /// Sidewalk sides are relative to the principal roadway's direction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidewalk_left: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidewalk_right: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidewalk_left_width_m: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidewalk_right_width_m: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pedestrians_legally_allowed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub posted_speed_mps: Option<f64>,
    /// A fixed-route transit service uses the corridor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transit_service: Option<bool>,
    /// Names of the fields above whose value is inferred rather than mapped.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inferred: Vec<String>,
}

impl ScenarioContext {
    /// Field names `inferred` may list.
    pub const FIELDS: [&'static str; 10] = [
        "area_type",
        "urbanized",
        "place_class",
        "sidewalk_left",
        "sidewalk_right",
        "sidewalk_left_width_m",
        "sidewalk_right_width_m",
        "pedestrians_legally_allowed",
        "posted_speed_mps",
        "transit_service",
    ];
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct Experiment {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub baseline: ScenarioReference,
    pub candidate: ScenarioReference,
}

/// An immutable scenario revision held by the scenario store.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ScenarioReference {
    pub scenario_id: String,
    pub revision: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SimulationConfig {
    pub begin_s: f64,
    pub end_s: f64,
    pub step_s: f64,
    pub random_seed: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct RoadNetwork {
    pub nodes: Vec<RoadNode>,
    pub edges: Vec<RoadEdge>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct RoadNode {
    pub id: String,
    pub position: Point2,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct Point2 {
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub z: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct RoadEdge {
    pub id: String,
    pub from_node: String,
    pub to_node: String,
    pub geometry: Vec<Point2>,
    pub speed_limit_mps: f64,
    /// Cross-section lanes, ordered left to right in the edge direction.
    pub lanes: Vec<Lane>,
}

impl RoadEdge {
    /// Polyline length in metres, ignoring elevation.
    pub fn length_m(&self) -> f64 {
        self.geometry.windows(2).fold(0.0, |length, segment| {
            let dx = segment[1].x - segment[0].x;
            let dy = segment[1].y - segment[0].y;
            length + (dx * dx + dy * dy).sqrt()
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaneUse {
    General,
    Bus,
    Bicycle,
    Parking,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaneDirection {
    Forward,
    Backward,
    Both,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct Lane {
    pub id: String,
    #[serde(rename = "use")]
    pub use_: LaneUse,
    pub direction: LaneDirection,
    pub width_m: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct DemandModel {
    pub flows: Vec<DemandFlow>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VehicleType {
    Passenger,
    Truck,
    Bus,
    Bicycle,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct DemandFlow {
    pub id: String,
    pub origin_edge: String,
    pub destination_edge: String,
    pub vehicle_type: VehicleType,
    pub count: u32,
    pub start_s: f64,
    /// Departure `i` occurs at `start_s + i * interval_s`.
    pub interval_s: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SignalModel {
    pub plans: Vec<SignalPlan>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SignalPlan {
    pub id: String,
    pub node_id: String,
    pub offset_s: f64,
    pub phases: Vec<SignalPhase>,
}

impl SignalPlan {
    pub fn cycle_length_s(&self) -> f64 {
        self.phases.iter().fold(0.0, |length, phase| length + phase.duration_s)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SignalPhase {
    pub name: String,
    pub duration_s: f64,
    /// Movements not listed in a phase have a red indication.
    pub movements: Vec<SignalMovement>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SignalMovement {
    pub from_edge: String,
    pub to_edge: String,
    pub turn: Turn,
    pub indication: SignalIndication,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Turn {
    Straight,
    Left,
    Right,
    Uturn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignalIndication {
    Green,
    Yellow,
    Red,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct TransitModel {
    pub stops: Vec<TransitStop>,
    pub lines: Vec<TransitLine>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct TransitStop {
    pub id: String,
    pub name: String,
    pub edge_id: String,
    /// Distance from the edge start to the upstream end of the stop.
    pub position_m: f64,
    pub length_m: f64,
    pub accessible: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct TransitLine {
    pub id: String,
    pub name: String,
    pub route_edge_ids: Vec<String>,
    pub stops: Vec<TransitStopVisit>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct TransitStopVisit {
    pub stop_id: String,
    pub dwell_time_s: f64,
}
