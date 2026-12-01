//! Port of VISSIM 2027 Simulation.dll `FUN_180043d80` (W74 comfort-gap builder)
//! and its callee `FUN_1801d79d0` (cached speed / gradient).
//!
//! UNPROVEN field meanings are marked per field below (Ghidra decompiler output).

/// Cached-speed/gradient inputs consumed by `FUN_1801d79d0`.
/// UNPROVEN: gradient resolution and distribution X are unported lookups;
/// this record carries the exact values the decompiled code consumes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CachedSpeedInputs {
    /// Resolved gradient (link gradient or `subject + 0x1f0` override).
    pub gradient: f64,
    /// First cached distribution Y (`dVar4`).
    pub first_distribution_y: f64,
    /// Second cached distribution Y before subtraction (`dVar3`).
    pub second_distribution_y: f64,
}

/// Port of `FUN_1801d79d0` arithmetic: returns `(local_208, local_200)`.
pub fn resolve_cached_speed(inp: CachedSpeedInputs) -> (f64, f64) {
    (
        inp.first_distribution_y,
        inp.second_distribution_y - inp.gradient * 10.0,
    )
}

/// Subject vehicle / link fields read by `FUN_180043d80`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SubjectVehicle {
    /// Offset +0x08. UNPROVEN meaning (compared to 4).
    pub type_code_at_0x08: i8,
    /// Offset +0x40. UNPROVEN.
    pub field_0x40: f64,
    /// Offset +0xd8. UNPROVEN (route coord).
    pub field_0xd8: f64,
    /// Offset +0xe0. UNPROVEN.
    pub field_0xe0: f64,
    /// Offset +0xe8. UNPROVEN.
    pub field_0xe8: f64,
    /// Offset +0x190. UNPROVEN (dVar1).
    pub field_0x190: f64,
    /// Offset +0x268. UNPROVEN.
    pub field_0x268: f64,
    /// Offset +0x4f8. UNPROVEN.
    pub field_0x4f8: f64,
    /// Offset +0x5dd. UNPROVEN (direction flag).
    pub flag_0x5dd: i8,
    /// Offset +0x6a8. UNPROVEN.
    pub field_0x6a8: f64,
}

/// Other vehicle fields read by `FUN_180043d80` (nullable in C).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OtherVehicle {
    /// Offset +0x08. UNPROVEN.
    pub type_code_at_0x08: i8,
    /// Offset +0xd8. UNPROVEN.
    pub field_0xd8: f64,
    /// Offset +0xe0. UNPROVEN.
    pub field_0xe0: f64,
    /// Offset +0x18 (nullable) pointer. UNPROVEN.
    pub field_0x18_ptr: usize,
    /// Value at `*(ptr + 0x40)` when ptr non-null. UNPROVEN.
    pub field_0x18_plus_0x40: f64,
    /// Offset +0x5dd. UNPROVEN.
    pub flag_0x5dd: i8,
    /// Offset +0x208 (map/vehicle-type ptr). UNPROVEN.
    pub field_0x208: usize,
}

/// Behavior fields read by `FUN_180043d80`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Behavior {
    /// Offset +0x250. UNPROVEN (selects 0.5 vs subject +0x268).
    pub flag_0x250: bool,
    /// Offset +0x260. UNPROVEN (recovery scaling).
    pub field_0x260: f64,
    /// Offset +0x298. UNPROVEN (map factor default).
    pub field_0x298: f64,
    /// `CDrivingBehavior::IsRecoverySlowActive`. UNPROVEN.
    pub recovery_slow_active: bool,
}

/// State array (`param_5`), indices 0..6; index 4 and 6? 6 is used. UNPROVEN meanings.
pub type StateArray = [f64; 7];

/// Record layout: 32 bytes (stride `local_f8 << 5`).
/// UNPROVEN exact field meanings; v3 is the i32 stored by the decompiled code.
#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(C)]
pub struct ComfortGapRecord {
    pub v0: f64,
    pub v1: f64,
    pub v2: f64,
    pub v3: i32,
    pub _pad: i32,
}

/// Result layout: 8 records (256 bytes) + count @0x100 + trailing @0x108.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ComfortGapOutput {
    pub records: [ComfortGapRecord; 8],
    pub record_count: i64,
    pub trailing: f64,
}

