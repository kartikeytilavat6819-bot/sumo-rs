//! Real (non-stub) formulas recovered from VISSIM 2027 Simulation.dll:
//! `FUN_1800437e0` (0x1800437e0), `FUN_18003fc60` (0x18003fc60) and
//! `FUN_180043990` (0x180043990). Decompiled C is the source of truth; field
//! meanings are UNPROVEN guesses.
//!
//! Unported callees (`FUN_18003fd20`, `FUN_180077d50`, `FUN_180042530`) are
//! injected as callbacks so the arithmetic stays local and testable.

/// Vehicle-type object. Only its pointer identity is read (map key); no field
/// is dereferenced. UNPROVEN: `handle` stands in for the C++ pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VehicleType {
    pub handle: usize,
}

/// Per-vehicle-class following-behavior override. UNPROVEN: only `+0x18` is read.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VehicleClassFollowingBehavior {
    pub value_18: f64,
}

/// Auxiliary object hung off an edge at `+0x18`; only `+0x40` is read.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EdgeAux {
    pub value_40: f64,
}

/// Edge / link object. Every field below is an offset actually read by the
/// three functions. UNPROVEN meanings throughout.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Edge {
    pub char_5dd: i8,                      // +0x5dd
    pub field_9a8: i8,                     // +0x9a8
    pub value_260: f64,                    // +0x260
    pub type_code: i8,                     // +8
    pub subtype: i8,                       // +9
    pub aux: Option<EdgeAux>,              // +0x18 (null checked)
    pub field_6b8: f64,                    // +0x6b8
    pub flag_6c0: i8,                      // +0x6c0
    pub value_4f8: f64,                    // +0x4f8
    pub value_6a8: f64,                    // +0x6a8
    pub value_48: f64,                     // +0x48
    pub value_188: f64,                    // +0x188
    pub value_10: f64,                     // +0x10
    pub vehicle_type: Option<VehicleType>, // +0x208
    pub byte_74: i8,                       // byte read at edge+0x74 (UNPROVEN)
    pub byte_104: i8,                      // byte read at edge+0x104 (UNPROVEN)
}

/// Driving behavior. `veh_class_overrides` is the UNPROVEN stand-in for
/// `TryGetVehClassFollowingBehaviorForVehicleTypeOrDefault`.
#[derive(Debug, Clone)]
pub struct DrivingBehavior {
    pub value_38: f64,                                     // +0x38
    pub flag_250: i8,                                      // +0x250
    pub value_210: f64,                                    // +0x210
    pub is_standstill_distance_fix_active: bool,           // UNPROVEN method
    pub value_268: f64,                                    // +0x268
    pub value_40: f64,                                     // +0x40
    pub value_48: f64,                                     // +0x48
    pub is_recovery_slow_active: bool,                     // UNPROVEN method
    pub is_enforce_absolute_braking_distance_active: bool, // UNPROVEN method
    pub veh_class_overrides: Vec<(usize, VehicleClassFollowingBehavior)>,
}

impl DrivingBehavior {
    pub fn try_veh_class(&self, vt: &VehicleType) -> Option<VehicleClassFollowingBehavior> {
        self.veh_class_overrides
            .iter()
            .find(|(h, _)| *h == vt.handle)
            .map(|(_, v)| *v)
    }
}

/// State iterator / state struct (param_1 / param_5 in the decompiled code).
#[derive(Clone, Copy)]
pub struct StateIterator {
    pub leading: Option<Edge>,
    pub trailing: Option<Edge>,
    pub scalar: f64,                                 // [2]
    pub flag: i8,                                    // [3]
    pub callback_4: Option<fn(&Edge, usize) -> f64>, // [4]
    pub callback_5: Option<fn(&Edge, usize) -> f64>, // [5]
    pub context: usize,                              // [6]
    pub flag_byte: u8,                               // [8]
    pub scalar9: f64,                                // [9]
}

