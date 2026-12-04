//! Port of VISSIM 2027 Simulation.dll `ICarFollowingModel` and
//! `CWiedemann74InteractionModel` (decompiled, not original source).
//!
//! Recovered from `ICarFollowingModel::Create` at 0x18003faa0,
//! `CWiedemann74InteractionModel::ApproximateGrossSafetyDistance` at 0x180042ef0,
//! and `CWiedemann74InteractionModel::GetW74axAddInternal` at 0x180043780.
//!
//! Units are the simulation core's SI units: metres, metres/second, and
//! metres/second^2. VISSIM project display units are converted before these
//! functions are called.

use std::error::Error;
use std::fmt;

pub mod acceleration_builder;
pub mod acceleration_candidates;
pub mod action;
pub mod cached_lookup;
pub mod closing_threshold;
pub mod comfort_gap;
pub mod comfort_gap_2025;
pub mod comfort_gap_real;
pub mod conflict_gap;
pub mod conflict_handlers;
pub mod controller;
pub mod desired_distance;
pub mod engine_api;
pub mod full_model;
pub mod gap_real;
pub mod insertion;
pub mod lane_change;
pub mod lane_change_gap;
pub mod mapping;
pub mod pedestrian;
pub mod pedestrian_api;
pub mod pedestrian_population;
pub mod pedestrian_runtime;
pub mod pedestrian_scenario;
pub mod pedestrian_step;
pub mod pedestrian_validation;
pub mod platoon;
pub mod priority_real;
pub mod rbc_controller;
pub mod rbc_runtime;
pub mod rng;
pub mod signal_controller;
pub mod signal_engine;
pub mod signal_real;
pub mod signal_scenario;
pub mod slot13;
pub mod state_extract;
pub mod state_fill;
pub mod state_real;
pub mod step;
pub mod sumo_adapters;
pub mod sumo_signal_adapter;
pub mod thresholds;
pub mod vap;
pub mod vap_runtime;
pub mod vtable_lifecycle;
pub mod z_sample;

/// Model ids stored in `CDrivingBehavior + 0x30`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CarFollowingModel {
    NoInteraction,
    Wiedemann74,
    Wiedemann99,
    Cacc,
}

/// Error returned for a model id outside VISSIM's four-value enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidModelId {
    pub id: i32,
}

impl fmt::Display for InvalidModelId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid enum value")
    }
}

impl Error for InvalidModelId {}

/// Result of `ICarFollowingModel::Create`, including its platooning wrapper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreatedModel {
    Plain(CarFollowingModel),
    PlatoonApproacher(CarFollowingModel),
}

impl CarFollowingModel {
    /// Translate `ICarFollowingModel::Create`'s dispatch on the behavior's
    /// `carFollowModType` field. The C++ implementation throws for other ids.
    pub fn from_vissim_id(id: i32) -> Result<Self, InvalidModelId> {
        match id {
            1 => Ok(Self::NoInteraction),
            2 => Ok(Self::Wiedemann74),
            3 => Ok(Self::Wiedemann99),
            4 => Ok(Self::Cacc),
            _ => Err(InvalidModelId { id }),
        }
    }

    /// Translate the `IsPlatooningActive` wrapper applied after model creation.
    pub fn from_vissim_id_with_platooning(
        id: i32,
        platooning: bool,
    ) -> Result<CreatedModel, InvalidModelId> {
        let model = Self::from_vissim_id(id)?;
        Ok(if platooning {
            CreatedModel::PlatoonApproacher(model)
        } else {
            CreatedModel::Plain(model)
        })
    }
}

/// Parameters shared by the default driving behavior and a per-vehicle-class
/// override. The binary uses different field offsets for the two structs, but
/// both provide the same three values to the W74 safety-distance calculation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FollowingBehavior {
    /// Standstill distance term `ax` (`w74ax`, default 2.0).
    pub ax: f64,
    /// Coefficient multiplied by speed in the comfort-distance term.
    pub speed_coef: f64,
    /// Constant added to the speed term in the comfort-distance calculation.
    pub const_term: f64,
}

/// Return layout of `CWiedemann74InteractionModel::ApproximateGrossSafetyDistance`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SafetyDistances {
    pub min: f64,
    pub scale: f64,
    pub comfort: f64,
    pub max: f64,
}

fn effective_behavior(
    behavior: &FollowingBehavior,
    class_override: Option<&FollowingBehavior>,
) -> FollowingBehavior {
    match class_override {
        Some(override_behavior) => *override_behavior,
        None => *behavior,
    }
}

