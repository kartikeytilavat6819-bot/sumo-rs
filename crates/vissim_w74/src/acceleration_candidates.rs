//! Port of VISSIM 2027 Simulation.dll acceleration-candidate routine
//! (decompiled, not original source). Recovered from 0x1800445b0.

/// Inputs for 0x1800445b0.
///
/// Offsets in the original binary: state = param_4 (6 doubles);
/// subject_speed = param_2+0xd8; subject_min_accel = param_2+0x180;
/// direction_flag = param_2+0x5dd; other_speed = param_3+0xd8;
/// other_type_byte = param_3+8; callback_result = result of (*param_6)().
#[derive(Debug, Clone, Copy)]
pub struct AccelerationCandidateInputs {
    pub state: [f64; 6],
    pub subject_speed: f64,
    pub subject_min_accel: f64,
    pub direction_flag: i8,
    /// Offset +0xd8 on the other vehicle.
    pub other_speed: f64,
    /// Offset +0xe0 on the other vehicle.
    pub other_e0: f64,
    pub other_type_byte: u8,
    pub callback_result: f64,
}

/// One 32-byte record copied out of the local block (offset 0 within record).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct CandidateRecord {
    pub field0: f64, // local_1b0
    pub field1: f64, // local_1a8
    pub field2: f64, // local_1a0
    pub field3: i32, // local_198
    pub _pad: i32,
}

/// Logical result values written by `param_1`.
///
/// The original writes these into a packed byte buffer. This struct keeps the
/// values in normal aligned fields; the byte layout is intentionally not
/// reproduced because the packed VISSIM offsets are unaligned.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct AccelerationCandidateResult {
    pub first_ptr: usize,
    pub c_var: i8,
    pub field_1ff: u32,
    pub field_1fb: u16,
    pub field_1f9: u8,
    pub records: [CandidateRecord; 2],
    pub count: usize,
    pub d_accel: f64,
}

fn clamp_d_var15(state: &[f64; 6]) -> f64 {
    let mut d_var15 = state[0] - state[5];
    let mut d_var18 = 1.0_f64;
    if 1.0 <= d_var15 {
        d_var18 = d_var15;
    }
    d_var15 = state[0] - state[2];
    if d_var18 <= d_var15 {
        d_var15 = d_var18;
    }
    d_var15
}

fn clamp_accel(subject_min_accel: f64, d_var18: f64) -> f64 {
    if subject_min_accel <= d_var18 {
        d_var18
    } else {
        subject_min_accel
    }
}

fn fun_1801d8fe0(direction_flag: i8, other_type: u8, other_speed: f64, other_e0: f64) -> i8 {
    let b = other_type;
    let (d4, goto) = if b == 5 {
        (0.1_f64, true)
    } else {
        let cond = b.wrapping_sub(1) < 4 || b == 6;
        (1.0_f64, cond)
    };
    let mut d3 = if goto { other_speed } else { 0.0_f64 };
    if direction_flag == 0 {
        if d3 >= 0.0 {
            let d3v = if b.wrapping_sub(1) < 6 {
                other_speed
            } else {
                0.0
            };
            let cond2 = (d4 <= d3v) || (b.wrapping_sub(1) < 6 && 0.0 < other_e0);
            if cond2 {
                return 0;
            }
        }
    } else if d3 < 0.0 {
        let d3v = if b.wrapping_sub(1) < 6 {
            other_speed.abs()
        } else {
            0.0
        };
        let cond2 = (d4 <= d3v) || (b.wrapping_sub(1) < 6 && other_e0 < 0.0);
        if cond2 {
            return 0;
        }
    }
    let _ = d3;
    1
}

