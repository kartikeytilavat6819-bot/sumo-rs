//! Typed mapping from SUMO-like vehicle/lane state to the VISSIM structs used
//! by the W74 path (`gap_real::{Edge, StateIterator, DrivingBehavior}` and
//! `acceleration_builder::{SubjectVehicle, OtherVehicle}`).
//!
//! Offsets are PROVEN (decompiled reads); meanings are inferred from how the
//! formulas use them. Every inferred meaning is tagged UNPROVEN.
//!
//! Key inferences (from gap_real.rs / analysis/*.md):
//! - The gap_real "Edge" is a vehicle-like object (type byte +8, vehicle-type
//!   ptr +0x208, direction flag +0x5dd, recovery fields +0x4f8/+0x6a8 that
//!   analysis/acceleration.md reads from the vehicle).
//! - `StateIterator.leading` (`param[0]`) is the ego vehicle and `trailing`
//!   (`param[1]`) is the object in front: the relative distance is
//!   `trailing+0x10 - leading+0x10`, and braking distance / recovery are read
//!   from `leading`. UNPROVEN.
//! - `fill_four` computes `sqrt(|cb(v)|) * (z * bx_mult + bx_add)`, the W74
//!   `bx` term, so callbacks 4/5 return speed, behavior +0x40/+0x48 are
//!   `bx_add`/`bx_mult`, and edge +0x260 is the per-vehicle `z` (default 0.5).
//!   UNPROVEN.
//! - Slot 14 computes `a * ZS + v(+0xd8)` capped by the other's +0xd8 and
//!   `(v_new - v) / a`: +0xd8 is speed and `ZS` is the step length in seconds,
//!   not the "route coord" named in acceleration_builder.rs. UNPROVEN.

use crate::acceleration_builder::{OtherVehicle, SubjectVehicle};
use crate::gap_real::{
    DrivingBehavior, Edge, EdgeAux, StateIterator, VehicleClassFollowingBehavior, VehicleType,
};

/// VISSIM object type byte (+8) for a vehicle. PROVEN: codes 1..=6 are the
/// vehicle range (`(type-1) as u8 < 6`). UNPROVEN: which code is "car".
pub const VISSIM_CAR_TYPE_CODE: i8 = 1;

/// Default per-vehicle `z` used when behavior +0x250 is 0. PROVEN literal.
pub const DEFAULT_Z: f64 = 0.5;

/// SUMO-like per-vehicle state (MSVehicle / MSVehicleType / MSLane reads).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SumoVehicle {
    /// Identity of the vehicle type (C++ `MSVehicleType*`); used only as a map key.
    pub type_handle: usize,
    /// `MSVehicle::getPositionOnLane()` (front bumper, m), lane-relative.
    pub lane_pos: f64,
    /// `MSVehicle::getSpeed()` (m/s).
    pub speed: f64,
    /// `MSVehicle::getAcceleration()` (m/s^2).
    pub acceleration: f64,
    /// `MSVehicleType::getLength()` (m).
    pub length: f64,
    /// `MSCFModel::getMaxDecel()` (m/s^2, positive).
    pub decel: f64,
    /// Per-vehicle W74 stochastic factor in [0, 1]; SUMO has no equivalent.
    pub z: f64,
}

/// SUMO-like W74 parameters (vType attributes).
#[derive(Debug, Clone, PartialEq)]
pub struct SumoW74Params {
    /// W74 `ax` (default 2.0). SUMO analogue UNPROVEN (minGap differs).
    pub ax: f64,
    /// W74 additive bx part (default 2.0).
    pub bx_add: f64,
    /// W74 multiplicative bx part (default 3.0).
    pub bx_mult: f64,
    /// true -> read per-vehicle `z` (behavior +0x250 != 0); false -> 0.5.
    pub use_vehicle_z: bool,
    /// Some(d) -> `IsStandstillDistanceIsFixActive` with value +0x210 = d.
    pub standstill_fix: Option<f64>,
    /// Per-vehicle-type `ax` overrides (`TryGetVehClassFollowingBehavior...` +0x18).
    pub veh_class_ax: Vec<(usize, f64)>,
}

impl Default for SumoW74Params {
    fn default() -> Self {
        SumoW74Params {
            ax: 2.0,
            bx_add: 2.0,
            bx_mult: 3.0,
            use_vehicle_z: false,
            standstill_fix: None,
            veh_class_ax: Vec::new(),
        }
    }
}

