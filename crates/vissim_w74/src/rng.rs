//! VISSIM xoshiro256++ core (see analysis/rng.md).
//!
//! The transition and the (x>>11)*2^-53 mapping match the inlined code in
//! `TEchtesFahrzeug::SetRandomNumberGenerator`. The seed mixer is UNPROVEN for exact VISSIM parity.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Xoshiro256pp {
    s: [u64; 4],
}

impl Xoshiro256pp {
    /// UNPROVEN for exact VISSIM parity: the mixer `x = (x ^ (x>>62)) * 0x5851F42D4C957F2D + i`
    /// is recovered from `0x180262b90.c`, but the start value, index base and word order are guesses.
    pub fn from_seed(seed: u64) -> Self {
        let mut x = seed;
        let mut s = [0u64; 4];
        for (i, w) in s.iter_mut().enumerate() {
            x = (x ^ (x >> 62))
                .wrapping_mul(0x5851F42D4C957F2D)
                .wrapping_add(i as u64 + 1);
            *w = x;
        }
        if s == [0; 4] {
            s[0] = 1; // xoshiro's all-zero state is a fixed point
        }
        Self { s }
    }

    pub fn from_state(s: [u64; 4]) -> Self {
        Self { s }
    }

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

    /// Uniform in [0, 1): top 53 bits times 2^-53.
    pub fn next_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * 1.1102230246251565e-16
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
