//! Adapter connecting the real (non-stub) gap formulas in `gap_real` to the
//! W74 state-extraction path in `state_extract`.
//!
//! Field meanings are UNPROVEN guesses inherited from the decompiled code.

use crate::gap_real;
use crate::state_extract::{GapCallbacks, StateIterator};

/// Adapter carrying a real `gap_real::StateIterator`, edge handles, and a real
/// `gap_real::DrivingBehavior`, implementing `state_extract::StateIterator`.
#[derive(Clone)]
pub struct RealStateIterator {
    pub iter: gap_real::StateIterator,
    pub leading_handle: usize,
    pub trailing_handle: usize,
    pub behavior: gap_real::DrivingBehavior,
    /// Real field value at `edge + 0x58` (used when `flag_byte == 0`).
    pub edge_field_58: f64,
    /// Real field value at `edge + 0xe8` (used when `flag_byte != 0`).
    pub edge_field_e8: f64,
}

impl StateIterator for RealStateIterator {
    fn leading_edge(&self) -> usize {
        self.leading_handle
    }

    fn trailing_edge(&self) -> usize {
        self.trailing_handle
    }

    fn position(&self, edge: usize, context: usize) -> f64 {
        if edge == self.leading_handle {
            match (self.iter.callback_4, self.iter.leading.as_ref()) {
                (Some(f), Some(e)) => f(e, context),
                _ => 0.0,
            }
        } else if edge == self.trailing_handle {
            match (self.iter.callback_5, self.iter.trailing.as_ref()) {
                (Some(f), Some(e)) => f(e, context),
                _ => 0.0,
            }
        } else {
            0.0
        }
    }

    fn context(&self) -> usize {
        self.iter.context
    }

    fn flag_byte(&self) -> u8 {
        self.iter.flag_byte
    }

    fn edge_field(&self, _edge: usize) -> f64 {
        if self.iter.flag_byte != 0 {
            self.edge_field_e8
        } else {
            self.edge_field_58
        }
    }
}

/// Companion type implementing `state_extract::GapCallbacks` on top of the real
/// formulas in `gap_real`. Unported callees (`FUN_18003fd20`, map lookups) are
/// injected as callbacks.
#[derive(Clone)]
pub struct RealGapCallbacks {
    pub iter: gap_real::StateIterator,
    pub leading_edge: Option<gap_real::Edge>,
    pub trailing_edge: Option<gap_real::Edge>,
    pub fd20: Option<fn(&gap_real::Edge, &gap_real::Edge, &gap_real::DrivingBehavior) -> f64>,
    pub map_lookup:
        Option<fn(&gap_real::DrivingBehavior, &gap_real::VehicleType) -> Option<(f64, f64)>>,
    pub factor_callback: Option<fn(&gap_real::DrivingBehavior, &gap_real::StateIterator) -> f64>,
}

impl GapCallbacks for RealGapCallbacks {
    type Behavior = gap_real::DrivingBehavior;

    fn distance_gap(&self, behavior: &Self::Behavior, _leading: usize, trailing: usize) -> f64 {
        let leading_edge = match &self.leading_edge {
            Some(e) => e,
            None => return 0.0,
        };
        let third = if trailing == 0 {
            None
        } else {
            self.trailing_edge.as_ref()
        };
        let fd20 = self.fd20.unwrap_or(|_, _, _| 0.0);
        gap_real::standstill_gap_distance(behavior, leading_edge, third, fd20)
    }

    fn relative_distance<I: StateIterator>(&self, _iter: &I, _behavior: &Self::Behavior) -> f64 {
        gap_real::relative_distance(&self.iter, 0.0)
    }

    fn fill_four<I: StateIterator>(
        &self,
        behavior: &Self::Behavior,
        out: &mut [f64; 4],
        delta: f64,
        gap_value: f64,
        _iter: &I,
    ) {
        let map_lookup = self.map_lookup.unwrap_or(|_, _| None);
        let factor_callback = self.factor_callback.unwrap_or(|_, _| 1.0);
        gap_real::fill_four(
            behavior,
            out,
            delta,
            gap_value,
            &self.iter,
            map_lookup,
            factor_callback,
        )
    }
}

