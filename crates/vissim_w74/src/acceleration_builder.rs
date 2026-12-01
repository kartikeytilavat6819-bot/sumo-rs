//! Port of VISSIM 2027 Simulation.dll W74 vtable slot 14 (0x1800442a0).
//!
//! This is the acceleration/result builder. It needs the global `ZS` and the
//! recovery/permission flag from `FUN_1801d8fe0`; both are supplied by the
//! caller here.

/// Subject vehicle fields read by slot 14.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SubjectVehicle {
    /// Offset +0xd8. Zero selects the zero-result branch.
    pub route_coord: f64,
    /// Offset +0x180, lower clamp for candidate acceleration.
    pub min_acceleration: f64,
    /// Offset +0x5dd, direction flag.
    pub direction_flag: i8,
}

/// Other vehicle fields read by slot 14.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OtherVehicle {
    /// Offset +0x08, vehicle type code.
    pub vehicle_type: i8,
    /// Offset +0xd8.
    pub route_coord: f64,
    /// Offset +0xe0.
    pub speed: f64,
}

/// Result buffer written by slot 14.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slot14Result {
    /// Offset +0x00.
    pub field0: f64,
    /// Offset +0x08: recovery/permission flag.
    pub flag: i8,
    /// Offsets +0x09..+0x0f. The original copies uninitialized stack bytes here;
    /// they are not reproducible, so this port leaves them zero.
    pub reserved: [u8; 7],
    /// Offsets +0x10..+0x4f. Only `record_count` entries are valid.
    pub record: [f64; 8],
    /// Record count: 1 or 2.
    pub record_count: u64,
    /// Offset +0x118: candidate acceleration.
    pub acceleration: f64,
}

fn zero_record() -> [f64; 8] {
    let mut record = [0.0; 8];
    record[3] = f64::from_bits(1);
    record
}

fn two_record(acceleration: f64, absolute_gap: f64, time: f64) -> [f64; 8] {
    let mut record = [0.0; 8];
    record[0] = acceleration;
    record[1] = absolute_gap;
    record[2] = time;
    record[3] = f64::from_bits(1);
    record[4] = 0.0;
    record[5] = absolute_gap;
    record[6] = -1.0;
    record[7] = 0.0;
    record
}

/// Translate `FUN_1800442a0`.
///
/// `recovery_flag` is the return of `FUN_1801d8fe0(direction_flag, other)`.
/// `zs` is the global `*ZS`.
pub fn build_acceleration(
    subject: SubjectVehicle,
    other: OtherVehicle,
    state: &[f64; 6],
    zs: f64,
    recovery_flag: bool,
) -> Slot14Result {
    let d_var1 = subject.route_coord;

    if d_var1 == 0.0 {
        return Slot14Result {
            // The decompiled zero branch never writes *param_2; use 0.0
            // rather than copying an uninitialized slot.
            field0: 0.0,
            flag: 0,
            reserved: [0; 7],
            record: zero_record(),
            record_count: 1,
            acceleration: 0.0,
        };
    }

    let d_var9 = state[2];
    let mut d_var2 = state[0];

    if d_var2 <= d_var9 || state[3] == 0.0 {
        d_var2 = subject.min_acceleration;
    } else {
        let mut d_var8 = if (other.vehicle_type as u8).wrapping_sub(1) < 6 {
            other.speed
        } else {
            0.0
        };
        let d_var3 = state[1];
        if 0.0 <= d_var8 {
            d_var8 = 0.0;
        }
        if 0.0 < d_var3 {
            let mut d_var7 = d_var2 - d_var9;
            if d_var7 <= 0.1 {
                d_var7 = 0.1;
            }
            d_var8 = d_var8 - (d_var3 * d_var3) / (d_var7 + d_var7);
        }
        d_var8 = d_var8 - ((state[5] - d_var2) * 0.4) / state[3];
        if d_var8 <= 0.0 {
            d_var2 = subject.min_acceleration;
            if subject.min_acceleration <= d_var8 {
                d_var2 = d_var8;
            }
        } else {
            d_var2 = 0.0;
        }
    }

    let type_code = (other.vehicle_type as u8).wrapping_sub(1);
    let local_258 = if subject.direction_flag == 0 {
        if type_code < 6 {
            other.route_coord
        } else {
            0.0
        }
    } else if type_code < 6 {
        -other.route_coord
    } else {
        -0.0
    };

    let local_250 = d_var2 * zs + d_var1;
    let mut local_240 = if local_250 <= local_258 {
        local_250
    } else {
        local_258
    };
    if local_240 <= 0.0 {
        local_240 = 0.0;
    }

    let (record, record_count) = if d_var2 == 0.0 {
        (zero_record(), 1)
    } else {
        let time_candidate = (local_240 - d_var1) / d_var2;
        let time = if time_candidate <= 0.0 {
            0.0
        } else {
            time_candidate
        };
        (two_record(d_var2, local_240.abs(), time), 2)
    };

    Slot14Result {
        field0: if recovery_flag { d_var9 } else { 0.0 },
        flag: recovery_flag as i8,
        reserved: [0; 7],
        record,
        record_count,
        acceleration: d_var2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn subject(route_coord: f64) -> SubjectVehicle {
        SubjectVehicle {
            route_coord,
            min_acceleration: -5.0,
            direction_flag: 0,
        }
    }

    fn other() -> OtherVehicle {
        OtherVehicle {
            vehicle_type: 1,
            route_coord: 20.0,
            speed: 0.0,
        }
    }

    #[test]
    fn zero_route_coord_selects_the_zero_record() {
        let state = [0.5, 0.0, 0.2, 1.0, 0.0, 0.4];
        let out = build_acceleration(subject(0.0), other(), &state, 1.0, true);
        assert_eq!(out.field0, 0.0);
        assert_eq!(out.record_count, 1);
        assert_eq!(out.acceleration, 0.0);
        assert_eq!(out.record[3], f64::from_bits(1));
    }

    #[test]
    fn nonzero_branch_builds_two_records_and_clamps_time() {
        let state = [0.5, 0.0, 0.2, 1.0, 0.0, 1.0];
        let out = build_acceleration(subject(10.0), other(), &state, 1.0, true);
        assert_eq!(out.acceleration, -0.2);
        assert_eq!(out.record_count, 2);
        assert_eq!(out.record[0], -0.2);
        assert_eq!(out.record[1], 9.8);
        assert!((out.record[2] - 1.0).abs() < 1e-12);
        assert_eq!(out.record[5], 9.8);
        assert_eq!(out.record[6], -1.0);
        assert_eq!(out.field0, 0.2);
    }

    #[test]
    fn recovery_false_writes_zero_field0_and_flag() {
        let state = [0.5, 0.0, 0.2, 1.0, 0.0, 1.0];
        let out = build_acceleration(subject(10.0), other(), &state, 1.0, false);
        assert_eq!(out.field0, 0.0);
        assert_eq!(out.flag, 0);
    }

    #[test]
    fn acceleration_is_clamped_to_the_subject_minimum() {
        let state = [0.1, 0.0, 0.2, 1.0, 0.0, 1.0];
        let out = build_acceleration(subject(10.0), other(), &state, 1.0, true);
        assert!(out.acceleration >= -5.0);
    }
}
