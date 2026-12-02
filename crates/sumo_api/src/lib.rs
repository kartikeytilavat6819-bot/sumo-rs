//! Browser-facing snapshot contract for the SUMO Lab bridge.
//!
//! One snapshot is a JSON object describing the visible simulation state at a
//! single TraCI step. The transport (WebSocket, SSE, polling) is deliberately
//! out of scope; this crate only fixes the payload shape and provides mock data.
//!
//! Units are SI unless the field name says otherwise: metres, m/s, degrees,
//! milliseconds. Coordinates use SUMO network coordinates (y grows north) and
//! `angle_deg` follows SUMO's convention (0 = north, clockwise).

use serde::{Deserialize, Serialize};

/// Bumped whenever a field is removed, renamed, or changes unit or meaning.
pub const SNAPSHOT_SCHEMA_VERSION: u32 = 2;

/// One simulation step as seen by the browser.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub schema_version: u32,
    /// TraCI/SUMO simulation time in milliseconds.
    pub sim_time_ms: u64,
    pub vehicles: Vec<VehicleSnapshot>,
    pub traffic_lights: Vec<TrafficLightSnapshot>,
}

/// A vehicle that is currently in the network.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VehicleSnapshot {
    pub id: String,
    /// SUMO vehicle type id (for example `car`, `bus`, `bike`).
    pub type_id: String,
    /// SUMO network x coordinate, metres.
    pub x: f64,
    /// SUMO network y coordinate, metres.
    pub y: f64,
    /// Heading in degrees, 0 = north, clockwise (TraCI `VAR_ANGLE`).
    pub angle_deg: f64,
    pub speed_mps: f64,
    pub road_id: String,
    pub lane_id: String,
    /// Offset from the start of the lane, metres.
    pub lane_position_m: f64,
    /// Accumulated waiting time in seconds (TraCI `VAR_ACCUMULATED_WAITING_TIME`);
    /// absent when unknown, never `0` for "unknown".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub waiting_time_s: Option<f64>,
}

/// A traffic light with its current program phase.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrafficLightSnapshot {
    pub id: String,
    pub phase_index: u32,
    /// May be empty; SUMO phases are not required to have a name.
    pub phase_name: String,
    /// One character per controlled link, as in TraCI (`G`, `g`, `y`, `r`, ...).
    pub state: String,
}

impl Snapshot {
    /// Serialize to the JSON payload sent to the browser.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }

    /// Parse a payload produced by [`Snapshot::to_json`] or the bridge.
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }
}

/// Deterministic mock snapshot for frontend work before the TraCI adapter exists.
///
/// Three vehicles wrap around a 150 m east-west road and one four-link signal
/// follows a fixed 32 s cycle. The same `sim_time_ms` always yields the same
/// snapshot.
pub fn mock_snapshot(sim_time_ms: u64) -> Snapshot {
    const ROAD_LENGTH_M: f64 = 150.0;
    const HALF_ROAD_M: f64 = ROAD_LENGTH_M / 2.0;

    let seconds = sim_time_ms as f64 / 1000.0;
    let vehicles = [
        ("mock-car", "car", 8.0, 0.0, -1.0, "east_0"),
        ("mock-bus", "bus", 7.0, 25.0, 1.0, "east_1"),
        ("mock-bike", "bike", 4.5, -40.0, -1.0, "bike_0"),
    ]
    .into_iter()
    .map(|(id, type_id, speed_mps, start_m, direction, lane_id)| {
        let travel = start_m + speed_mps * seconds * direction;
        let x = (travel + HALF_ROAD_M).rem_euclid(ROAD_LENGTH_M) - HALF_ROAD_M;
        VehicleSnapshot {
            id: id.to_string(),
            type_id: type_id.to_string(),
            x,
            y: 0.0,
            angle_deg: if direction > 0.0 { 90.0 } else { 270.0 },
            speed_mps,
            road_id: "east".to_string(),
            lane_id: lane_id.to_string(),
            lane_position_m: x + HALF_ROAD_M,
            // The mock has no waiting time; omission is the contract's "unknown".
            waiting_time_s: None,
        }
    })
    .collect();

    Snapshot {
        schema_version: SNAPSHOT_SCHEMA_VERSION,
        sim_time_ms,
        vehicles,
        traffic_lights: vec![mock_traffic_light(seconds)],
    }
}

