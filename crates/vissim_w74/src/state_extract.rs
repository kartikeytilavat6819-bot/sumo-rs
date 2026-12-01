//! Port of VISSIM 2027 Simulation.dll vtable slots 1 (0x180042d40) and
//! 2 (0x180042e40): W74 state extraction helpers.
//!
//! The decompiled functions dereference unported VISSIM objects (driving
//! behavior, edges, state iterator). This port injects them through the
//! [`StateIterator`] and [`GapCallbacks`] traits so the control flow can be
//! translated without inventing object behavior.

/// State-iterator surface used by 0x180042d40 / 0x180042e40.
pub trait StateIterator {
    /// Leading edge handle (`param_3[0]`); 0 means null.
    fn leading_edge(&self) -> usize;
    /// Trailing edge handle (`param_3[1]`); 0 means null.
    fn trailing_edge(&self) -> usize;
    /// Vtable slot 4/5: position of `edge` in `context`.
    fn position(&self, edge: usize, context: usize) -> f64;
    /// `param_3[6]` context passed to both position calls.
    fn context(&self) -> usize;
    /// `param_3[8]` byte flag selecting the 0x58 / 0xe8 edge offset.
    fn flag_byte(&self) -> u8;

    /// `*(double *)(edge + (flag ? 0xe8 : 0x58))`.
    ///
    /// The edge object is not ported; implementors must read the real field.
    fn edge_field(&self, edge: usize) -> f64;
}

/// Callbacks for the three unported callees.
pub trait GapCallbacks {
    type Behavior;

    /// `FUN_1800437e0`: standstill/gap distance from behavior + edges.
    fn distance_gap(&self, behavior: &Self::Behavior, leading: usize, trailing: usize) -> f64;

    /// `FUN_18003fc60`: relative distance from state iterator + behavior.
    fn relative_distance<I: StateIterator>(&self, iter: &I, behavior: &Self::Behavior) -> f64;

    /// `FUN_180043990`: fills 4 doubles (base, gap, factor, total).
    fn fill_four<I: StateIterator>(
        &self,
        behavior: &Self::Behavior,
        out: &mut [f64; 4],
        delta: f64,
        gap_value: f64,
        iter: &I,
    );
}

/// Result layout of `FUN_180042d40`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StateExtract1 {
    /// `*param_2`, offset 0.
    pub distance: f64,
    /// `param_2[1]`, offset 8.
    pub dv: f64,
    /// `param_2[2..5]`, offsets 16..47.
    pub filled: [f64; 4],
    /// `param_2[6]`, offset 48.
    pub position_delta: f64,
    /// Single byte at offset 56, not a double.
    pub byte_flag: u8,
}

/// Translate `FUN_180042d40`.
pub fn extract_state_1<I, C>(behavior: &C::Behavior, iter: &I, callbacks: &C) -> StateExtract1
where
    I: StateIterator,
    C: GapCallbacks,
{
    let leading = iter.leading_edge();
    let trailing = iter.trailing_edge();
    let u_var3 = callbacks.distance_gap(behavior, leading, trailing);
    let u_var4 = callbacks.relative_distance(iter, behavior);

    let dv = if trailing == 0 {
        0.0
    } else {
        let ctx = iter.context();
        let mut d5 = iter.position(leading, ctx) - iter.position(trailing, ctx);
        if iter.flag_byte() != 0 {
            // C++ reads *(char *)(leading_edge + 0x5dd); the iterator owns
            // that byte because the edge object is not ported.
            d5 = -d5;
        }
        d5
    };

    let mut filled = [0.0; 4];
    callbacks.fill_four(behavior, &mut filled, dv, u_var3, iter);

    let ctx = iter.context();
    let d_var6 = iter.position(leading, ctx);
    let d_var5 = iter.edge_field(leading);

    StateExtract1 {
        distance: u_var4,
        dv,
        filled,
        position_delta: d_var6.abs() - d_var5.abs(),
        byte_flag: 0,
    }
}

/// Translate `FUN_180042e40`; returns the fourth double written by
/// `FUN_180043990`.
pub fn extract_state_2<I, C>(behavior: &C::Behavior, iter: &I, callbacks: &C) -> f64
where
    I: StateIterator,
    C: GapCallbacks,
{
    let leading = iter.leading_edge();
    let trailing = iter.trailing_edge();

    let u_var5 = if trailing == 0 {
        0.0
    } else {
        let ctx = iter.context();
        iter.position(leading, ctx) - iter.position(trailing, ctx)
    };

    let u_var2 = callbacks.distance_gap(behavior, leading, trailing);
    let mut local = [0.0; 4];
    callbacks.fill_four(behavior, &mut local, u_var5, u_var2, iter);
    local[3]
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeIter {
        leading: usize,
        trailing: usize,
        ctx: usize,
        flag: u8,
        pos_lead: f64,
        pos_trail: f64,
        edge_field: f64,
    }

    impl StateIterator for FakeIter {
        fn leading_edge(&self) -> usize {
            self.leading
        }
        fn trailing_edge(&self) -> usize {
            self.trailing
        }
        fn position(&self, edge: usize, _context: usize) -> f64 {
            if edge == self.leading {
                self.pos_lead
            } else {
                self.pos_trail
            }
        }
        fn context(&self) -> usize {
            self.ctx
        }
        fn flag_byte(&self) -> u8 {
            self.flag
        }
        fn edge_field(&self, _edge: usize) -> f64 {
            self.edge_field
        }
    }

    struct FakeCb;

    impl GapCallbacks for FakeCb {
        type Behavior = i32;
        fn distance_gap(&self, _b: &i32, _l: usize, _t: usize) -> f64 {
            10.0
        }
        fn relative_distance<I: StateIterator>(&self, _iter: &I, _b: &i32) -> f64 {
            20.0
        }
        fn fill_four<I: StateIterator>(
            &self,
            _b: &i32,
            out: &mut [f64; 4],
            _delta: f64,
            _gap_value: f64,
            _iter: &I,
        ) {
            out[0] = 1.0;
            out[1] = 2.0;
            out[2] = 3.0;
            out[3] = 4.0;
        }
    }

    fn iter(flag: u8, trailing: usize) -> FakeIter {
        FakeIter {
            leading: 1,
            trailing,
            ctx: 0,
            flag,
            pos_lead: 5.0,
            pos_trail: 2.0,
            edge_field: 7.0,
        }
    }

    #[test]
    fn sign_flip_uses_the_iterator_flag_byte() {
        let out = extract_state_1(&0, &iter(1, 2), &FakeCb);
        assert!((out.dv + 3.0).abs() < 1e-12);
    }

    #[test]
    fn no_sign_flip_when_flag_clear() {
        let out = extract_state_1(&0, &iter(0, 2), &FakeCb);
        assert!((out.dv - 3.0).abs() < 1e-12);
    }

    #[test]
    fn zero_trailing_edge_branch() {
        let out = extract_state_1(&0, &iter(0, 0), &FakeCb);
        assert_eq!(out.dv, 0.0);
        assert!((out.position_delta - (5.0_f64.abs() - 7.0_f64.abs())).abs() < 1e-12);
    }

    #[test]
    fn output_layout_state_1() {
        let out = extract_state_1(&0, &iter(0, 2), &FakeCb);
        assert_eq!(out.distance, 20.0);
        assert_eq!(out.filled, [1.0, 2.0, 3.0, 4.0]);
        assert_eq!(out.byte_flag, 0);
    }

    #[test]
    fn output_layout_state_2() {
        assert_eq!(extract_state_2(&0, &iter(0, 2), &FakeCb), 4.0);
    }
}
