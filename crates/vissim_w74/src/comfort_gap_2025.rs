//! Port of the VISSIM 2025 Simulation.dll slot-13 code-0/1 path:
//! builder `0x18002b530` (unpacker `0x18002b4a0`), cached speed `0x1801947f0`,
//! p-value `0x180194700`, and the two Network.dll imports they call
//! (`GetYFromDistributionAtX_in_mps` at `0x180319830`, `CLink::GetNetParaGradientAtX`
//! at `0x18010bcc0`). Evidence: analysis/p2_code0_port2.md.
//!
//! Kept separate from `comfort_gap_real.rs` (2027 build): the 2025 field offsets differ.

/// `minsd dst, src`: returns `src` unless `dst < src` (x86 semantics, NaN-safe as x86).
fn minsd(dst: f64, src: f64) -> f64 {
    if dst < src { dst } else { src }
}

/// `maxsd dst, src`: returns `src` unless `dst > src`.
fn maxsd(dst: f64, src: f64) -> f64 {
    if dst > src { dst } else { src }
}

/// One row of a `CachedFunctionWithYRangeImpl` table: 0x20-byte element
/// `{ x, f1, f2, f3 }`. `x` is in km/h (the evaluator converts m/s with `* 3.6`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct YRangeRow {
    pub x_kmh: f64,
    pub f: [f64; 3],
}

/// Port of `GetYFromDistributionAtX_in_mps` (Network.dll `0x180319830` / `0x1803193A0`).
///
/// `x_mps` is clamped flat at both table ends, linearly interpolated between rows, then
/// blended in `p`: `p < 0.5` uses f1 and f2, `p >= 0.5` uses f1 and f3 (`p` is not clamped).
/// Returns `None` for an empty table: the C reads `[begin]` without a count check.
pub fn y_from_distribution(rows: &[YRangeRow], x_mps: f64, p: f64) -> Option<f64> {
    let first = rows.first()?;
    let last = rows.last()?;
    let x = 3.6 * x_mps;
    let l = if x < first.x_kmh {
        first.f
    } else if x >= last.x_kmh {
        last.f
    } else {
        // first row with x_row > x; exists because x < last.x_kmh and x >= first.x_kmh
        let j = rows.iter().position(|r| r.x_kmh > x)?;
        let (lo, hi) = (rows[j - 1], rows[j]);
        let t = (x - lo.x_kmh) / (hi.x_kmh - lo.x_kmh);
        [0, 1, 2].map(|k| lo.f[k] + t * (hi.f[k] - lo.f[k]))
    };
    let (l1, l2, l3) = (l[0], l[1], l[2]);
    Some(if p < 0.5 {
        l1 + 2.0 * (0.5 - p) * (l2 - l1)
    } else {
        l1 + 2.0 * (p - 0.5) * (l3 - l1)
    })
}

/// Link elevation profile read by `CLink::GetNetParaGradientAtX` (N == 1 branch only).
/// `elevations[i]` is the `+0x18` field of `U[i]`; `seg_lengths[i]` is the `+0x48` field
/// of record `i` (stride 0x70).
#[derive(Debug, Clone, PartialEq)]
pub struct GradientProfile {
    pub elevations: Vec<f64>,
    pub seg_lengths: Vec<f64>,
}

/// Port of `CLink::GetNetParaGradientAtX` for the N == 1 branch (`0x18010bc00`).
///
/// Segment index by cumulative length (`0x18040bdb0`), then `(elev[i+1]-elev[i]) / len[i]`.
// shortcut: link profile is only the N == 1 branch; N == 2 (stored value at +0xF0) and
// N >= 3 (0.0) are not modelled, and a missing profile returns 0.0 because the port's
// network model has no link elevation. Upgrade when the link model carries the elevation chain.
pub fn link_gradient_at(profile: Option<&GradientProfile>, position: f64) -> f64 {
    let Some(p) = profile else { return 0.0 };
    let c = p.seg_lengths.len();
    let i = if position < 0.0 || c < 2 {
        0
    } else {
        let mut a = p.seg_lengths[0];
        let mut found = c - 2;
        for k in 0..=c - 2 {
            if k > 0 {
                a += p.seg_lengths[k];
            }
            if position <= a {
                found = k;
                break;
            }
        }
        found
    };
    match (p.elevations.get(i), p.elevations.get(i + 1), p.seg_lengths.get(i)) {
        (Some(e0), Some(e1), Some(len)) => (e1 - e0) / len,
        _ => 0.0,
    }
}

