//! Port of VISSIM 2027 Simulation.dll helpers `FUN_180077d50` (0x180077d50, map
//! lookup), `FUN_180042530` (0x180042530, safety-distance factor callback) and
//! `FUN_18003fd20` (0x18003fd20, lateral gap subtraction). Decompiled Ghidra C is
//! the source of truth; every field meaning is UNPROVEN unless stated otherwise.
//!
//! Unported callees (absl `combine_raw`, `GetActiveSafetyDistFactorLaneChg`,
//! `GetDrivingBehaviorForVehicleType`, `CLane::GetWidthAt`) are replaced by
//! pre-resolved values in the explicit input records below.

// ---------------------------------------------------------------------------
// FUN_180077d50: absl::flat_hash_map<ptr, V>::find
// ---------------------------------------------------------------------------

/// absl ctrl byte for an empty slot.
const CTRL_EMPTY: u8 = 0x80;

/// View of the absl raw_hash_set `param_1`. UNPROVEN: value type and key being a
/// vehicle-type pointer (per caller `FUN_180043990`).
#[derive(Debug, Clone)]
pub struct FlatHashMapView<T> {
    /// `param_1[0]`: capacity, used as the probe mask (2^n - 1). `< 2` means SOO.
    pub capacity: u64,
    /// `param_1[1]`: size field. `> 0x1ffff` means non-empty (SOO); its low 16 bits
    /// are xor-ed into the hash as a per-table seed. UNPROVEN bit layout.
    pub size_field: u64,
    /// SOO inline slot at `param_1 + 2` (key, value). Only read when `capacity < 2`.
    pub soo_slot: Option<(u64, T)>,
    /// `param_1[2]`: ctrl bytes. Must hold `capacity + 16` bytes (absl clones the
    /// first group past the end).
    pub ctrl: Vec<u8>,
    /// `param_1[3]`: 16-byte slots (key at +0, value at +8).
    pub slots: Vec<(u64, T)>,
}

/// `FUN_180077d50`. `raw_hash` is the result of
/// `MixingHashState::combine_raw(kSeed, key)` — blocked: absl hashing is not ported,
/// the caller supplies it. Returns the matching slot or `None` (end iterator).
pub fn map_find<T>(map: &FlatHashMapView<T>, key: u64, raw_hash: u64) -> Option<&(u64, T)> {
    if map.capacity < 2 {
        if 0x1ffff < map.size_field {
            if let Some(slot) = &map.soo_slot {
                if slot.0 == key {
                    return Some(slot);
                }
            }
        }
        return None;
    }
    let mut hash = raw_hash ^ (map.size_field as i16 as i64 as u64);
    let h2 = (hash >> 0x39) as u8;
    let mut step: u64 = 0;
    loop {
        hash &= map.capacity;
        let group = &map.ctrl[hash as usize..hash as usize + 16];
        let mut matches: u16 = 0;
        for (i, &c) in group.iter().enumerate() {
            if c == h2 {
                matches |= 1 << i;
            }
        }
        while matches != 0 {
            // Both DAT_180623078 branches compute the trailing-zero count.
            let i = matches.trailing_zeros() as u64;
            let idx = (i + hash) & map.capacity;
            let slot = &map.slots[idx as usize];
            if slot.0 == key {
                return Some(slot);
            }
            matches &= matches - 1;
        }
        if group.contains(&CTRL_EMPTY) {
            return None;
        }
        hash = hash + 0x10 + step;
        step += 0x10;
    }
}

// ---------------------------------------------------------------------------
// FUN_180042530: active safety-distance factor
// ---------------------------------------------------------------------------

/// Entry of the leading edge's list at `+0xaa0..+0xaa8` (stride 0x18).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LaneChangeRecord {
    /// +0x8. UNPROVEN: id compared with trailing edge `+0xc`.
    pub id: i32,
    /// +0x10. UNPROVEN: time stamp compared with `SimZeit`.
    pub time: f64,
}

/// Leading edge (`param_2[0]`). UNPROVEN meanings throughout.
#[derive(Debug, Clone, PartialEq)]
pub struct FactorLeadEdge {
    pub byte_74: i8,  // +0x74
    pub byte_77: i8,  // +0x77
    pub byte_104: i8, // +0x104
    pub byte_107: i8, // +0x107
    /// +0xaa0..+0xaa8 vector.
    pub records: Vec<LaneChangeRecord>,
    /// `GetActiveSafetyDistFactorLaneChg` of the behavior resolved from lane 0's
    /// link behavior type (`+0x20`) and vehicle type (`+0x208`). Blocked
    /// resolution: caller supplies it; only read when `records` is non-empty.
    pub lane_behavior_factor_lane_chg: f64,
}