/// Inputs for `FUN_180043d80`. Unported lookups are carried as exact consumed values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ComfortGapInputs {
    pub behavior: Behavior,
    pub cached_local_208: f64,
    pub cached_local_200: f64,
    pub subject: SubjectVehicle,
    pub other: Option<OtherVehicle>,
    pub state: StateArray,
    pub param6_0: f64,
    pub param6_1: f64,
    pub zs: f64,
    /// Whether the map lookup found a node.
    pub map_found: bool,
    /// `map_node + 0x40` when found.
    pub map_node_0x40: f64,
}

fn zero_record() -> ComfortGapRecord {
    ComfortGapRecord {
        v0: 0.0,
        v1: 0.0,
        v2: 0.0,
        v3: 0,
        _pad: 0,
    }
}

/// Port of `FUN_180043d80`.
pub fn build_comfort_gap<F>(inputs: &ComfortGapInputs, trajectory: Option<F>) -> ComfortGapOutput
where
    F: FnOnce(&mut [ComfortGapRecord; 2]),
{
    // dVar13 = min(1.4 - behavior*0.75, abs(subject+0xd8)*0.5)
    let behavior_value = if inputs.behavior.flag_0x250 {
        inputs.subject.field_0x268
    } else {
        0.5
    };
    let d_var12_init = 1.4 - behavior_value * 0.75;
    let mut d_var13 = inputs.subject.field_0xd8.abs() * 0.5;
    if d_var12_init <= d_var13 {
        d_var13 = d_var12_init;
    }

    let local_208_init = inputs.cached_local_208;
    let local_200_init = inputs.cached_local_200;
    let mut local_208 = local_208_init;
    let mut local_200 = local_200_init;

    let mut b_var5 = false;
    let mut d_var12_state = inputs.state[6];

    let d_var3 = if local_208_init <= local_200_init {
        local_208_init
    } else {
        local_200_init
    };
    let d_var1_init = inputs.subject.field_0x190;
    let mut d_var4 = d_var3;
    let mut d_var1 = d_var1_init;

    // A branch
    if d_var12_state < -d_var13 {
        let state5 = inputs.state[5];
        let state0 = inputs.state[0];
        let mut d_var13_inner = state5;
        let mut d_var12_inner = state0;
        if d_var13_inner <= d_var12_inner {
            b_var5 = false;
            if d_var13_inner * 1.1 <= d_var12_inner {
                d_var13_inner = d_var3;
                d_var4 = d_var3;
                if let Some(o) = inputs.other {
                    let type_code = o.type_code_at_0x08 as u8;
                    if (type_code.wrapping_sub(1) < 6) && o.flag_0x5dd == 0 && 0.0 < o.field_0xe0 {
                        let factor = if inputs.map_found {
                            inputs.map_node_0x40
                        } else {
                            inputs.behavior.field_0x298
                        };
                        d_var13_inner = d_var3;
                        d_var4 = d_var3;
                        if 1.0 <= factor && factor != 1.0 {
                            local_208 = local_208 * factor;
                            d_var13_inner = local_200;
                            d_var4 = local_200;
                            if local_208 <= local_200 {
                                d_var13_inner = local_208;
                                d_var4 = local_208;
                            }
                        }
                    }
                }
            }
        } else {
            d_var13_inner = ((d_var12_inner - d_var13_inner) * d_var3) / (d_var13_inner * 0.1);
        }
        d_var13 = d_var13_inner;
        let neg = -inputs.state[6] / inputs.zs;
        let mut d_var12_after = neg;
        if d_var13 <= neg {
            d_var12_after = d_var13;
        }
        d_var12_state = d_var12_after;
    } else {
        let subject = &inputs.subject;
        if subject.type_code_at_0x08 != 4 && subject.flag_0x5dd == 0 {
            if d_var12_state < 0.4 - d_var13 {
                d_var12_state = inputs.param6_0;
            } else if d_var12_state < d_var13 - 0.4 {
                let tmp = subject.field_0xe0 + 0.001;
                if tmp <= 0.0 {
                    if tmp == 0.0 {
                        d_var12_state = inputs.param6_0 * 0.0;
                    } else {
                        d_var12_state = inputs.param6_0 * -1.0;
                    }
                } else {
                    d_var12_state = inputs.param6_0 * 1.0;
                }
            } else {
                let u_var = if d_var13 <= d_var12_state {
                    inputs.param6_1
                } else {
                    inputs.param6_0
                };
                d_var12_state = -u_var;
            }
        } else {
            d_var12_state = -d_var12_state;
        }
    }

    // recovery scaling
    let recovery_slow = inputs.behavior.recovery_slow_active;
    if recovery_slow
        && inputs.subject.field_0x4f8 <= inputs.subject.field_0x6a8
        && inputs.subject.field_0x6a8 != inputs.subject.field_0x4f8
    {
        d_var12_state *= inputs.behavior.field_0x260;
    }
    if d_var12_state <= d_var4 {
        d_var4 = d_var12_state;
    }
    if d_var1 <= d_var4 {
        d_var1 = d_var4;
    }

    // count branch
    let mut local_f8: i64 = 0;
    let mut rec0 = zero_record();
    let mut rec1 = zero_record();

    if inputs.param6_0 < d_var1.abs() {
        local_f8 = 2;
        let local_1f0 = inputs.subject.field_0xe8.abs();
        let ratio = (inputs.subject.field_0xe8 - inputs.subject.field_0xd8) / d_var1;
        let mut local_1e8 = ratio;
        if ratio <= 0.0 {
            local_1e8 = 0.0;
        }
        let local_1f8 = d_var1;
        rec0 = ComfortGapRecord {
            v0: local_1f8,
            v1: local_1f0,
            v2: local_1e8,
            v3: 1,
            _pad: 0,
        };
        rec1 = ComfortGapRecord {
            v0: 0.0,
            v1: local_1f0,
            v2: -1.0,
            v3: 0,
            _pad: 0,
        };
        // trajectory branch
        if let Some(o) = inputs.other {
            let type_code = o.type_code_at_0x08 as u8;
            let outer_cond =
                (type_code.wrapping_sub(1) > 5) || (o.field_0xd8 <= 2.0 && o.field_0xd8 != 2.0);
            if outer_cond {
                let d_var13_traj = if o.field_0x18_ptr == 0 {
                    0.0
                } else {
                    o.field_0x18_plus_0x40
                };
                let state0 = inputs.state[0];
                if (state0 - d_var13_traj) - inputs.subject.field_0x40 < 20.0 {
                    let d_var13_traj2 = if o.field_0x18_ptr == 0 {
                        0.0
                    } else {
                        o.field_0x18_plus_0x40
                    };
                    let mut d_var12_traj = inputs.state[2];
                    if d_var13_traj2 <= inputs.state[2] {
                        d_var12_traj = d_var13_traj2;
                    }
                    if 0.0 < inputs.state[0] - d_var12_traj {
                        if let Some(f) = trajectory {
                            let mut arr = [rec0, rec1];
                            f(&mut arr);
                            rec0 = arr[0];
                            rec1 = arr[1];
                        } else {
                            // shortcut: trajectory mutation (FUN_1800c6030) unported; skipped
                        }
                    }
                }
            }
        }
    } else {
        local_f8 = 1;
        let local_1f0 = if b_var5 {
            inputs.subject.field_0xd8
        } else {
            inputs.subject.field_0xe8
        }
        .abs();
        rec0 = ComfortGapRecord {
            v0: 0.0,
            v1: local_1f0,
            v2: -1.0,
            v3: 0,
            _pad: 0,
        };
    }

    let mut records = [zero_record(); 8];
    records[0] = rec0;
    if local_f8 >= 2 {
        records[1] = rec1;
    }

    ComfortGapOutput {
        records,
        record_count: local_f8,
        trailing: d_var1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_inputs() -> ComfortGapInputs {
        ComfortGapInputs {
            behavior: Behavior {
                flag_0x250: false,
                field_0x260: 1.0,
                field_0x298: 1.0,
                recovery_slow_active: false,
            },
            cached_local_208: 10.0,
            cached_local_200: 10.0,
            subject: SubjectVehicle {
                type_code_at_0x08: 0,
                field_0x40: 0.0,
                field_0xd8: 10.0,
                field_0xe0: 0.0,
                field_0xe8: 5.0,
                field_0x190: -100.0,
                field_0x268: 0.0,
                field_0x4f8: 0.0,
                flag_0x5dd: 0,
                field_0x6a8: 1.0,
            },
            other: None,
            state: [1.0, 0.0, 0.2, 1.0, 0.0, 5.0, -2.0],
            param6_0: 0.0,
            param6_1: 0.0,
            zs: 1.0,
            map_found: false,
            map_node_0x40: 0.0,
        }
    }

    #[test]
    fn cached_speed_resolve() {
        let (a, b) = resolve_cached_speed(CachedSpeedInputs {
            gradient: 2.0,
            first_distribution_y: 3.0,
            second_distribution_y: 5.0,
        });
        assert_eq!(a, 3.0);
        assert_eq!(b, 5.0 - 2.0 * 10.0);
    }

    #[test]
    fn interpolation_branch_sets_trailing() {
        let inputs = base_inputs();
        let out = build_comfort_gap(&inputs, None::<fn(&mut [ComfortGapRecord; 2])>);
        // state5=5 > state0=1 => interpolation
        assert_eq!(out.record_count, 2);
        assert!((out.trailing + 80.0).abs() < 1e-9);
        assert_eq!(out.records[0].v3, 1);
    }

    #[test]
    fn count_one_when_param6_large() {
        let mut inputs = base_inputs();
        inputs.param6_0 = 1000.0;
        let out = build_comfort_gap(&inputs, None::<fn(&mut [ComfortGapRecord; 2])>);
        assert_eq!(out.record_count, 1);
    }

    #[test]
    fn a_else_second_condition_branch() {
        let mut inputs = base_inputs();
        // state6 >= -threshold: set state6=0
        inputs.state[6] = 0.0;
        // subject type !=4, flag clear (already)
        // first cond: 0 < 0.4 - 1.025? false; second: 0 < 1.025-0.4 true
        inputs.subject.field_0xe0 = 0.0; // tmp=0.001>0 => *1.0
        let out = build_comfort_gap(&inputs, None::<fn(&mut [ComfortGapRecord; 2])>);
        // d_var12_state = param6_0*1.0 = 0.0; recovery false; d_var4=min(10,0)=0; d_var1=max(-100,0)=0
        assert!((out.trailing - 0.0).abs() < 1e-9);
    }

    #[test]
    fn a_else_first_condition_branch() {
        let mut inputs = base_inputs();
        inputs.state[6] = -0.9; // >= -1.025? -0.9 >= -1.025 yes
        // first cond: -0.9 < 0.4 - 1.025 = -0.625 true
        inputs.param6_0 = 7.5;
        let out = build_comfort_gap(&inputs, None::<fn(&mut [ComfortGapRecord; 2])>);
        // d_var12_state=7.5; d_var4=min(10,7.5)=7.5; d_var1=max(-100,7.5)=7.5
        assert!((out.trailing - 7.5).abs() < 1e-9);
    }

    #[test]
    fn subject_type_four_negates_state6() {
        let mut inputs = base_inputs();
        inputs.state[6] = 0.5;
        inputs.subject.type_code_at_0x08 = 4;
        let out = build_comfort_gap(&inputs, None::<fn(&mut [ComfortGapRecord; 2])>);
        // d_var12_state = -0.5
        assert!(out.trailing <= 0.0);
    }

    #[test]
    fn behavior_flag_selects_subject_268() {
        let mut inputs = base_inputs();
        inputs.behavior.flag_0x250 = true;
        inputs.subject.field_0x268 = 0.2;
        inputs.state[6] = 0.0;
        inputs.subject.type_code_at_0x08 = 4; // negate branch
        let out = build_comfort_gap(&inputs, None::<fn(&mut [ComfortGapRecord; 2])>);
        // threshold = min(abs(10)*0.5=5, 1.4 - 0.2*0.75=1.25) = 1.25; state6 0>=-1.25
        // type 4 => -0.0 = -0.0? state6=0 => -0
        assert!((out.trailing - -0.0).abs() < 1e-12 || out.trailing == 0.0);
    }
}