/// Port of `GetAccelerationPValue` (`0x180194700`) for types 1, 3, 4, 5, 6: `subject+0x2b0`.
// shortcut: type 2 takes a network path (`CVehicleTypeBase::GetNetwork`, not traced) and
// other types hit PostAssert; both return None (Unsupported) rather than a guessed p.
pub fn accel_p_value(type_code: u8, p_2b0: f64) -> Option<f64> {
    match type_code {
        1 | 3..=6 => Some(p_2b0),
        _ => None,
    }
}

/// Subject vehicle fields read by the 2025 code-0/1 path (2025 offsets).
#[derive(Debug, Clone, PartialEq)]
pub struct Subject2025 {
    /// `+0x08` vehicle class.
    pub type_code: u8,
    /// `+0x10` link position (gradient query).
    pub link_position: f64,
    /// `+0x128` `x`: the speed argument of both distribution lookups.
    pub x: f64,
    /// `+0x130`: sign term of the B-branch (`sign(+0x130 + 0.001)`).
    pub field_130: f64,
    /// `+0x1e0`: initial value of the trailing `max`.
    pub trailing_init: f64,
    /// `+0x2a8`: only read when the behavior flag is set (`0.75 * +0x2a8`).
    pub field_2a8: f64,
    /// `+0x2b0`: p-value of types 1, 3-6.
    pub p_2b0: f64,
    /// `+0x530` and `+0x6a0`: recovery test (`+0x6a0 > +0x530`).
    pub field_530: f64,
    pub field_6a0: f64,
    /// `+0x5d5`: non-zero forces the B-branch fallback `-p6`.
    pub flag_5d5: bool,
    /// `+0x238`, used when `+0x240 != 0` instead of the link gradient.
    pub gradient_override: Option<f64>,
    /// Link elevation profile (`[subject+0x20]` chain). `None` when unavailable.
    pub link: Option<GradientProfile>,
}

/// Other vehicle fields read by the 2025 code-0/1 path (nullable in C).
#[derive(Debug, Clone, PartialEq)]
pub struct Other2025 {
    /// `+0x08` vehicle class; the map gate needs `1..=6`.
    pub type_code: u8,
    /// `+0x130`: the map gate needs `> 0`.
    pub field_130: f64,
    /// `+0x250`: non-zero selects a keyed lookup in the behavior map tree.
    pub map_key: u64,
    /// `+0x5d5`: non-zero closes the map gate.
    pub flag_5d5: bool,
}

/// Behavior fields read by the 2025 code-0/1 path.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Behavior2025 {
    /// `+0x250` flag: selects `+0x2a8` / `+0x2b0` over the constant 0.5.
    pub flag_250: bool,
    /// `CDrivingBehavior::IsRecoverySlowActive()` (Network.dll `0x1803f2958`).
    pub recovery_slow_active: bool,
    /// `+0x260`: scale applied to the B/A fallback when the recovery test holds.
    pub recovery_scale: f64,
    /// `+0x298`: map factor when no keyed entry applies.
    pub map_default: f64,
}

/// Inputs for the 2025 code-0/1 builder.
#[derive(Debug, Clone, PartialEq)]
pub struct Code01Inputs {
    pub behavior: Behavior2025,
    pub subject: Subject2025,
    pub other: Option<Other2025>,
    /// Slot state `[0]`, `[5]`, `[6]`.
    pub p0: f64,
    pub p5: f64,
    pub p6: f64,
    /// Global `ZS`.
    pub zs: f64,
    /// Distribution table for `dist1`: `subject+0x9c0`, else the vehicle type's `+0x60` table.
    pub dist1: Vec<YRangeRow>,
    /// Distribution table for `dist2`: `subject+0x9d0`, else the vehicle type's `+0x58` table.
    pub dist2: Vec<YRangeRow>,
}

