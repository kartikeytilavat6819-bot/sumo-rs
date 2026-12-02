//! Port of VISSIM 2027 Simulation.dll vehicle-input generation arithmetic
//! (decompiled, not original source).
//!
//! Sources: `FUN_1800559c0` (CreateStaticRouting.cpp, `createVehicleInputs`,
//! matrix interval -> `CTimeIntervalVehVolume`) and `FUN_1801114b0`
//! (matrix time range vs. simulation time range check).
//!
//! Not translated (ambiguous in the decompilation): `FUN_18017bc60` input
//! filtering (`FUN_18017c2e0` unread), `FUN_180188fb0` sim-data teardown,
//! `FUN_1801890e0` (`VehicleInputSimData+0x60 > 2` warning, meaning unknown).
//!
//! Fields/args tagged UNPROVEN were inferred, not confirmed.

/// `VUtils::equalsNear(a, b, 0.01)` tolerance used while walking intervals.
pub const INTERVAL_END_TOLERANCE: f64 = 0.01;

/// Volume type written by `CTimeIntervalVehVolumeBase::SetVolumeType(.., 1)`.
/// UNPROVEN: the name of value 1 (probably "stochastic"/"exact" volume).
pub const VOLUME_TYPE_FROM_MATRIX: u32 = 1;

/// One matrix time interval relative to the simulation start (seconds),
/// as built per loop iteration in `FUN_1800559c0` (lines ~290-300).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MatrixInterval {
    /// `*(double*)(param_1[0] + i*8)`: interval start, seconds.
    pub start: f64,
    /// `(double)*(int*)(local_268 + 0x9c) + start`, seconds.
    pub end: f64,
}

impl MatrixInterval {
    /// `length` is the int at `local_268 + 0x9c` (UNPROVEN: it is the
    /// matrix interval length in seconds). Returns `None` where the
    /// original calls `FUN_180056600` (a critical-assert that aborts):
    /// start < 0, end < 0 or end <= start.
    pub fn new(start: f64, length: i32) -> Option<Self> {
        let end = length as f64 + start;
        if start < 0.0 || end < 0.0 || end <= start {
            return None;
        }
        Some(Self { start, end })
    }

    /// Absolute window passed to `FUN_18005d220`:
    /// `(longlong)(sim_start + t) & 0xffffffff`.
    /// `sim_start` is the double at `*(net + 0xf0) + 0x30` (also the
    /// "Startuhrzeit" used by [`SimTimeRange`]).
    pub fn absolute_window(&self, sim_start: f64) -> (u32, u32) {
        (
            (sim_start + self.start) as i64 as u32,
            (sim_start + self.end) as i64 as u32,
        )
    }
}

/// Volume (veh/h) of one `CTimeIntervalVehVolume` created from matrix demand:
/// `(3600.0 / (end - start)) * (lot_weight / total_weight) * demand`
/// (same operation order as the decompilation).
///
/// * `demand` = `dVar3`, sum of the `double` at node+0x28 of entries returned
///   by `FUN_18005d220` for the absolute window. UNPROVEN: that these are
///   matrix trip counts. Only used when `demand > 0`.
/// * `lot_weight` = `dVar35 = FUN_180055830(parking_lot)`. UNPROVEN meaning
///   (parking-lot share/capacity weight). Only used when `> 0`.
/// * `total_weight` = `dVar8`, sum of `FUN_180055830` over all parking lots of
///   the same zone that have non-empty dynamic data.
///
/// Returns `None` when the original skips creating the volume
/// (`demand <= 0` or `lot_weight <= 0`). Division by `total_weight` is not
/// guarded in the original; `0.0` yields inf/NaN exactly like the original.
pub fn matrix_volume(
    interval: &MatrixInterval,
    demand: f64,
    lot_weight: f64,
    total_weight: f64,
) -> Option<f64> {
    if !(0.0 < demand) || !(0.0 < lot_weight) {
        return None;
    }
    Some((3600.0 / (interval.end - interval.start)) * (lot_weight / total_weight) * demand)
}

/// Loop-continuation test of the interval-walking `do { } while` at
/// 0x180056116..0x1800562a0: walk stops when the interval's end (vtable +0x48,
/// UNPROVEN: `GetEnd`) is `>= limit` or equals it within
/// [`INTERVAL_END_TOLERANCE`].
pub fn interval_walk_continues(interval_end: f64, limit: f64) -> bool {
    if limit <= interval_end {
        return false;
    }
    // VUtils::equalsNear(a, b, eps): UNPROVEN exact form; assumed |a-b| < eps.
    !((interval_end - limit).abs() < INTERVAL_END_TOLERANCE)
}