/// Connect the real gap formulas to the W74 state-extraction path, mapping
/// `StateExtract1` to a 7-element state array:
/// `[distance, dv, filled[0], filled[1], filled[2], filled[3], position_delta]`.
pub fn extract_state_real(iter: &RealStateIterator, callbacks: &RealGapCallbacks) -> [f64; 7] {
    let se = crate::state_extract::extract_state_1(&iter.behavior, iter, callbacks);
    [
        se.distance,
        se.dv,
        se.filled[0],
        se.filled[1],
        se.filled[2],
        se.filled[3],
        se.position_delta,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edge_basic() -> gap_real::Edge {
        gap_real::Edge {
            char_5dd: 0,
            field_9a8: 0,
            value_260: 0.5,
            type_code: 2,
            subtype: 0,
            aux: Some(gap_real::EdgeAux { value_40: 3.0 }),
            field_6b8: 2.0,
            flag_6c0: 0,
            value_4f8: 1.0,
            value_6a8: 2.0,
            value_48: 10.0,
            value_188: -50.0,
            value_10: 4.0,
            vehicle_type: None,
            byte_74: 0,
            byte_104: 0,
        }
    }

    fn behavior() -> gap_real::DrivingBehavior {
        gap_real::DrivingBehavior {
            value_38: 2.0,
            flag_250: 0,
            value_210: 5.0,
            is_standstill_distance_fix_active: false,
            value_268: 1.25,
            value_40: 1.0,
            value_48: 2.0,
            is_recovery_slow_active: false,
            is_enforce_absolute_braking_distance_active: false,
            veh_class_overrides: vec![],
        }
    }

    fn pos_lead(_e: &gap_real::Edge, _ctx: usize) -> f64 {
        10.0
    }

    fn pos_trail(_e: &gap_real::Edge, _ctx: usize) -> f64 {
        4.0
    }

    #[test]
    fn adapter_forwards_handles() {
        let iter = gap_real::StateIterator {
            leading: Some(edge_basic()),
            trailing: Some(edge_basic()),
            scalar: 0.0,
            flag: 0,
            callback_4: Some(pos_lead),
            callback_5: Some(pos_trail),
            context: 7,
            flag_byte: 1,
            scalar9: 0.0,
        };
        let a = RealStateIterator {
            iter,
            leading_handle: 11,
            trailing_handle: 22,
            behavior: behavior(),
            edge_field_58: 5.0,
            edge_field_e8: 9.0,
        };
        assert_eq!(a.leading_edge(), 11);
        assert_eq!(a.trailing_edge(), 22);
    }

    #[test]
    fn adapter_forwards_context_and_flag() {
        let iter = gap_real::StateIterator {
            leading: Some(edge_basic()),
            trailing: Some(edge_basic()),
            scalar: 0.0,
            flag: 0,
            callback_4: Some(pos_lead),
            callback_5: Some(pos_trail),
            context: 7,
            flag_byte: 1,
            scalar9: 0.0,
        };
        let a = RealStateIterator {
            iter,
            leading_handle: 11,
            trailing_handle: 22,
            behavior: behavior(),
            edge_field_58: 5.0,
            edge_field_e8: 9.0,
        };
        assert_eq!(a.context(), 7);
        assert_eq!(a.flag_byte(), 1);
    }

    #[test]
    fn adapter_position_uses_real_callbacks() {
        let iter = gap_real::StateIterator {
            leading: Some(edge_basic()),
            trailing: Some(edge_basic()),
            scalar: 0.0,
            flag: 0,
            callback_4: Some(pos_lead),
            callback_5: Some(pos_trail),
            context: 7,
            flag_byte: 0,
            scalar9: 0.0,
        };
        let a = RealStateIterator {
            iter,
            leading_handle: 11,
            trailing_handle: 22,
            behavior: behavior(),
            edge_field_58: 5.0,
            edge_field_e8: 9.0,
        };
        assert_eq!(a.position(11, 7), 10.0);
        assert_eq!(a.position(22, 7), 4.0);
    }

    #[test]
    fn adapter_edge_field_selects_by_flag() {
        let mut iter = gap_real::StateIterator {
            leading: Some(edge_basic()),
            trailing: Some(edge_basic()),
            scalar: 0.0,
            flag: 0,
            callback_4: Some(pos_lead),
            callback_5: Some(pos_trail),
            context: 7,
            flag_byte: 0,
            scalar9: 0.0,
        };
        let a0 = RealStateIterator {
            iter,
            leading_handle: 11,
            trailing_handle: 22,
            behavior: behavior(),
            edge_field_58: 5.0,
            edge_field_e8: 9.0,
        };
        assert_eq!(a0.edge_field(11), 5.0);

        iter.flag_byte = 1;
        let a1 = RealStateIterator {
            iter,
            leading_handle: 11,
            trailing_handle: 22,
            behavior: behavior(),
            edge_field_58: 5.0,
            edge_field_e8: 9.0,
        };
        assert_eq!(a1.edge_field(11), 9.0);
    }

    #[test]
    fn extract_state_real_produces_seven_element_state() {
        let iter = gap_real::StateIterator {
            leading: Some(edge_basic()),
            trailing: Some(edge_basic()),
            scalar: 0.0,
            flag: 0,
            callback_4: Some(pos_lead),
            callback_5: Some(pos_trail),
            context: 7,
            flag_byte: 0,
            scalar9: 1.0,
        };
        let a = RealStateIterator {
            iter,
            leading_handle: 11,
            trailing_handle: 22,
            behavior: behavior(),
            edge_field_58: 5.0,
            edge_field_e8: 9.0,
        };
        let cb = RealGapCallbacks {
            iter: a.iter,
            leading_edge: Some(edge_basic()),
            trailing_edge: Some(edge_basic()),
            fd20: Some(|_, _, _| 0.0),
            map_lookup: Some(|_, _| None),
            factor_callback: Some(|_, _| 2.0),
        };
        let out = extract_state_real(&a, &cb);
        assert_eq!(out.len(), 7);
    }
}