/// SUMO step length (ms, `DELTA_T`) -> global `*ZS` (s). UNPROVEN meaning of ZS.
pub fn zs_from_delta_t(delta_t_ms: i64) -> f64 {
    delta_t_ms as f64 / 1000.0
}

/// Callback 4/5 contract: speed of the object. UNPROVEN (inferred from bx).
fn speed_of(e: &Edge, _context: usize) -> f64 {
    e.value_48
}

/// SUMO vehicle -> gap_real `Edge` (vehicle-like object).
pub fn to_edge(v: &SumoVehicle) -> Edge {
    Edge {
        char_5dd: 0,       // +0x5dd direction flag; SUMO never drives backwards. UNPROVEN
        field_9a8: 0,      // +0x9a8 unknown; 0 keeps the normal standstill branch. UNPROVEN
        value_260: v.z,    // +0x260 per-vehicle z. UNPROVEN
        type_code: VISSIM_CAR_TYPE_CODE, // +8 object type. UNPROVEN code choice
        subtype: 0,        // +9 only read when type == 9 (signal/stop objects)
        aux: Some(EdgeAux { value_40: v.length }), // +0x18 -> +0x40 length. UNPROVEN
        field_6b8: 1.0,    // +0x6b8 distance scale; 1.0 neutral. UNPROVEN
        flag_6c0: 0,       // +0x6c0 disables the scaled-distance branch. UNPROVEN
        value_4f8: 0.0,    // +0x4f8 / +0x6a8 equal -> recovery inactive. UNPROVEN
        value_6a8: 0.0,
        value_48: v.speed, // +0x48 speed (braking distance v^2/2b). UNPROVEN
        value_188: -v.decel, // +0x188 max decel, negative. UNPROVEN
        value_10: v.lane_pos, // +0x10 longitudinal position (lane_change.md). LIKELY
        vehicle_type: Some(VehicleType { handle: v.type_handle }), // +0x208
        byte_74: 0,        // +0x74 / +0x104 cap flags. UNPROVEN
        byte_104: 0,
    }
}

/// SUMO W74 params -> gap_real `DrivingBehavior`.
pub fn to_driving_behavior(p: &SumoW74Params) -> DrivingBehavior {
    DrivingBehavior {
        value_38: p.ax,                                   // +0x38 ax (lib.rs w74ax). LIKELY
        flag_250: p.use_vehicle_z as i8,                  // +0x250 use per-vehicle z. UNPROVEN
        value_210: p.standstill_fix.unwrap_or(0.0),       // +0x210 fixed standstill dist
        is_standstill_distance_fix_active: p.standstill_fix.is_some(),
        value_268: 1.0,                                   // +0x268 recovery factor. UNPROVEN
        value_40: p.bx_add,                               // +0x40 bx_add. UNPROVEN
        value_48: p.bx_mult,                              // +0x48 bx_mult. UNPROVEN
        is_recovery_slow_active: false,                   // no SUMO equivalent
        is_enforce_absolute_braking_distance_active: false, // no SUMO equivalent
        veh_class_overrides: p
            .veh_class_ax
            .iter()
            .map(|&(h, ax)| (h, VehicleClassFollowingBehavior { value_18: ax }))
            .collect(),
    }
}

/// Ego + optional leader -> gap_real `StateIterator`.
pub fn to_state_iterator(ego: &SumoVehicle, leader: Option<&SumoVehicle>) -> StateIterator {
    StateIterator {
        leading: Some(to_edge(ego)),      // param[0] = ego. UNPROVEN naming
        trailing: leader.map(to_edge),    // param[1] = front object. UNPROVEN naming
        scalar: 0.0,                      // [2] subtracted from front length. UNPROVEN
        flag: 0,                          // [3] 0 -> add front length to gap. UNPROVEN
        callback_4: Some(speed_of),       // [4] ego speed getter. UNPROVEN
        callback_5: Some(speed_of),       // [5] front speed getter. UNPROVEN
        context: 0,                       // [6] opaque; unused by speed_of
        flag_byte: 0,                     // [8] selects +0x74 cap byte. UNPROVEN
        scalar9: 0.0,                     // [9] offset subtracted from position diff. UNPROVEN
    }
}

/// Ego -> slot 14 `SubjectVehicle`.
pub fn to_subject(ego: &SumoVehicle) -> SubjectVehicle {
    SubjectVehicle {
        route_coord: ego.speed,         // +0xd8 is speed. UNPROVEN
        min_acceleration: -ego.decel,   // +0x180 lower accel clamp. UNPROVEN
        direction_flag: 0,              // +0x5dd. UNPROVEN
    }
}