/// Port of `0x1801947f0`: returns `(out[0], out[1])` = `(Y1, Y2 - 10 * g)`.
pub fn cached_speed(
    subject: &Subject2025,
    p: f64,
    dist1: &[YRangeRow],
    dist2: &[YRangeRow],
) -> Option<(f64, f64)> {
    let g = match subject.gradient_override {
        Some(g) => g,
        None => link_gradient_at(subject.link.as_ref(), subject.link_position),
    };
    let y1 = y_from_distribution(dist1, subject.x, p)?;
    let y2 = y_from_distribution(dist2, subject.x, p)?;
    Some((y1, y2 - 10.0 * g))
}

/// Map gate and factor (`0x18002b680`–`0x18002b727`). Returns the `d4` candidate that
/// replaces `min(Y1, Y2)` in the A-branch sub-case `1.1 * p5 <= p0`.
/// `None`: the keyed tree lookup (`behavior+0x468`) is not ported.
// shortcut: keyed map tree (behavior+0x468 -> +0x98, node value +0x40) is not in the port,
// so a gate-passing other with a non-zero key is Unsupported. Upgrade when the tree is loaded.
fn map_candidate(b: &Behavior2025, other: Option<&Other2025>, y1: f64, y2: f64, ymin: f64) -> Option<f64> {
    let gate = other.is_some_and(|o| {
        (1..=6).contains(&o.type_code) && !o.flag_5d5 && o.field_130 > 0.0
    });
    if !gate {
        return Some(ymin);
    }
    if other?.map_key != 0 {
        return None;
    }
    let factor = b.map_default;
    Some(if factor > 1.0 { minsd(y2, y1 * factor) } else { ymin })
}