/// Trailing edge (`param_2[1]`, nullable). UNPROVEN meanings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FactorTrailEdge {
    pub type_code: i8, // +0x8, accepted when (type-1) as u8 < 6
    pub id_c: i32,     // +0xc
    pub byte_74: i8,   // +0x74
}

/// State struct `param_2`. UNPROVEN: `value_7` is decompiled as `(double)param_2[7]`
/// (int->double conversion); it may be a reinterpreted double.
#[derive(Debug, Clone, PartialEq)]
pub struct FactorState {
    pub lead: FactorLeadEdge,
    pub trail: Option<FactorTrailEdge>,
    pub value_7: f64,
    pub flag_8: i8,
}

/// Driving behavior `param_1`. UNPROVEN meanings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FactorBehavior {
    pub value_d0: f64, // +0xd0
    /// `CDrivingBehavior::GetActiveSafetyDistFactorLaneChg(param_1)`; unported method.
    pub factor_lane_chg: f64,
}

fn is_link_type(type_code: i8) -> bool {
    (type_code as u8).wrapping_sub(1) < 6
}

/// `FUN_180042530`. `sim_time` is the global `*SimZeit`.
pub fn safety_dist_factor(behavior: &FactorBehavior, state: &FactorState, sim_time: f64) -> f64 {
    let lead = &state.lead;
    let mut d = 1.0;
    if state.value_7 <= 1.0 {
        d = state.value_7;
    }
    let (flag, sel) = if state.flag_8 == 0 {
        (lead.byte_77, lead.byte_74)
    } else {
        (lead.byte_107, lead.byte_104)
    };
    let mut f = d;
    if flag != 0 {
        let b = behavior.value_d0;
        f = b;
        if d <= b {
            f = d;
        }
    }
    let use_lane_chg = if sel == 0 {
        match &state.trail {
            None => return f,
            Some(t) => is_link_type(t.type_code) && t.byte_74 != 0,
        }
    } else {
        true
    };
    if use_lane_chg {
        let a = behavior.factor_lane_chg;
        if a <= f && f != a {
            f = a;
        }
    }
    let Some(trail) = &state.trail else {
        return f;
    };
    if !is_link_type(trail.type_code) {
        return f;
    }
    let mut g = 1.0;
    if !lead.records.is_empty() {
        let c = lead.lane_behavior_factor_lane_chg;
        let mut m = f64::INFINITY;
        for r in &lead.records {
            if r.id == trail.id_c {
                let mut v = c;
                if r.time < sim_time {
                    v = (sim_time - r.time) * 0.1 + c;
                    if 1.0 <= v {
                        v = 1.0;
                    }
                }
                if m <= v {
                    v = m;
                }
                m = v;
            }
        }
        if m <= 1.0 {
            g = m;
        }
    }
    if f <= g {
        g = f;
    }
    g
}

// ---------------------------------------------------------------------------
// FUN_18003fd20: lateral-offset gap subtraction
// ---------------------------------------------------------------------------

/// Own vehicle/edge `param_1`. UNPROVEN meanings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LateralSelf {
    /// `CLane::GetWidthAt(lane0 (+0x20), +0x10)`; unported, caller supplies it.
    pub lane_width_at_pos: f64,
    pub lateral_198: f64, // +0x198
}

/// Other vehicle/edge `param_2` (nullable). UNPROVEN meanings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LateralOther {
    pub type_code: i8,    // +0x8
    pub lateral_198: f64, // +0x198
    pub width_220: f64,   // +0x220
    pub value_40: f64,    // +0x40
    /// Byte +0x18d of the behavior resolved from this edge's lane 0 and vehicle
    /// type (`GetDrivingBehaviorForVehicleType`); caller supplies it.
    pub other_behavior_flag_18d: i8,
}