/// Outcome of the matrix-vs-simulation time range check in `FUN_1801114b0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeCheck {
    /// Message 0x6000 (warning) if the vehicle-input manager is non-empty
    /// else 0x4000 (info): "Die Zeitintervalle aller Matrizen liegen nach Ende
    /// des Simulationszeitbereichs ... Es wird kein Verkehr aus Matrizen erzeugt."
    AllAfterEnd,
    /// Same severity rule: "... liegen vor Beginn des Simulationszeitbereichs
    /// (Startuhrzeit). Es wird kein Verkehr aus Matrizen erzeugt."
    AllBeforeStart,
    /// 0x6000: "Das Gesamtzeitintervall der Matrizen (%u - %u) beginnt vor der
    /// Startuhrzeit. Ein Teil des Verkehrs wird nicht erzeugt."
    StartsBeforeSimStart,
    /// 0x6000, text at `DAT_180482b50` (UNPROVEN; presumably "ends after the
    /// simulation range").
    EndsAfterSimEnd,
    /// 0x6000: "... ist nur ein Teilintervall des Simulationszeitbereichs."
    OnlyPartOfSimRange,
    /// No message.
    Ok,
}

/// Simulation time range: start = `(u32)(i64)start_time`, end =
/// `(u32)(i64)((double)duration + start_time)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SimTimeRange {
    /// double at `*(net+0xf0)+0x30` (`dVar1`).
    pub start_time: f64,
    /// int at `*(net+0xf0)+0x28` (UNPROVEN: simulation duration, seconds).
    pub duration: i32,
}

impl SimTimeRange {
    pub fn start(&self) -> u32 {
        self.start_time as i64 as u32
    }
    pub fn end(&self) -> u32 {
        (self.duration as f64 + self.start_time) as i64 as u32
    }
}

/// `FUN_1801114b0` decision tree.
///
/// `param_2` is a `[u32; 2]`: UNPROVEN order. The checks compare
/// `param_2[1]` to the sim end for "all after end" and `param_2[0]` to the sim
/// start for "all before start", so `matrix_range[0]` = overall matrix END and
/// `matrix_range[1]` = overall matrix START (the "(%u - %u)" messages print
/// them in [0],[1] order).
///
/// `manager_empty` is `bVar3 = CDictBase::IsEmpty(CVehicleInputManager)`; it
/// only changes message severity for the first two cases, and suppresses the
/// final "partial" warning when it is true... as written in the original
/// (`... || !bVar3` -> goto no-message), i.e. the warning needs `manager_empty`.
pub fn check_matrix_range(
    sim: &SimTimeRange,
    matrix_range: [u32; 2],
    manager_empty: bool,
) -> RangeCheck {
    let sim_end = sim.end();
    let sim_start = sim.start();
    if sim_end < matrix_range[1] {
        return RangeCheck::AllAfterEnd;
    }
    if matrix_range[0] < sim_start {
        return RangeCheck::AllBeforeStart;
    }
    // Remaining branches live in the else-if chain at 0x180111700+.
    // UNPROVEN: the exact guard of StartsBeforeSimStart (an `if` whose
    // header was not read); only the two documented tail branches follow.
    if sim_end < matrix_range[0] {
        return RangeCheck::EndsAfterSimEnd;
    }
    if (matrix_range[1] <= sim_start && sim_end <= matrix_range[0]) || !manager_empty {
        return RangeCheck::Ok;
    }
    RangeCheck::OnlyPartOfSimRange
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interval_rejects_bad_ranges() {
        assert!(MatrixInterval::new(-1.0, 10).is_none());
        assert!(MatrixInterval::new(5.0, 0).is_none());
        assert!(MatrixInterval::new(5.0, -10).is_none());
        let i = MatrixInterval::new(900.0, 900).unwrap();
        assert_eq!(i.end, 1800.0);
        assert_eq!(i.absolute_window(25200.0), (26100, 27000));
    }

    #[test]
    fn volume_formula() {
        let i = MatrixInterval::new(0.0, 3600).unwrap();
        // 1 h interval: volume = share * demand
        assert_eq!(matrix_volume(&i, 100.0, 1.0, 4.0), Some(25.0));
        let h = MatrixInterval::new(0.0, 900).unwrap();
        assert_eq!(matrix_volume(&h, 50.0, 1.0, 1.0), Some(200.0));
        assert_eq!(matrix_volume(&h, 0.0, 1.0, 1.0), None);
        assert_eq!(matrix_volume(&h, 5.0, 0.0, 1.0), None);
    }

    #[test]
    fn walk_stops_at_limit() {
        assert!(interval_walk_continues(100.0, 200.0));
        assert!(!interval_walk_continues(200.0, 200.0));
        assert!(!interval_walk_continues(199.995, 200.0));
        assert!(!interval_walk_continues(300.0, 200.0));
    }

    #[test]
    fn range_check() {
        let sim = SimTimeRange {
            start_time: 1000.0,
            duration: 500,
        };
        assert_eq!(sim.end(), 1500);
        // [end, start]: matrix starts at 2000 > sim end 1500
        assert_eq!(
            check_matrix_range(&sim, [3000, 2000], true),
            RangeCheck::AllAfterEnd
        );
        // matrix ends at 900 < sim start 1000
        assert_eq!(
            check_matrix_range(&sim, [900, 100], true),
            RangeCheck::AllBeforeStart
        );
        assert_eq!(check_matrix_range(&sim, [1500, 1000], true), RangeCheck::Ok);
    }
}
