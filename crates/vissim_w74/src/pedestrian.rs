//! Port of PTV PedestrianModel 2027 `Agent` social-force getters and
//! `World::GetSocialForceCutoff` (decompiled with Ghidra, not original source).
//!
//! Recovered from:
//! - `Agent::GetAp`     at 0x180001fc0: `*(double*)(*(Agent+0x78) + 0x08)`
//! - `Agent::GetBp`     at 0x180001fd0: `*(double*)(*(Agent+0x78) + 0x10)`
//! - `Agent::GetAs`     at 0x180001fa0: `*(double*)(*(Agent+0x78) + 0x20)`
//! - `Agent::GetBs`     at 0x180001fb0: `*(double*)(*(Agent+0x78) + 0x28)`
//! - `Agent::GetLambda` at 0x180001fe0: `*(double*)(*(Agent+0x78) + 0x58)`
//! - `World::GetSocialForceCutoff(double, double)` at 0x18002b950 (static)

/// Parameter block the `Agent` points to at `this + 0x78`.
///
/// Only the five fields read by the getters above are proven. The block's
/// C++ type name, its other fields (0x00, 0x18, 0x30..0x58, after 0x60) and
/// whether it is shared between agents are UNPROVEN.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SocialForceParams {
    /// Offset 0x08, `Agent::GetAp`. Meaning "pedestrian-pedestrian strength"
    /// follows Helbing naming only: UNPROVEN.
    pub ap: f64,
    /// Offset 0x10, `Agent::GetBp`. Meaning "pedestrian-pedestrian range": UNPROVEN.
    pub bp: f64,
    /// Offset 0x20, `Agent::GetAs`. Meaning "static-obstacle strength": UNPROVEN.
    pub as_: f64,
    /// Offset 0x28, `Agent::GetBs`. Meaning "static-obstacle range": UNPROVEN.
    pub bs: f64,
    /// Offset 0x58, `Agent::GetLambda`. Meaning "anisotropy": UNPROVEN.
    pub lambda: f64,
}

/// Byte offsets of each field inside the parameter block (proven by the getters).
pub mod offsets {
    pub const AGENT_PARAMS_PTR: usize = 0x78;
    pub const AP: usize = 0x08;
    pub const BP: usize = 0x10;
    pub const AS: usize = 0x20;
    pub const BS: usize = 0x28;
    pub const LAMBDA: usize = 0x58;
}

/// The part of `Agent` these getters touch: the pointer at `this + 0x78`,
/// held here by value. Ownership/sharing of the block is UNPROVEN.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Agent {
    pub params: SocialForceParams,
}

impl Agent {
    pub fn get_as(&self) -> f64 {
        self.params.as_
    }
    pub fn get_bs(&self) -> f64 {
        self.params.bs
    }
    pub fn get_ap(&self) -> f64 {
        self.params.ap
    }
    pub fn get_bp(&self) -> f64 {
        self.params.bp
    }
    pub fn get_lambda(&self) -> f64 {
        self.params.lambda
    }
}

/// `World::GetSocialForceCutoff(double, double)`.
///
/// Returns 1 when `x <= 0.9 * limit`, falls linearly to 0 at `x == limit`,
/// and 0 above. Parameter roles ("limit" = cutoff distance, "x" = distance)
/// are UNPROVEN; comparisons and arithmetic order follow the decompile exactly,
/// so NaN inputs return 0.0 like the binary.
pub fn get_social_force_cutoff(limit: f64, x: f64) -> f64 {
    let d = if x <= limit {
        (limit - x) / (limit * 0.1)
    } else {
        0.0
    };
    if x <= limit * 0.9 {
        return 1.0;
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn getters_return_matching_fields() {
        let a = Agent {
            params: SocialForceParams {
                ap: 1.0,
                bp: 2.0,
                as_: 3.0,
                bs: 4.0,
                lambda: 5.0,
            },
        };
        assert_eq!(
            [
                a.get_ap(),
                a.get_bp(),
                a.get_as(),
                a.get_bs(),
                a.get_lambda()
            ],
            [1.0, 2.0, 3.0, 4.0, 5.0]
        );
    }

    #[test]
    fn offsets_match_decompile() {
        assert_eq!(
            [
                offsets::AGENT_PARAMS_PTR,
                offsets::AP,
                offsets::BP,
                offsets::AS,
                offsets::BS,
                offsets::LAMBDA
            ],
            [0x78, 0x08, 0x10, 0x20, 0x28, 0x58]
        );
    }

    #[test]
    fn cutoff_regions() {
        assert_eq!(get_social_force_cutoff(10.0, 0.0), 1.0);
        assert_eq!(get_social_force_cutoff(10.0, 9.0), 1.0); // 9 <= 10*0.9
        assert_eq!(get_social_force_cutoff(10.0, 10.0), 0.0);
        assert_eq!(get_social_force_cutoff(10.0, 11.0), 0.0);
        // (10 - 9.5) / (10 * 0.1)
        assert_eq!(
            get_social_force_cutoff(10.0, 9.5),
            (10.0 - 9.5) / (10.0 * 0.1)
        );
        assert_eq!(get_social_force_cutoff(f64::NAN, 1.0), 0.0);
        assert_eq!(get_social_force_cutoff(1.0, f64::NAN), 0.0);
    }

    #[test]
    fn cutoff_zero_and_negative_limit() {
        // limit 0, x 0: second branch wins before the 0/0 is returned.
        assert_eq!(get_social_force_cutoff(0.0, 0.0), 1.0);
        // limit -1: -0.95 <= -0.9 -> 1.0; -0.85 > -0.9 and > -1 -> 0.0
        assert_eq!(get_social_force_cutoff(-1.0, -0.95), 1.0);
        assert_eq!(get_social_force_cutoff(-1.0, -0.85), 0.0);
    }
}
