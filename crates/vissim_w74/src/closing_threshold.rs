//! Port of VISSIM 2027 Simulation.dll W74 vtable slot 7 (0x180042190).
//!
//! Closing threshold using the global `ZS` and a cached edge lookup
//! (`FUN_1801d79d0`). The unported dependencies are injected.

/// Cached bounds returned by `FUN_1801d79d0`: the two doubles the original
/// writes through its out pointer.
pub trait CachedBounds {
    fn cached_bounds(&self) -> (f64, f64);
}

/// Translate `FUN_180042190`.
pub fn closing_threshold<C: CachedBounds>(
    cached: &C,
    zs: f64,
    behavior_flag: bool,
    reaction_time: f64,
    param3: f64,
    param4: f64,
    speed_limit: f64,
) -> f64 {
    if param3 - param4 < 0.0 {
        // `FUN_1801d79d0` fills two doubles through `&local_38`.
        let (bound1, bound2) = cached.cached_bounds();
        // UNPROVEN: the decompiled negative branch reads `local_30` before an
        // explicit assignment; both values are taken from the callback.
        let mut local_30 = bound2;
        let local_38 = bound1;
        if local_38 <= local_30 {
            local_30 = local_38;
        }
        let d_var2 = (param4 - param3) / zs;
        if d_var2 <= local_30 {
            local_30 = d_var2;
        }
        local_30
    } else {
        let reaction = if !behavior_flag { 0.5 } else { reaction_time };
        let mut d_var1 = (param4 - param3) / zs;
        let d_var2 = -(reaction * 0.4 + 0.5 + (param3 - param4) * 0.1);
        if d_var1 <= d_var2 {
            d_var1 = d_var2;
        }
        if d_var1 <= speed_limit {
            d_var1 = speed_limit;
        }
        d_var1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeBounds(f64, f64);

    impl CachedBounds for FakeBounds {
        fn cached_bounds(&self) -> (f64, f64) {
            (self.0, self.1)
        }
    }

    #[test]
    fn negative_branch_clamps_to_smaller_bound_and_delta() {
        // bound1=10, bound2=4 -> min 4; delta (5-0)/2=2.5 -> min 2.5.
        let cb = FakeBounds(10.0, 4.0);
        let value = closing_threshold(&cb, 2.0, false, 1.0, 0.0, 5.0, 0.0);
        assert!((value - 2.5).abs() < 1e-12);

        // bound1 smaller than bound2.
        let cb = FakeBounds(1.0, 4.0);
        let value = closing_threshold(&cb, 2.0, false, 1.0, 0.0, 5.0, 0.0);
        assert!((value - 1.0).abs() < 1e-12);

        // bound2 smaller than bound1.
        let cb = FakeBounds(4.0, 1.0);
        let value = closing_threshold(&cb, 2.0, false, 1.0, 0.0, 5.0, 0.0);
        assert!((value - 1.0).abs() < 1e-12);
    }

    #[test]
    fn non_negative_branch_uses_default_reaction_and_clamps() {
        // behavior_flag false -> reaction 0.5.
        // param3=5, param4=3, zs=2: d1=(3-5)/2=-1.
        // d2=-(0.5*0.4+0.5+(5-3)*0.1)=-0.9.
        // max(-1,-0.9)=-0.9; speed_limit=-5 -> -0.9.
        let cb = FakeBounds(0.0, 0.0);
        let value = closing_threshold(&cb, 2.0, false, 9.0, 5.0, 3.0, -5.0);
        assert!((value + 0.9).abs() < 1e-12);

        // supplied reaction when flag true; speed_limit clamps upward.
        // reaction=2.0: d2=-(0.8+0.5+0.2)=-1.5; d1=-1; max=-1; speed_limit=-0.5 -> -0.5.
        let value = closing_threshold(&cb, 2.0, true, 2.0, 5.0, 3.0, -0.5);
        assert!((value + 0.5).abs() < 1e-12);
    }
}
