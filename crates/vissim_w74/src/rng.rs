//! VISSIM 2025 xoshiro256++ RNG (`MathBase.dll` `RNGs::xoshiro256plusplus` and the
//! `Utilities.dll` `CSimulationRNG` / `VUtils::*Distribution::Sample` wrappers).
//! See analysis/rng_mathbase.md for addresses and proof.

/// MathBase falls back to this state when seeding yields all zeros (0x18001eed0, 0x18001f030).
const ZERO_STATE_FALLBACK: [u64; 4] = [
    0x921a57a00e60dca8,
    0xd50e9a802ce54c10,
    0x77910cd8ac9ca3bc,
    0xbd51916f35271ffc,
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Xoshiro256pp {
    s: [u64; 4],
}

impl Xoshiro256pp {
    /// `xoshiro256plusplus(unsigned __int64)`, MathBase `0x18001eed0`: four splitmix64
    /// finalisers, each fed the previous *output* plus the golden constant (not the
    /// canonical splitmix64 state walk), s[0] first.
    pub fn from_seed(seed: u64) -> Self {
        let mut x = seed;
        let mut s = [0u64; 4];
        for w in s.iter_mut() {
            let mut z = x.wrapping_add(0x9e3779b97f4a7c15);
            z = (z >> 30 ^ z).wrapping_mul(0xbf58476d1ce4e5b9);
            z = (z >> 27 ^ z).wrapping_mul(0x94d049bb133111eb);
            x = z >> 31 ^ z;
            *w = x;
        }
        Self::checked(s)
    }

    /// `xoshiro256plusplus(const std::vector<u64>&)` / `(const std::array<u64,4>&)`,
    /// MathBase `0x18001f030` / `0x18001f190`: randutils `seed_seq_fe<8, u32>` over the
    /// words split low half first (`FUN_18001f530`), 8 generated u32 packed `w[2i]<<32 | w[2i+1]`.
    pub fn from_seed_words(words: &[u64]) -> Self {
        let input: Vec<u32> = words
            .iter()
            .flat_map(|&w| [w as u32, (w >> 32) as u32])
            .collect();
        let mut hash_const: u32 = 0x43b0d7e5;
        let mut hash = |v: u32| {
            let mut v = v ^ hash_const;
            hash_const = hash_const.wrapping_mul(0x931e8875);
            v = v.wrapping_mul(hash_const);
            v >> 16 ^ v
        };
        let mix = |x: u32, y: u32| {
            let r = 0xca01f9ddu32
                .wrapping_mul(x)
                .wrapping_sub(0x4973f715u32.wrapping_mul(y));
            r >> 16 ^ r
        };
        let mut mixer = [0u32; 8];
        for (i, m) in mixer.iter_mut().enumerate() {
            *m = hash(input.get(i).copied().unwrap_or(0));
        }
        for src in 0..8 {
            for dest in 0..8 {
                if src != dest {
                    mixer[dest] = mix(mixer[dest], hash(mixer[src]));
                }
            }
        }
        for &v in input.iter().skip(8) {
            for dest in 0..8 {
                mixer[dest] = mix(mixer[dest], hash(v));
            }
        }
        let mut hb: u32 = 0x8b51f9dd;
        let mut out = [0u32; 8];
        for (o, &m) in out.iter_mut().zip(mixer.iter()) {
            let mut d = m ^ hb;
            hb = hb.wrapping_mul(0x58f38ded);
            d = d.wrapping_mul(hb);
            *o = d >> 16 ^ d;
        }
        let mut s = [0u64; 4];
        for (i, w) in s.iter_mut().enumerate() {
            *w = (out[2 * i] as u64) << 32 | out[2 * i + 1] as u64;
        }
        Self::checked(s)
    }

    fn checked(s: [u64; 4]) -> Self {
        Self { s: if s == [0; 4] { ZERO_STATE_FALLBACK } else { s } }
    }

    pub fn from_state(s: [u64; 4]) -> Self {
        Self { s }
    }

    /// `CSimulationRNG::CreateFromRNG`, Utilities `0x180042560`: four raw draws from `self`
    /// seed a child through the `std::array<u64,4>` constructor.
    pub fn create_from_rng(&mut self) -> Self {
        let words = [self.next_u64(), self.next_u64(), self.next_u64(), self.next_u64()];
        Self::from_seed_words(&words)
    }

    /// xoshiro256++ step, inlined at every call site (e.g. Simulation `0x1800ea330`
    /// `TEchtesFahrzeug::SetRandomNumberGenerator`, Utilities `0x18002d340`).
    pub fn next_u64(&mut self) -> u64 {
        let s = &mut self.s;
        let result = s[0].wrapping_add(s[3]).rotate_left(23).wrapping_add(s[0]);
        let t = s[1] << 17;
        s[2] ^= s[0];
        s[3] ^= s[1];
        s[1] ^= s[2];
        s[0] ^= s[3];
        s[2] ^= t;
        s[3] = s[3].rotate_left(45);
        result
    }

    /// Uniform in [0, 1): `(x >> 11) * 2^-53` (constant `1.1102230246251565e-16`).
    pub fn next_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * 1.1102230246251565e-16
    }

    /// `VUtils::CUniformDistribution::Sample`, Utilities `0x18002d340`.
    pub fn uniform(&mut self, lo: f64, hi: f64) -> f64 {
        self.next_f64() * (hi - lo) + lo
    }

    /// `VUtils::CNormalDistribution::Sample(mean, sd, lo, hi, rng)`, Utilities `0x18002ce00`:
    /// Marsaglia polar, only the first variate is used, then clamped to [lo, hi].
    /// shortcut: Rust `ln` may differ from MSVC `log` by 1 ulp, compare to a VISSIM trace when one exists.
    pub fn normal(&mut self, mean: f64, sd: f64, lo: f64, hi: f64) -> f64 {
        let (v1, q) = loop {
            let a = self.next_f64();
            let v1 = (a + a) - 1.0;
            let b = self.next_f64();
            let v2 = (b + b) - 1.0;
            let q = v2 * v2 + v1 * v1;
            if q < 1.0 {
                break (v1, q);
            }
        };
        let z = ((q.ln() * -2.0) / q).sqrt() * v1 * sd + mean;
        if z <= hi {
            if lo <= z { z } else { lo }
        } else {
            hi
        }
    }

    /// `VUtils::CNegExpDistribution::Sample`, Utilities `0x18002d280`: `min(-ln(u) * mean, upper)`,
    /// redrawing u == 0.
    pub fn neg_exp(&mut self, mean: f64, upper: f64) -> f64 {
        let u = loop {
            let u = self.next_f64();
            if u > 0.0 {
                break u;
            }
        };
        let e = -u.ln() * mean;
        if e <= upper { e } else { upper }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Expected values: standalone Python reference of the decompiled algorithm
    // (analysis/rng_mathbase.md §5).

    #[test]
    fn seed_1_matches_reference() {
        let r = Xoshiro256pp::from_seed(1);
        assert_eq!(
            r.s,
            [0x910a2dec89025cc1, 0x5e41ab087439611e, 0xb18a02f46d8d86c3, 0xe28195ddd9ee4956]
        );
        let mut r = Xoshiro256pp::from_seed(1);
        let raw: Vec<u64> = (0..5).map(|_| r.next_u64()).collect();
        assert_eq!(
            raw,
            [0x763ba63f94bc22a2, 0x96606b4e465ede1e, 0xcb6595f841d565d9, 0x1cdec371e7b21b81, 0x5a62ab9f244b1f29]
        );
        let mut r = Xoshiro256pp::from_seed(1);
        let f: Vec<f64> = (0..5).map(|_| r.next_f64()).collect();
        assert_eq!(
            f,
            [0.46184767772932434, 0.5874087396717828, 0.7945188265892589, 0.11277410059819493, 0.35306809077546253]
        );
    }

    #[test]
    fn seed_42_matches_reference() {
        let mut r = Xoshiro256pp::from_seed(42);
        let raw: Vec<u64> = (0..5).map(|_| r.next_u64()).collect();
        assert_eq!(
            raw,
            [0xc757960b442b0ac3, 0x4bb22a7f77ff8c6c, 0x04950439d3c5eafe, 0xb769fb44902f2dc2, 0x50faec90f6656078]
        );
        let mut r = Xoshiro256pp::from_seed(42);
        let f: Vec<f64> = (0..5).map(|_| r.next_f64()).collect();
        assert_eq!(
            f,
            [0.7786802079682894, 0.295687347526835, 0.017898811452844776, 0.7164608995810197, 0.31632879771350053]
        );
    }

    #[test]
    fn create_from_rng_matches_reference() {
        let mut parent = Xoshiro256pp::from_seed(1);
        let mut child = parent.create_from_rng();
        assert_eq!(
            child.s,
            [0x015a4d2a1767f1be, 0x48eb05a61c84bee0, 0x0a36232f515f2364, 0x9bc75a38100e1134]
        );
        assert_eq!(
            parent.s,
            [0xf24072ce9648ec72, 0x975176688ae668c2, 0x1c2bf9cb5db7a9f1, 0x1224fc01ae28b4aa]
        );
        assert_eq!(child.next_u64(), 0xb26e082b90b68291);
    }

    #[test]
    fn distributions_match_reference() {
        assert_eq!(Xoshiro256pp::from_seed(42).uniform(10.0, 20.0), 17.786802079682893);
        assert_eq!(Xoshiro256pp::from_seed(42).normal(0.5, 0.15, 0.0, 1.0), 0.6470618504317213);
        assert_eq!(Xoshiro256pp::from_seed(42).neg_exp(2.0, f64::INFINITY), 0.5003096669662103);
        assert_eq!(Xoshiro256pp::from_seed(42).normal(0.5, 0.15, 0.0, 0.6), 0.6);
        assert_eq!(Xoshiro256pp::from_seed(42).neg_exp(2.0, 0.25), 0.25);
    }

    #[test]
    fn reproducible() {
        let mut a = Xoshiro256pp::from_seed(42);
        let mut b = Xoshiro256pp::from_seed(42);
        for _ in 0..100 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
        assert_ne!(Xoshiro256pp::from_seed(1), Xoshiro256pp::from_seed(2));
    }

    #[test]
    fn nonzero_state() {
        for seed in [0, 1, u64::MAX] {
            let mut r = Xoshiro256pp::from_seed(seed);
            assert_ne!(r.s, [0; 4]);
            r.next_u64();
            assert_ne!(r.s, [0; 4]);
        }
    }

    #[test]
    fn zero_state_fallback() {
        assert_eq!(Xoshiro256pp::checked([0; 4]).s, ZERO_STATE_FALLBACK);
    }

    #[test]
    fn f64_in_range() {
        let mut r = Xoshiro256pp::from_seed(7);
        for _ in 0..10_000 {
            let v = r.next_f64();
            assert!((0.0..1.0).contains(&v));
        }
    }

    #[test]
    fn known_vector() {
        // state [1,2,3,4]: first output = rotl(1+4,23)+1 = 5<<23 + 1
        let mut r = Xoshiro256pp::from_state([1, 2, 3, 4]);
        assert_eq!(r.next_u64(), (5u64 << 23) + 1);
    }
}