/// `FUN_18003fd20`. `behavior_flag_18d` is `param_3 + 0x18d`.
pub fn lateral_gap_reduction(
    own: &LateralSelf,
    other: Option<&LateralOther>,
    behavior_flag_18d: i8,
) -> f64 {
    if behavior_flag_18d != 0 {
        if let Some(o) = other {
            if is_link_type(o.type_code) && o.other_behavior_flag_18d != 0 {
                let d = (own.lateral_198 - o.lateral_198).abs() * own.lane_width_at_pos;
                let mut h = o.width_220 * 0.5;
                if d <= h {
                    h = d;
                }
                return (h * o.value_40) / o.width_220;
            }
        }
    }
    0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn big_map(capacity: u64, size_field: u64) -> FlatHashMapView<f64> {
        let n = capacity as usize + 1;
        FlatHashMapView {
            capacity,
            size_field,
            soo_slot: None,
            ctrl: vec![CTRL_EMPTY; n + 16],
            slots: vec![(0, 0.0); n],
        }
    }

    #[test]
    fn soo_lookup() {
        let mut m = FlatHashMapView {
            capacity: 1,
            size_field: 0x20000,
            soo_slot: Some((42u64, 1.5)),
            ctrl: vec![],
            slots: vec![],
        };
        assert_eq!(map_find(&m, 42, 0), Some(&(42, 1.5)));
        assert_eq!(map_find(&m, 7, 0), None);
        m.size_field = 0x1ffff; // empty
        assert_eq!(map_find(&m, 42, 0), None);
    }

    #[test]
    fn probe_hit_miss_and_seed() {
        // size low 16 bits = 2 -> hash = raw ^ 2; raw low bits 1 -> pos 3, h2 = 5.
        let mut m = big_map(15, (3 << 17) | 2);
        let raw = (5u64 << 57) | 1;
        m.ctrl[3] = 5;
        m.slots[3] = (99, 0.0); // h2 match, key mismatch
        m.ctrl[5] = 5;
        m.slots[5] = (42, 2.5);
        assert_eq!(map_find(&m, 42, raw), Some(&(42, 2.5)));
        assert_eq!(map_find(&m, 7, raw), None);
    }

    #[test]
    fn probe_second_group() {
        let mut m = big_map(31, 3 << 17);
        let raw = (9u64 << 57) | 3;
        for c in &mut m.ctrl[3..19] {
            *c = 0xFE; // deleted: no empty in first group
        }
        m.ctrl[19] = 9;
        m.slots[19] = (42, 4.0);
        assert_eq!(map_find(&m, 42, raw), Some(&(42, 4.0)));
    }

    fn lead() -> FactorLeadEdge {
        FactorLeadEdge {
            byte_74: 0,
            byte_77: 0,
            byte_104: 0,
            byte_107: 0,
            records: vec![],
            lane_behavior_factor_lane_chg: 0.3,
        }
    }

    fn beh() -> FactorBehavior {
        FactorBehavior {
            value_d0: 0.6,
            factor_lane_chg: 0.5,
        }
    }

    #[test]
    fn factor_without_trail() {
        let mut l = lead();
        l.byte_77 = 1;
        let mut s = FactorState {
            lead: l,
            trail: None,
            value_7: 0.8,
            flag_8: 0,
        };
        assert_eq!(safety_dist_factor(&beh(), &s, 0.0), 0.6);
        s.lead.byte_74 = 1; // lane-change factor applies
        assert_eq!(safety_dist_factor(&beh(), &s, 0.0), 0.5);
        s.flag_8 = 1; // switches to +0x107/+0x104, both 0
        assert_eq!(safety_dist_factor(&beh(), &s, 0.0), 0.8);
    }

    #[test]
    fn factor_with_records() {
        let mut l = lead();
        l.records = vec![
            LaneChangeRecord { id: 7, time: 4.0 },
            LaneChangeRecord { id: 8, time: 0.0 },
        ];
        let trail = FactorTrailEdge {
            type_code: 2,
            id_c: 7,
            byte_74: 0,
        };
        let mut s = FactorState {
            lead: l,
            trail: Some(trail),
            value_7: 2.0,
            flag_8: 0,
        };
        assert_eq!(
            safety_dist_factor(&beh(), &s, 5.0),
            (5.0f64 - 4.0) * 0.1 + 0.3
        );
        s.lead.records[0].time = -100.0; // ramp clamps at 1.0, then f = 1.0
        assert_eq!(safety_dist_factor(&beh(), &s, 5.0), 1.0);
        s.lead.records[0].time = 9.0; // not yet reached: base factor
        assert_eq!(safety_dist_factor(&beh(), &s, 5.0), 0.3);
        s.trail.as_mut().unwrap().type_code = 0; // (0-1) as u8 = 255: not a link
        assert_eq!(safety_dist_factor(&beh(), &s, 5.0), 1.0);
    }

    #[test]
    fn lateral_reduction() {
        let own = LateralSelf {
            lane_width_at_pos: 3.5,
            lateral_198: 0.2,
        };
        let mut o = LateralOther {
            type_code: 1,
            lateral_198: 0.5,
            width_220: 2.0,
            value_40: 4.0,
            other_behavior_flag_18d: 1,
        };
        assert_eq!(lateral_gap_reduction(&own, Some(&o), 1), 2.0); // capped at width/2
        o.lateral_198 = 0.25;
        let d = (0.2f64 - 0.25).abs() * 3.5;
        assert_eq!(lateral_gap_reduction(&own, Some(&o), 1), (d * 4.0) / 2.0);
        assert_eq!(lateral_gap_reduction(&own, Some(&o), 0), 0.0);
        assert_eq!(lateral_gap_reduction(&own, None, 1), 0.0);
        o.other_behavior_flag_18d = 0;
        assert_eq!(lateral_gap_reduction(&own, Some(&o), 1), 0.0);
    }
}