/// Port of the 2025 builder `0x18002b530` (trailing = acceleration of codes 0/1).
///
/// Returns `None` when a required input is unported (see `map_candidate`, `accel_p_value`,
/// empty distribution tables). The builder's side output (the record array at `R`, count
/// at `R+0x100`) is not produced; the step does not read it.
// shortcut: side output (record array, count at R+0x100) dropped: it feeds only the trajectory
// call `0x1800aa840`, not the trailing. Upgrade if a consumer of the records appears.
pub fn build_2025(c: &Code01Inputs) -> Option<f64> {
    let (s, b) = (&c.subject, &c.behavior);
    let (p0, p5, p6) = (c.p0, c.p5, c.p6);

    // Unpacker 0x18002b4a0: pair = [base, base + (p6 >= 1.4 ? 0.5 + 0.1*p6 : 0)].
    let base = (if b.flag_250 { s.p_2b0 } else { 0.5 }) * 0.4;
    let pair = [base, if 1.4 > p6 { base } else { base + 0.5 + 0.1 * p6 }];

    // q = min(0.5 * |x|, 1.4 - 0.75 * (flag ? +0x2a8 : 0.5)).
    let v = (if b.flag_250 { s.field_2a8 } else { 0.5 }) * 0.75;
    let q = minsd(0.5 * s.x.abs(), 1.4 - v);

    let p = accel_p_value(s.type_code, s.p_2b0)?;
    let (y1, y2) = cached_speed(s, p, &c.dist1, &c.dist2)?;
    let ymin = if y1 > y2 { y2 } else { y1 };

    let neg_p6 = -p6;
    let mut d4_base = ymin;
    let d13 = if -q > p6 {
        // A-branch.
        let d = if p5 > p0 {
            0.0
        } else if 1.1 * p5 > p0 {
            (p0 - p5) * ymin / (p5 * 0.1)
        } else {
            d4_base = map_candidate(b, c.other.as_ref(), y1, y2, ymin)?;
            d4_base
        };
        minsd(neg_p6 / c.zs, d)
    } else if s.type_code == 4 || s.flag_5d5 {
        neg_p6
    } else if 0.4 - q > p6 {
        pair[0]
    } else if q - 0.4 > p6 {
        let t = s.field_130 + 0.001;
        let sgn = if t > 0.0 {
            1.0
        } else if t == 0.0 {
            0.0
        } else {
            -1.0
        };
        sgn * pair[0]
    } else if q > p6 {
        -pair[0]
    } else {
        -pair[1]
    };

    let d13 = if b.recovery_slow_active && s.field_6a0 > s.field_530 {
        d13 * b.recovery_scale
    } else {
        d13
    };
    let d4 = minsd(d4_base, d13);
    Some(maxsd(s.trailing_init, d4))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(x_kmh: f64, f: [f64; 3]) -> YRangeRow {
        YRangeRow { x_kmh, f }
    }

    #[test]
    fn distribution_interpolates_clamps_and_blends_p() {
        let rows = [row(0.0, [10.0, 20.0, 30.0]), row(36.0, [20.0, 40.0, 60.0])];
        // x = 5 m/s -> 18 km/h, halfway between the rows: L = [15, 30, 45].
        assert_eq!(y_from_distribution(&rows, 5.0, 0.5), Some(15.0));
        assert_eq!(y_from_distribution(&rows, 5.0, 0.0), Some(30.0));
        assert_eq!(y_from_distribution(&rows, 5.0, 1.0), Some(45.0));
        // Flat clamp below and above the table.
        assert_eq!(y_from_distribution(&rows, -1.0, 0.5), Some(10.0));
        assert_eq!(y_from_distribution(&rows, 100.0, 0.5), Some(20.0));
        assert_eq!(y_from_distribution(&[], 5.0, 0.5), None);
    }

    #[test]
    fn gradient_picks_segment_by_cumulative_length() {
        let profile = GradientProfile {
            elevations: vec![0.0, 1.0, 3.0],
            seg_lengths: vec![10.0, 10.0, 10.0],
        };
        let g = |pos| link_gradient_at(Some(&profile), pos);
        assert!((g(5.0) - 0.1).abs() < 1e-12); // segment 0
        assert!((g(15.0) - 0.2).abs() < 1e-12); // segment 1
        assert!((g(100.0) - 0.2).abs() < 1e-12); // past the end: last segment
        assert!((g(-1.0) - 0.1).abs() < 1e-12); // negative: segment 0
        assert_eq!(link_gradient_at(None, 5.0), 0.0);
    }

    fn subject() -> Subject2025 {
        Subject2025 {
            type_code: 1,
            link_position: 0.0,
            x: 0.0,
            field_130: 0.0,
            trailing_init: -2.0,
            field_2a8: 0.0,
            p_2b0: 0.0,
            field_530: 0.0,
            field_6a0: 0.0,
            flag_5d5: false,
            gradient_override: Some(0.0),
            link: None,
        }
    }

    /// Single-row tables make Y1 = Y2 = 8 for every x and p.
    fn code01(p0: f64, p5: f64, p6: f64) -> Code01Inputs {
        let table = vec![row(0.0, [8.0, 8.0, 8.0])];
        Code01Inputs {
            behavior: Behavior2025 {
                flag_250: false,
                recovery_slow_active: false,
                recovery_scale: 1.0,
                map_default: 1.0,
            },
            subject: subject(),
            other: None,
            p0,
            p5,
            p6,
            zs: 10.0,
            dist1: table.clone(),
            dist2: table,
        }
    }

    #[test]
    fn builder_a_branch_formula() {
        // p5 <= p0 < 1.1*p5: d = (p0-p5)*Ymin/(0.1*p5); -p6 < q: A-branch; min(-p6/ZS, d).
        let c = code01(10.0, 9.5, -1.0);
        let t = build_2025(&c).unwrap();
        assert!((t - 0.1).abs() < 1e-12, "{t}");
    }

    #[test]
    fn builder_b_branch_negative_pair() {
        // -q <= p6 and q <= p6: B-branch takes -pair[1] = -(0.5 * 0.4) = -0.2.
        let c = code01(10.0, 9.5, 1.0);
        let t = build_2025(&c).unwrap();
        assert!((t + 0.2).abs() < 1e-12, "{t}");
    }

    #[test]
    fn builder_map_gate_needs_unported_tree() {
        // 1.1*p5 <= p0 and a gate-passing other with a keyed map entry: Unsupported.
        let mut c = code01(10.0, 5.0, -1.0);
        c.other = Some(Other2025 { type_code: 1, field_130: 1.0, map_key: 7, flag_5d5: false });
        assert_eq!(build_2025(&c), None);
        c.other.as_mut().unwrap().map_key = 0;
        assert!(build_2025(&c).is_some());
    }
}