/// Port of `FUN_1800437e0` (0x1800437e0): standstill / gap distance.
pub fn standstill_gap_distance<F>(
    behavior: &DrivingBehavior,
    edge: &Edge,
    third: Option<&Edge>,
    fd20: F,
) -> f64
where
    F: Fn(&Edge, &Edge, &DrivingBehavior) -> f64,
{
    let mut dvar5: f64;
    let mut skip_clamp = false;

    if edge.char_5dd == 0 || edge.field_9a8 != 0 {
        let cvar1 = behavior.flag_250;
        match third {
            None => {
                let d = if cvar1 == 0 { 0.5 } else { edge.value_260 };
                dvar5 = (behavior.value_38 - 1.0) + d + d;
                if 0.01 < dvar5 {
                    return dvar5;
                } else {
                    return 0.01;
                }
            }
            Some(t) => {
                if ((t.type_code as i32 - 1) as u8) < 6 {
                    let d_init = if cvar1 == 0 { 0.5 } else { edge.value_260 };
                    let mut u7: u32 = 0;
                    let mut u8: u32 = 0x3fe00000;
                    let mut u9 = behavior.value_38.to_bits() as u32;
                    let mut u10 = (behavior.value_38.to_bits() >> 32) as u32;
                    if t.vehicle_type.is_none() {
                        dvar5 = d_init + d_init;
                    } else {
                        if cvar1 != 0 {
                            let bits = edge.value_260.to_bits();
                            u7 = bits as u32;
                            u8 = (bits >> 32) as u32;
                        }
                        if let Some(vt) = &t.vehicle_type {
                            if let Some(p) = behavior.try_veh_class(vt) {
                                let bits = p.value_18.to_bits();
                                u9 = bits as u32;
                                u10 = (bits >> 32) as u32;
                            }
                        }
                        let d2 = f64::from_bits(((u8 as u64) << 32) | u7 as u64);
                        dvar5 = d2 + d2;
                    }
                    let ov = f64::from_bits(((u10 as u64) << 32) | u9 as u64);
                    dvar5 += ov - 1.0;
                } else {
                    if t.type_code == 9 {
                        let b = (t.subtype as i32 + 0xb7) as u8;
                        if b < 0xc && ((0x841u32 >> (b & 0x1f)) & 1) != 0 {
                            dvar5 = 0.01;
                            skip_clamp = true;
                        } else {
                            if behavior.is_standstill_distance_fix_active {
                                dvar5 = behavior.value_210;
                            } else if cvar1 == 0 {
                                dvar5 = 0.5;
                            } else {
                                dvar5 = edge.value_260;
                            }
                        }
                    } else {
                        if behavior.is_standstill_distance_fix_active {
                            dvar5 = behavior.value_210;
                        } else if cvar1 == 0 {
                            dvar5 = 0.5;
                        } else {
                            dvar5 = edge.value_260;
                        }
                    }
                }
            }
        }
        if !skip_clamp {
            if dvar5 <= 0.01 {
                dvar5 = 0.01;
            }
        }
    } else {
        dvar5 = 0.01;
        if third.is_none() {
            return 0.01;
        }
    }

    // LAB_18004395d final subtraction
    if let Some(t) = third {
        if !(t.type_code == 9 && t.subtype == 79) {
            let d6 = fd20(edge, t, behavior);
            dvar5 -= d6;
        }
    }
    dvar5
}

/// Port of `FUN_18003fc60` (0x18003fc60): abs relative distance between two
/// edges minus offsets.
pub fn relative_distance(state: &StateIterator, fallback: f64) -> f64 {
    let trailing = match &state.trailing {
        Some(e) => e,
        None => return fallback,
    };
    let leading = match &state.leading {
        Some(e) => e,
        None => return fallback,
    };

    let dvar3 = (trailing.value_10 - leading.value_10) - state.scalar9;

    if leading.flag_6c0 != 0
        && (((trailing.type_code as i32 - 1) as u8) < 6 || trailing.type_code == 11)
    {
        let dvar5 = trailing.aux.as_ref().map_or(0.0, |a| a.value_40);
        let dvar6 = leading.aux.as_ref().map_or(0.0, |a| a.value_40);
        let mut dvar4 = dvar3.abs();
        if state.flag == 0 {
            dvar4 = dvar4 - (dvar5 - state.scalar);
        }
        if leading.char_5dd != 0 {
            dvar4 = dvar4 - dvar6;
        }
        if 0.0 < dvar4 {
            return (leading.field_6b8 - 1.0) * dvar4 + dvar3.abs();
        }
    }
    dvar3.abs()
}