fn mock_traffic_light(seconds: f64) -> TrafficLightSnapshot {
    // 12 s north-south green, 3 s amber, 2 s all-red, then the same for east-west.
    let phase = seconds.rem_euclid(32.0);
    let (phase_index, phase_name, state) = if phase < 12.0 {
        (0, "NS green", "GGrr")
    } else if phase < 15.0 {
        (1, "NS amber", "yyrr")
    } else if phase < 17.0 {
        (2, "all red", "rrrr")
    } else if phase < 29.0 {
        (3, "EW green", "rrGG")
    } else if phase < 32.0 {
        (4, "EW amber", "rryy")
    } else {
        unreachable!("rem_euclid(32.0) keeps the phase below 32")
    };
    TrafficLightSnapshot {
        id: "mock-intersection".to_string(),
        phase_index,
        phase_name: phase_name.to_string(),
        state: state.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn mock_snapshot_is_deterministic() {
        assert_eq!(mock_snapshot(5_000), mock_snapshot(5_000));
        assert_eq!(mock_snapshot(0).schema_version, SNAPSHOT_SCHEMA_VERSION);
    }

    #[test]
    fn mock_vehicles_move_and_stay_on_the_road() {
        let first = mock_snapshot(0);
        let later = mock_snapshot(5_000);
        assert_ne!(first.vehicles[0].x, later.vehicles[0].x);
        for snapshot in [first, later, mock_snapshot(60_000)] {
            let mut ids: Vec<&str> = snapshot.vehicles.iter().map(|v| v.id.as_str()).collect();
            ids.sort_unstable();
            ids.dedup();
            assert_eq!(ids.len(), snapshot.vehicles.len(), "vehicle ids must be unique");
            for vehicle in &snapshot.vehicles {
                assert!(vehicle.x >= -75.0 && vehicle.x <= 75.0, "{vehicle:?}");
                assert!(vehicle.x.is_finite() && vehicle.angle_deg.is_finite());
                assert!(vehicle.speed_mps > 0.0);
            }
        }
    }

    #[test]
    fn mock_signal_follows_its_cycle() {
        let green = mock_snapshot(0);
        assert_eq!(green.traffic_lights[0].state, "GGrr");
        assert_eq!(green.traffic_lights[0].phase_name, "NS green");
        assert_eq!(mock_snapshot(13_000).traffic_lights[0].state, "yyrr");
        assert_eq!(mock_snapshot(15_000).traffic_lights[0].state, "rrrr");
        assert_eq!(mock_snapshot(17_000).traffic_lights[0].state, "rrGG");
        assert_eq!(mock_snapshot(29_000).traffic_lights[0].state, "rryy");
        assert_eq!(mock_snapshot(31_000).traffic_lights[0].state, "rryy");
        assert_eq!(mock_snapshot(32_000).traffic_lights[0].state, "GGrr");
    }

    #[test]
    fn json_uses_the_documented_camel_case_contract() {
        let value: Value = serde_json::from_str(&mock_snapshot(1_500).to_json().unwrap()).unwrap();
        assert_eq!(value["schemaVersion"], SNAPSHOT_SCHEMA_VERSION);
        assert_eq!(value["simTimeMs"], 1_500);
        let vehicle = &value["vehicles"][0];
        for field in [
            "id",
            "typeId",
            "x",
            "y",
            "angleDeg",
            "speedMps",
            "roadId",
            "laneId",
            "lanePositionM",
        ] {
            assert!(vehicle.get(field).is_some(), "missing vehicle.{field}");
        }
        let light = &value["trafficLights"][0];
        for field in ["id", "phaseIndex", "phaseName", "state"] {
            assert!(light.get(field).is_some(), "missing trafficLights[0].{field}");
        }
    }

    #[test]
    fn json_round_trips() {
        let snapshot = mock_snapshot(7_250);
        let json = snapshot.to_json().unwrap();
        assert_eq!(Snapshot::from_json(&json).unwrap(), snapshot);
    }

    #[test]
    fn waiting_time_is_optional_and_never_fabricated() {
        let json = mock_snapshot(0).to_json().unwrap();
        assert!(!json.contains("waitingTimeS"), "no waiting time, no field: {json}");

        let with_waiting = json.replacen(
            "\"lanePositionM\":",
            "\"waitingTimeS\": 12.3, \"lanePositionM\":",
            1,
        );
        let snapshot = Snapshot::from_json(&with_waiting).unwrap();
        assert_eq!(snapshot.vehicles[0].waiting_time_s, Some(12.3));
    }

    #[test]
    fn traffic_light_state_has_one_symbol_per_link() {
        for second in 0..64 {
            let light = &mock_snapshot(second * 1_000).traffic_lights[0];
            assert_eq!(light.state.len(), 4, "time {second}s: {light:?}");
            assert!(light.state.chars().all(|c| matches!(c, 'G' | 'g' | 'y' | 'r')));
        }
    }
}