/// Leader -> slot 14 `OtherVehicle`.
pub fn to_other(leader: &SumoVehicle) -> OtherVehicle {
    OtherVehicle {
        vehicle_type: VISSIM_CAR_TYPE_CODE, // +8. PROVEN offset, UNPROVEN code
        route_coord: leader.speed,          // +0xd8 speed. UNPROVEN
        speed: leader.acceleration,         // +0xe0 acceleration (clamped <= 0). UNPROVEN
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::acceleration_builder::build_acceleration;
    use crate::gap_real::{fill_four, relative_distance, standstill_gap_distance};

    fn veh(lane_pos: f64, speed: f64) -> SumoVehicle {
        SumoVehicle {
            type_handle: 7,
            lane_pos,
            speed,
            acceleration: -1.0,
            length: 5.0,
            decel: 4.5,
            z: 0.5,
        }
    }

    #[test]
    fn edge_fields_map_from_sumo_vehicle() {
        let e = to_edge(&veh(12.0, 8.0));
        assert_eq!(e.value_10, 12.0);
        assert_eq!(e.value_48, 8.0);
        assert_eq!(e.value_188, -4.5);
        assert_eq!(e.aux, Some(EdgeAux { value_40: 5.0 }));
        assert_eq!(e.vehicle_type, Some(VehicleType { handle: 7 }));
        assert!(((e.type_code - 1) as u8) < 6);
    }

    #[test]
    fn behavior_maps_overrides_and_fix() {
        let p = SumoW74Params {
            standstill_fix: Some(1.5),
            veh_class_ax: vec![(7, 3.0)],
            ..Default::default()
        };
        let b = to_driving_behavior(&p);
        assert!(b.is_standstill_distance_fix_active);
        assert_eq!(b.value_210, 1.5);
        assert_eq!(
            b.try_veh_class(&VehicleType { handle: 7 }),
            Some(VehicleClassFollowingBehavior { value_18: 3.0 })
        );
    }

    #[test]
    fn standstill_without_leader_is_ax() {
        // (ax-1) + z + z with z = 0.5 -> ax = 2.0
        let b = to_driving_behavior(&SumoW74Params {
            use_vehicle_z: true,
            ..Default::default()
        });
        let e = to_edge(&veh(0.0, 0.0));
        assert_eq!(standstill_gap_distance(&b, &e, None, |_, _, _| 0.0), 2.0);
    }

    #[test]
    fn relative_distance_is_front_minus_ego_position() {
        let s = to_state_iterator(&veh(10.0, 5.0), Some(&veh(30.0, 5.0)));
        assert_eq!(relative_distance(&s, -1.0), 20.0);
        let alone = to_state_iterator(&veh(10.0, 5.0), None);
        assert_eq!(relative_distance(&alone, -1.0), -1.0);
    }

    #[test]
    fn fill_four_reproduces_w74_bx_from_mapped_speed() {
        // bx = (bx_add + bx_mult * z) * sqrt(v) = (2 + 3*0.5) * sqrt(16) = 14
        let b = to_driving_behavior(&SumoW74Params {
            use_vehicle_z: true,
            ..Default::default()
        });
        let s = to_state_iterator(&veh(0.0, 16.0), Some(&veh(30.0, 9.0)));
        let mut out = [0.0; 4];
        fill_four(&b, &mut out, -1.0, 0.0, &s, |_, _| None, |_, _| 1.0);
        assert_eq!(out[0], 5.0); // + front length (flag == 0)
        assert_eq!(out[1], 14.0);
        assert_eq!(out[2], 1.0);
        assert_eq!(out[3], 19.0);
    }

    #[test]
    fn slot14_inputs_map_speed_and_accel() {
        let subj = to_subject(&veh(0.0, 10.0));
        assert_eq!(subj.route_coord, 10.0);
        assert_eq!(subj.min_acceleration, -4.5);
        let other = to_other(&veh(30.0, 9.0));
        assert_eq!(other.route_coord, 9.0);
        assert_eq!(other.speed, -1.0);
        // a = -1.2, v + a*ZS = 9.88, capped by leader speed 9 -> two-record branch
        let out = build_acceleration(subj, other, &[0.5, 0.0, 0.2, 1.0, 0.0, 1.0], zs_from_delta_t(100), false);
        assert_eq!(out.record_count, 2);
    }

    #[test]
    fn zs_is_step_in_seconds() {
        assert_eq!(zs_from_delta_t(1000), 1.0);
        assert_eq!(zs_from_delta_t(100), 0.1);
    }
}