pub fn acceleration_candidates(inp: &AccelerationCandidateInputs) -> AccelerationCandidateResult {
    let state = &inp.state;

    let d_var15 = clamp_d_var15(state);

    let d_var18_state1 = state[1];
    let cb = inp.callback_result;
    let d_var16 = -(d_var18_state1 * d_var18_state1) / (d_var15 + d_var15) + cb;
    let mut d_var18 = 0.0_f64;
    if d_var16 <= 0.0 {
        d_var18 = d_var16;
    }
    let d_accel = clamp_accel(inp.subject_min_accel, d_var18);

    let subject_speed = inp.subject_speed;
    let other_speed = inp.other_speed;
    let other_type = inp.other_type_byte;
    let direction_flag = inp.direction_flag;

    let mut local_1b0: f64 = 0.0;
    let mut local_1a8: f64 = 0.0;
    let mut local_1a0: f64 = 0.0;
    let mut local_198: i32 = 0;
    let mut local_190: f64 = 0.0;
    let mut local_188: f64 = 0.0;
    let mut local_180: f64 = 0.0;
    let mut local_178: i32 = 0;
    let mut l_var14: usize = 0;

    let mut local_218: usize = 0;
    let mut local_210: usize = 0;
    let mut local_1ff: u32 = 0;
    let mut local_1fb: u16 = 0;
    let mut local_1f9: u8 = 0;

    if d_accel >= 0.0 {
        if d_accel == 0.0 {
            if other_type.wrapping_sub(1) < 6 {
                local_1a8 = other_speed.abs();
            } else {
                local_1a8 = 0.0;
            }
            local_1b0 = 0.0;
            local_1a8 = local_1a8.abs();
            local_1a0 = f64::from_bits(0xbff0000000000000);
            local_198 = 0;
            l_var14 = 1;
        } else {
            local_1b0 = 0.0;
            local_1a8 = subject_speed.abs();
            local_1a0 = -1.0;
            local_198 = 0;
            l_var14 = 1;
            // shortcut: CNetwork/CLinkBase attribute-message path not ported, no-op until those types exist
            local_218 = 0;
            local_210 = 0;
        }
    } else {
        let b_var7 = other_type.wrapping_sub(1);
        if direction_flag == 0 {
            if b_var7 < 6 {
                local_1a8 = other_speed;
            } else {
                local_1a8 = 0.0;
            }
        } else if b_var7 < 6 {
            local_1a8 = -other_speed;
        } else {
            local_1a8 = -0.0;
        }
        if local_1a8 <= 0.0 {
            local_1a8 = 0.0;
        }
        let param_6_val = (local_1a8 - subject_speed.abs()) / d_accel;
        local_1a8 = local_1a8.abs();
        local_1b0 = d_accel;
        local_1a0 = if param_6_val <= 0.0 { 0.0 } else { param_6_val };
        local_198 = 1;
        local_190 = 0.0;
        local_180 = -1.0;
        local_178 = 0;
        l_var14 = 2;
        local_188 = local_1a8;
    }

    let c_var = fun_1801d8fe0(direction_flag, other_type, other_speed, inp.other_e0);

    let pu_var17: usize = if c_var == 0 {
        local_1ff = ((local_210 >> 8) & 0xffffffff) as u32;
        local_1fb = ((local_210 >> 40) & 0xffff) as u16;
        local_1f9 = ((local_210 >> 56) & 0xff) as u8;
        local_218
    } else {
        state[2].to_bits() as usize
    };

    let mut res = AccelerationCandidateResult::default();
    res.first_ptr = pu_var17;
    res.c_var = c_var;
    res.field_1ff = local_1ff;
    res.field_1fb = local_1fb;
    res.field_1f9 = local_1f9;
    res.records[0] = CandidateRecord {
        field0: local_1b0,
        field1: local_1a8,
        field2: local_1a0,
        field3: local_198,
        _pad: 0,
    };
    if l_var14 >= 2 {
        res.records[1] = CandidateRecord {
            field0: local_190,
            field1: local_188,
            field2: local_180,
            field3: local_178,
            _pad: 0,
        };
    }
    res.count = l_var14;
    res.d_accel = d_accel;
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_d_var15_case() {
        // state[0]-state[5]=10 (>1) => d18=10; state[0]-state[2]=2 => min=2
        let state = [10.0, 0.0, 8.0, 0.0, 0.0, 0.0];
        assert!((clamp_d_var15(&state) - 2.0).abs() < 1e-12);
        // state[0]-state[5]=0.5 (<1) => d18=1; state[0]-state[2]=3 => min=1
        let state = [3.0, 0.0, 0.0, 0.0, 0.0, 2.5];
        assert!((clamp_d_var15(&state) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn acceleration_clamp_case() {
        assert!((clamp_accel(-2.0, -1.0) + 1.0).abs() < 1e-12);
        assert!((clamp_accel(-0.5, -1.0) + 0.5).abs() < 1e-12);
    }

    #[test]
    fn zero_speed_branch_output() {
        let inp = AccelerationCandidateInputs {
            state: [10.0, 2.0, 8.0, 0.0, 0.0, 0.0],
            subject_speed: 4.0,
            subject_min_accel: 0.0,
            direction_flag: 0,
            other_speed: -3.0,
            other_e0: 0.0,
            other_type_byte: 2,
            callback_result: 0.0,
        };
        // d_var16 = -(4)/4 +0 = -1; d_var18=-1; d_accel=max(0,-1)=0
        let r = acceleration_candidates(&inp);
        assert_eq!(r.count, 1);
        assert!((r.d_accel - 0.0).abs() < 1e-12);
        assert!((r.records[0].field0 - 0.0).abs() < 1e-12);
        assert!((r.records[0].field1 - 3.0).abs() < 1e-12); // abs(other_speed)
        assert!((r.records[0].field2 + 1.0).abs() < 1e-12);
        assert_eq!(r.records[0].field3, 0);
    }

    #[test]
    fn nonzero_arithmetic_branch() {
        let inp = AccelerationCandidateInputs {
            state: [10.0, 2.0, 8.0, 0.0, 0.0, 0.0],
            subject_speed: 4.0,
            subject_min_accel: -5.0,
            direction_flag: 0,
            other_speed: 3.0,
            other_e0: 0.0,
            other_type_byte: 2,
            callback_result: 0.0,
        };
        let r = acceleration_candidates(&inp);
        assert_eq!(r.count, 2);
        assert!((r.d_accel + 1.0).abs() < 1e-12);
        assert!((r.records[0].field0 + 1.0).abs() < 1e-12);
        assert!((r.records[0].field1 - 3.0).abs() < 1e-12);
        assert!((r.records[0].field2 - 1.0).abs() < 1e-12);
        assert_eq!(r.records[0].field3, 1);
        assert!((r.records[1].field0 - 0.0).abs() < 1e-12);
        assert!((r.records[1].field1 - 3.0).abs() < 1e-12);
        assert!((r.records[1].field2 + 1.0).abs() < 1e-12);
        assert_eq!(r.records[1].field3, 0);
    }
}
