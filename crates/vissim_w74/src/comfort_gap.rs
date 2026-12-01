//! Port of VISSIM 2027 Simulation.dll W74 vtable slots 6 (0x1800430a0) and
//! 12 (0x180043cc0): comfort-gap threshold setup and thin unpacker.
//!
//! The unported network/comfort-gap builders are injected through traits.

/// Builder replacing `FUN_180043d80`.
pub trait ComfortGapBuilder {
    /// `time_gap` is the double passed by the original (1.4); `leading_context`
    /// is the pointer/handle at `*param_3`.
    fn build(
        &self,
        time_gap: f64,
        leading_context: usize,
        speed_limit: f64,
        threshold_first: f64,
        threshold_second: f64,
    ) -> ([u8; 264], f64);
}

impl<F> ComfortGapBuilder for F
where
    F: Fn(f64, usize, f64, f64, f64) -> ([u8; 264], f64),
{
    fn build(
        &self,
        time_gap: f64,
        leading_context: usize,
        speed_limit: f64,
        threshold_first: f64,
        threshold_second: f64,
    ) -> ([u8; 264], f64) {
        self(
            time_gap,
            leading_context,
            speed_limit,
            threshold_first,
            threshold_second,
        )
    }
}

/// Mover replacing `FUN_180007b50`.
pub trait RecordMover {
    fn move_record(&self, dst: &mut [u8], src: &[u8; 264]);
}

impl<F> RecordMover for F
where
    F: Fn(&mut [u8], &[u8; 264]),
{
    fn move_record(&self, dst: &mut [u8], src: &[u8; 264]) {
        self(dst, src)
    }
}

/// Wrapper replacing `FUN_180043cf0`.
pub trait ComfortGapWrapper {
    fn wrap(&self, leading: usize, second: usize, context: usize) -> [u8; 264];
}

impl<F> ComfortGapWrapper for F
where
    F: Fn(usize, usize, usize) -> [u8; 264],
{
    fn wrap(&self, leading: usize, second: usize, context: usize) -> [u8; 264] {
        self(leading, second, context)
    }
}

/// Translate `FUN_1800430a0` (vtable slot 6).
pub fn slot6<B, M>(
    behavior_flag: bool,
    vehicle_value: f64,
    speed: f64,
    speed_limit: f64,
    leading_context: usize,
    builder: &B,
    mover: &M,
) -> [u8; 0x118]
where
    B: ComfortGapBuilder,
    M: RecordMover,
{
    let value = if behavior_flag { vehicle_value } else { 0.5 };
    let first = value * 0.4;
    let mut second = first;
    if 1.4 <= speed {
        second = first + 0.5 + speed * 0.1;
    }

    // 0x66666666 is the low 32 bits of the double 1.4 (0x3FF6666666666666).
    let (buffer, trailing) = builder.build(1.4, leading_context, speed_limit, first, second);

    let mut out = [0u8; 0x118];
    out[0] = 0;
    mover.move_record(&mut out[8..8 + 264], &buffer);
    out[0x110..0x118].copy_from_slice(&trailing.to_le_bytes());
    out
}

/// Translate `FUN_180043cc0` (vtable slot 12): thin unpacker.
pub fn slot12<W>(
    _behavior_context: usize,
    param3: &[usize],
    param4: usize,
    wrapper: &W,
) -> [u8; 264]
where
    W: ComfortGapWrapper,
{
    wrapper.wrap(param3[0], param3[1], param4)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct FakeBuilder {
        calls: RefCell<Vec<(f64, usize, f64, f64, f64)>>,
    }

    impl ComfortGapBuilder for FakeBuilder {
        fn build(
            &self,
            time_gap: f64,
            leading_context: usize,
            speed_limit: f64,
            threshold_first: f64,
            threshold_second: f64,
        ) -> ([u8; 264], f64) {
            self.calls.borrow_mut().push((
                time_gap,
                leading_context,
                speed_limit,
                threshold_first,
                threshold_second,
            ));
            let mut buf = [0u8; 264];
            buf[0] = 0xAB;
            (buf, 12.5)
        }
    }

    struct FakeMover;

    impl RecordMover for FakeMover {
        fn move_record(&self, dst: &mut [u8], src: &[u8; 264]) {
            dst.copy_from_slice(src);
        }
    }

    #[derive(Default)]
    struct FakeWrapper {
        calls: RefCell<Vec<(usize, usize, usize)>>,
    }

    impl ComfortGapWrapper for FakeWrapper {
        fn wrap(&self, leading: usize, second: usize, context: usize) -> [u8; 264] {
            self.calls.borrow_mut().push((leading, second, context));
            let mut buf = [0u8; 264];
            buf[0] = 0xCD;
            buf[1] = (leading & 0xFF) as u8;
            buf
        }
    }

    #[test]
    fn slot6_threshold_branch_without_speed_uses_equal_thresholds() {
        let builder = FakeBuilder::default();
        let mover = FakeMover;
        let out = slot6(false, 9.0, 1.0, 7.0, 42, &builder, &mover);
        assert_eq!(out[0], 0);
        assert_eq!(out[8], 0xAB);
        let trailing = f64::from_le_bytes(out[0x110..0x118].try_into().unwrap());
        assert_eq!(trailing, 12.5);
        let calls = builder.calls.borrow();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, 1.4);
        assert_eq!(calls[0].1, 42);
        assert!((calls[0].3 - 0.2).abs() < 1e-12);
        assert!((calls[0].4 - 0.2).abs() < 1e-12);
    }

    #[test]
    fn slot6_threshold_branch_with_speed_adds_terms() {
        let builder = FakeBuilder::default();
        let mover = FakeMover;
        let out = slot6(true, 2.5, 2.0, 7.0, 0, &builder, &mover);
        let calls = builder.calls.borrow();
        assert!((calls[0].3 - 1.0).abs() < 1e-12);
        assert!((calls[0].4 - 1.7).abs() < 1e-12);
        assert_eq!(out[8], 0xAB);
    }

    #[test]
    fn slot6_behavior_flag_selects_vehicle_value() {
        let builder = FakeBuilder::default();
        let mover = FakeMover;
        slot6(false, 2.5, 2.0, 7.0, 0, &builder, &mover);
        let calls = builder.calls.borrow();
        assert!((calls[0].3 - 0.2).abs() < 1e-12);
    }

    #[test]
    fn slot6_record_placement_and_trailing() {
        let builder = FakeBuilder::default();
        let mover = FakeMover;
        let out = slot6(false, 0.5, 0.0, 0.0, 0, &builder, &mover);
        assert_eq!(out[0], 0);
        assert_eq!(out[8], 0xAB);
    }

    #[test]
    fn slot12_forwards_arguments() {
        let wrapper = FakeWrapper::default();
        let out = slot12(0, &[11, 22], 33, &wrapper);
        assert_eq!(out[0], 0xCD);
        assert_eq!(out[1], 11);
        let calls = wrapper.calls.borrow();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0], (11, 22, 33));
    }
}