/// Port of `FUN_180043990` (0x180043990): fills `out[0..4]`
/// (base, gap, factor, total).
pub fn fill_four<F, M>(
    behavior: &DrivingBehavior,
    out: &mut [f64; 4],
    delta: f64,
    gap_value: f64,
    state: &StateIterator,
    map_lookup: M,
    factor_callback: F,
) where
    F: Fn(&DrivingBehavior, &StateIterator) -> f64,
    M: Fn(&DrivingBehavior, &VehicleType) -> Option<(f64, f64)>,
{
    let mut param_4 = gap_value;
    let mut skip_core = false;
    let mut dvar9: f64 = 0.0;

    let trailing_null = state.trailing.is_none();

    let mut a = behavior.value_40;
    let mut b = behavior.value_48;
    let mut c = if behavior.flag_250 == 0 {
        0.5
    } else {
        state.leading.as_ref().map_or(0.0, |e| e.value_260)
    };

    if !trailing_null {
        let t = state.trailing.as_ref().unwrap();
        if t.type_code == 9 && t.subtype == 79 {
            skip_core = true;
            dvar9 = 0.0;
        } else {
            let trailing_aux = t.aux.as_ref().map_or(0.0, |x| x.value_40);
            let leading = state.leading.as_ref().unwrap();
            let leading_aux = leading.aux.as_ref().map_or(0.0, |x| x.value_40);
            if state.flag == 0 {
                param_4 += trailing_aux - state.scalar;
            }
            if leading.char_5dd != 0 {
                param_4 += leading_aux;
            }
            a = behavior.value_40;
            b = behavior.value_48;
            if ((t.type_code as i32 - 1) as u8) < 6 && t.vehicle_type.is_some() {
                let vt = t.vehicle_type.as_ref().unwrap();
                if let Some((o20, o8)) = map_lookup(behavior, vt) {
                    a = o20;
                    b = o8;
                }
            }
            c = if behavior.flag_250 == 0 {
                0.5
            } else {
                leading.value_260
            };
        }
    }

    if !skip_core {
        let leading = state.leading.as_ref().unwrap();
        let trailing = state.trailing.as_ref();
        let pos = if delta <= 0.0 || trailing.is_none() {
            state.callback_4.map_or(0.0, |f| f(leading, state.context))
        } else {
            let t = trailing.unwrap();
            state.callback_5.map_or(0.0, |f| f(t, state.context))
        };
        let mut d = pos.abs();
        if d <= 0.1 {
            d = 0.1;
        }
        if d < 0.0 {
            d = d.sqrt();
        } else {
            d = d.sqrt();
        }
        dvar9 = d * (c * b + a);
    }

    // LAB_180043b4b
    if dvar9 <= 0.0 {
        dvar9 = 0.0;
    }
    let leading = state.leading.as_ref().unwrap();
    if behavior.is_recovery_slow_active
        && (leading.value_4f8 <= leading.value_6a8 && leading.value_6a8 != leading.value_4f8)
    {
        dvar9 *= behavior.value_268;
    }
    let dvar10 = factor_callback(behavior, state);
    dvar9 *= dvar10;

    let mut l8: usize = 0x104;
    if state.flag_byte == 0 {
        l8 = 0x74;
    }
    let edge_byte = if l8 == 0x104 {
        leading.byte_104
    } else {
        leading.byte_74
    };
    let trailing = state.trailing.as_ref();
    if edge_byte != 0 && ((trailing.is_none() || delta < 0.0) && 0.1 < dvar9) {
        dvar9 = 0.1;
    }

    let mut total = dvar9 + param_4;
    let gap = if behavior.is_enforce_absolute_braking_distance_active {
        let mut d9 = (leading.value_48 * 0.5 * leading.value_48) / -leading.value_188 + param_4;
        if d9 <= total {
            d9 = total;
        }
        total = d9;
        total - param_4
    } else {
        dvar9
    };

    out[0] = param_4;
    out[1] = gap;
    out[2] = dvar10;
    out[3] = total;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn behavior(flag: i8) -> DrivingBehavior {
        DrivingBehavior {
            value_38: 2.0,
            flag_250: flag,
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

    fn edge_basic() -> Edge {
        Edge {
            char_5dd: 0,
            field_9a8: 0,
            value_260: 0.5,
            type_code: 2,
            subtype: 0,
            aux: Some(EdgeAux { value_40: 3.0 }),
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

    #[test]
    fn standstill_outer_none_branch() {
        let b = behavior(1);
        let e = edge_basic();
        let r = standstill_gap_distance(&b, &e, None, |_, _, _| 0.0);
        // (2-1)+0.5+0.5 = 2.0
        assert_eq!(r, 2.0);
    }

    #[test]
    fn standstill_type_branch_no_vehicle_type() {
        let b = behavior(0);
        let e = edge_basic();
        let third = Edge {
            type_code: 2,
            vehicle_type: None,
            ..edge_basic()
        };
        let r = standstill_gap_distance(&b, &e, Some(&third), |_, _, _| 0.0);
        // d_init=0.5 doubled=1.0; + (2-1)=2.0
        assert_eq!(r, 2.0);
    }

    #[test]
    fn standstill_type_branch_with_override() {
        let mut b = behavior(0);
        b.veh_class_overrides = vec![(7, VehicleClassFollowingBehavior { value_18: 3.0 })];
        let e = edge_basic();
        let third = Edge {
            type_code: 2,
            vehicle_type: Some(VehicleType { handle: 7 }),
            ..edge_basic()
        };
        let r = standstill_gap_distance(&b, &e, Some(&third), |_, _, _| 0.0);
        // 2*0.5=1.0 + (3-1)=3.0
        assert_eq!(r, 3.0);
    }

    #[test]
    fn standstill_bit_table_branch() {
        let b = behavior(0);
        let e = edge_basic();
        let third = Edge {
            type_code: 9,
            subtype: 73, // 'I'
            vehicle_type: None,
            ..edge_basic()
        };
        let r = standstill_gap_distance(&b, &e, Some(&third), |_, _, _| 5.0);
        // 0.01 - 5.0
        assert_eq!(r, -4.99);
    }

    #[test]
    fn standstill_bit_table_o_skips_subtraction() {
        let b = behavior(0);
        let e = edge_basic();
        let third = Edge {
            type_code: 9,
            subtype: 79, // 'O'
            vehicle_type: None,
            ..edge_basic()
        };
        let r = standstill_gap_distance(&b, &e, Some(&third), |_, _, _| 5.0);
        assert_eq!(r, 0.01);
    }

    #[test]
    fn standstill_fix_active_branch() {
        let mut b = behavior(1);
        b.is_standstill_distance_fix_active = true;
        let e = edge_basic();
        let third = Edge {
            type_code: 10,
            vehicle_type: None,
            ..edge_basic()
        };
        let r = standstill_gap_distance(&b, &e, Some(&third), |_, _, _| 0.0);
        assert_eq!(r, 5.0);
    }

    #[test]
    fn standstill_outer_false_branch() {
        let b = behavior(0);
        let mut e = edge_basic();
        e.char_5dd = 1;
        e.field_9a8 = 0;
        let third = Edge {
            type_code: 9,
            subtype: 73,
            vehicle_type: None,
            ..edge_basic()
        };
        let r = standstill_gap_distance(&b, &e, Some(&third), |_, _, _| 0.0);
        assert_eq!(r, 0.01);
    }

    #[test]
    fn relative_distance_fallback_when_no_trailing() {
        let mut s = StateIterator {
            leading: Some(edge_basic()),
            trailing: None,
            scalar: 0.0,
            flag: 0,
            callback_4: None,
            callback_5: None,
            context: 0,
            flag_byte: 0,
            scalar9: 0.0,
        };
        let r = relative_distance(&s, 42.0);
        assert_eq!(r, 42.0);
        // avoid unused warning
        let _ = &mut s;
    }

    #[test]
    fn relative_distance_adjusted_branch() {
        let leading = Edge {
            flag_6c0: 1,
            char_5dd: 1,
            field_6b8: 2.0,
            value_10: 4.0,
            aux: Some(EdgeAux { value_40: 3.0 }),
            ..edge_basic()
        };
        let trailing = Edge {
            type_code: 2,
            value_10: 10.0,
            aux: Some(EdgeAux { value_40: 2.0 }),
            ..edge_basic()
        };
        let s = StateIterator {
            leading: Some(leading),
            trailing: Some(trailing),
            scalar: 0.5,
            flag: 0,
            callback_4: None,
            callback_5: None,
            context: 0,
            flag_byte: 0,
            scalar9: 1.0,
        };
        // dvar3 = (10-4)-1 = 5
        // dvar4 = 5 - (2-0.5) - 3 = 0.5? wait 5-1.5-3=0.5
        // (2-1)*0.5 + 5 = 5.5? Actually (field_6b8-1)=1, *0.5=0.5, +5=5.5
        let r = relative_distance(&s, 0.0);
        assert!((r - 5.5).abs() < 1e-12);
    }

    #[test]
    fn relative_distance_disallowed_type_returns_abs() {
        let leading = Edge {
            flag_6c0: 1,
            char_5dd: 0,
            field_6b8: 2.0,
            value_10: 4.0,
            aux: None,
            ..edge_basic()
        };
        let trailing = Edge {
            type_code: 10,
            value_10: 10.0,
            aux: None,
            ..edge_basic()
        };
        let s = StateIterator {
            leading: Some(leading),
            trailing: Some(trailing),
            scalar: 0.0,
            flag: 1,
            callback_4: None,
            callback_5: None,
            context: 0,
            flag_byte: 0,
            scalar9: 1.0,
        };
        let r = relative_distance(&s, 0.0);
        assert_eq!(r, 5.0);
    }

    fn pos_fn(e: &Edge, _ctx: usize) -> f64 {
        if e.value_10 == 4.0 { 10.0 } else { 4.0 }
    }

    #[test]
    fn fill_four_o_branch() {
        let b = behavior(0);
        let leading = edge_basic();
        let trailing = Edge {
            type_code: 9,
            subtype: 79,
            ..edge_basic()
        };
        let s = StateIterator {
            leading: Some(leading),
            trailing: Some(trailing),
            scalar: 0.0,
            flag: 0,
            callback_4: Some(pos_fn),
            callback_5: Some(pos_fn),
            context: 0,
            flag_byte: 0,
            scalar9: 0.0,
        };
        let mut out = [0.0; 4];
        fill_four(&b, &mut out, -1.0, 7.0, &s, |_, _| None, |_, _| 2.0);
        assert_eq!(out[0], 7.0);
        assert_eq!(out[1], 0.0);
        assert_eq!(out[2], 2.0);
        assert_eq!(out[3], 7.0);
    }

    #[test]
    fn fill_four_enforce_branch() {
        let mut b = behavior(1);
        b.is_enforce_absolute_braking_distance_active = true;
        b.value_40 = 0.0;
        b.value_48 = 0.0;
        let leading = Edge {
            value_260: 0.0,
            value_48: 10.0,
            value_188: -5.0,
            byte_74: 0,
            ..edge_basic()
        };
        let trailing = Edge {
            type_code: 10,
            vehicle_type: None,
            ..edge_basic()
        };
        let s = StateIterator {
            leading: Some(leading),
            trailing: Some(trailing),
            scalar: 0.0,
            flag: 0,
            callback_4: Some(|_, _| 0.0),
            callback_5: Some(|_, _| 0.0),
            context: 0,
            flag_byte: 1,
            scalar9: 0.0,
        };
        let mut out = [0.0; 4];
        fill_four(&b, &mut out, 1.0, 3.0, &s, |_, _| None, |_, _| 4.0);
        // part_4 picks up trailing aux 3.0 => 6.0.
        // braking: (10*0.5*10)/5 + 6 = 16, so gap = 10.
        assert_eq!(out[0], 6.0);
        assert_eq!(out[1], 10.0);
        assert_eq!(out[2], 4.0);
        assert_eq!(out[3], 16.0);
    }
}