/// Translate `CWiedemann74InteractionModel::GetW74axAddInternal`.
///
/// The first argument is the per-vehicle safety factor `z` (VISSIM default
/// 0.5), not speed: it returns `2*z + ax - 1`. The per-class `ax` replaces the
/// behavior's default when an override exists.
pub fn get_w74_ax_add_internal(
    z: f64,
    behavior: &FollowingBehavior,
    class_override: Option<&FollowingBehavior>,
) -> f64 {
    let behavior = effective_behavior(behavior, class_override);
    z + z + (behavior.ax - 1.0)
}

/// Translate `CWiedemann74InteractionModel::ApproximateGrossSafetyDistance`.
///
/// Argument order per the 2025 decompile (simulation_build_mismatch.md §4.5):
/// `(z, v, len, type)` — `z` is the per-vehicle safety factor (VISSIM default
/// 0.5), `v` the speed in m/s. The decompiled method has an unused leading
/// double parameter; it is omitted here. `scale` is the trailing stack
/// argument that multiplies the comfort term and is returned unchanged.
pub fn approximate_gross_safety_distance(
    z: f64,
    speed: f64,
    vehicle_length: f64,
    behavior: &FollowingBehavior,
    class_override: Option<&FollowingBehavior>,
    scale: f64,
) -> SafetyDistances {
    let behavior = effective_behavior(behavior, class_override);

    let mut min_gap = z + z + (behavior.ax - 1.0);
    if min_gap <= 0.0 {
        min_gap = 0.0;
    }
    min_gap += vehicle_length;

    let speed = if speed <= 0.1 { 0.1 } else { speed };

    let mut comfort = speed.sqrt() * (behavior.speed_coef * z + behavior.const_term) * scale;
    if comfort <= 0.0 {
        comfort = 0.0;
    }

    SafetyDistances {
        min: min_gap,
        scale,
        comfort,
        max: min_gap + comfort,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn behavior() -> FollowingBehavior {
        FollowingBehavior {
            ax: 2.0,
            speed_coef: 1.5,
            const_term: 2.0,
        }
    }

    #[test]
    fn factory_dispatches_the_four_vissim_model_ids() {
        assert_eq!(
            CarFollowingModel::from_vissim_id(1),
            Ok(CarFollowingModel::NoInteraction)
        );
        assert_eq!(
            CarFollowingModel::from_vissim_id(2),
            Ok(CarFollowingModel::Wiedemann74)
        );
        assert_eq!(
            CarFollowingModel::from_vissim_id(3),
            Ok(CarFollowingModel::Wiedemann99)
        );
        assert_eq!(
            CarFollowingModel::from_vissim_id(4),
            Ok(CarFollowingModel::Cacc)
        );
        assert_eq!(
            CarFollowingModel::from_vissim_id(5),
            Err(InvalidModelId { id: 5 })
        );
        assert_eq!(
            CarFollowingModel::from_vissim_id_with_platooning(2, true),
            Ok(CreatedModel::PlatoonApproacher(
                CarFollowingModel::Wiedemann74
            ))
        );
    }

    #[test]
    fn ax_add_uses_default_and_class_override() {
        let default = behavior();
        assert_eq!(get_w74_ax_add_internal(10.0, &default, None), 21.0);

        let override_behavior = FollowingBehavior { ax: 3.0, ..default };
        assert_eq!(
            get_w74_ax_add_internal(10.0, &default, Some(&override_behavior)),
            22.0
        );
    }

    #[test]
    fn safety_distance_matches_the_decompiled_expression_order() {
        let distances = approximate_gross_safety_distance(10.0, 0.25, 4.5, &behavior(), None, 1.0);

        assert_eq!(distances.min, 25.5);
        assert_eq!(distances.comfort, 8.5);
        assert_eq!(distances.max, 34.0);
        assert_eq!(distances.scale, 1.0);
    }

    #[test]
    fn safety_distance_clamps_vfactor_and_negative_minimum_gap() {
        let distances = approximate_gross_safety_distance(
            0.0,
            0.0,
            4.5,
            &FollowingBehavior {
                ax: 0.5,
                ..behavior()
            },
            None,
            2.0,
        );

        assert_eq!(distances.min, 4.5);
        assert!((distances.comfort - 1.2649110640673518).abs() < 1e-12);
        assert!((distances.max - 5.764911064067352).abs() < 1e-12);
    }

    #[test]
    fn class_override_controls_all_safety_distance_parameters() {
        let override_behavior = FollowingBehavior {
            ax: 3.0,
            speed_coef: 2.0,
            const_term: 1.0,
        };
        let distances = approximate_gross_safety_distance(
            10.0,
            1.0,
            4.5,
            &behavior(),
            Some(&override_behavior),
            1.0,
        );

        assert_eq!(distances.min, 26.5);
        assert_eq!(distances.comfort, 21.0);
        assert_eq!(distances.max, 47.5);
    }
}
