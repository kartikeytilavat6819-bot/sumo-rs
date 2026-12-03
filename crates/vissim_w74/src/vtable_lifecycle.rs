//! Port of FUN_180034ad0, FUN_180043060 and FUN_180040310: W74 vtable slots 0, 4 and 5.
//!
//! `CWiedemann74InteractionModel` vtable is at 0x18046dce0 (`decomp/Simulation/clean/w74_vtable.md`,
//! recovered from `ICarFollowingModel::Create`, 0x18003faa0). Slots 0/4/5 were read from the
//! decompile AND the disassembly (`D:\ptv-re\scripts\disasm.py bin/Simulation.dll`), because the
//! Ghidra pseudocode of the two thunks drops their register/stack arguments.
//!
//! | slot | function | what it is | fields written | decompile file |
//! |---|---|---|---|---|
//! | 0 | `0x180034ad0` | scalar deleting destructor, shared base slot. `if (flags & 1) operator delete(this, 0x10)` (call 0x1803f0b00, edx=0x10); returns `this`. No member is touched. | none | `Simulation/functions/0x180034ad0.c` |
//! | 4 | `0x180043060` | pure thunk (shared W74/W99): forwards `(this, out, a3, a4, a5, a6, a7:i32)` unchanged to `FUN_180042c00` and returns `out` (rdx). Not a lifecycle/reset: it is the "approximate acceleration" wrapper. | none itself; callee writes `*out` | `Simulation/functions/0x180043060.c` (+ `0x180042c00.c`) |
//! | 5 | `0x180040310` | pure thunk (shared W74/W99/CACC): calls `FUN_1801dada0(out, a3, a4, a5:f64, this)` (rcx=rdx, rdx=r8, r8=r9, xmm3=stack arg, [rsp+0x20]=rcx) and returns `out`. | none itself; callee writes `*out` | `Simulation/functions/0x180040310.c` (+ `0x1801dada0.c`) |
//!
//! Object layout (from the `local_98`/`local_90` stack object built in `0x1801dc9e0`):
//! `+0x00` vtable pointer, `+0x08` `CDrivingBehavior*`; size 0x10 (the `0x10` passed to delete).
//! There is no state to initialise or reset, so the lifecycle slots are stateless: "reset" is the
//! identity and repeated calls leave the object unchanged.
//!
//! shortcut: the bodies of `FUN_180042c00` (slot 4) and `FUN_1801dada0` (slot 5) are not ported
//! here (they need the trajectory/vtable-slot-12 machinery); the thunks take the callee as a
//! closure so `0x180042c00`/`0x1801dada0` can be plugged in when ported.

/// Vtable address of `CWiedemann74InteractionModel`.
pub const W74_VTABLE: u64 = 0x1_8046_dce0;
/// Size passed to `operator delete` by slot 0.
pub const W74_OBJECT_SIZE: usize = 0x10;

/// The 0x10-byte W74 model object: vptr at +0, `CDrivingBehavior*` at +8.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct W74Object {
    pub vptr: u64,
    pub behavior: u64,
}

impl W74Object {
    pub fn new(behavior: u64) -> Self {
        Self { vptr: W74_VTABLE, behavior }
    }
}

/// What slot 0 asked the allocator to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeleteOutcome {
    /// `Some(size)` when `operator delete(this, size)` was called.
    pub freed_size: Option<usize>,
}

/// Translate `FUN_180034ad0` (slot 0). Only the low byte of `flags` (`dl`) is tested.
pub fn slot0(_this: &W74Object, flags: u64) -> DeleteOutcome {
    if flags & 1 != 0 {
        DeleteOutcome { freed_size: Some(W74_OBJECT_SIZE) }
    } else {
        DeleteOutcome { freed_size: None }
    }
}

/// Translate `FUN_180043060` (slot 4): tail-forward to `FUN_180042c00`, return `out`.
pub fn slot4<O, A3, A4, A5, A6, R>(
    this: &W74Object,
    out: O,
    a3: A3,
    a4: A4,
    a5: A5,
    a6: A6,
    a7: i32,
    callee_180042c00: impl FnOnce(&W74Object, &mut O, A3, A4, A5, A6, i32) -> R,
) -> O {
    let mut out = out;
    callee_180042c00(this, &mut out, a3, a4, a5, a6, a7);
    out
}

/// Translate `FUN_180040310` (slot 5): `FUN_1801dada0(out, a3, a4, a5, this)`, return `out`.
pub fn slot5<O, A3, A4, R>(
    this: &W74Object,
    out: O,
    a3: A3,
    a4: A4,
    a5: f64,
    callee_1801dada0: impl FnOnce(&mut O, A3, A4, f64, &W74Object) -> R,
) -> O {
    let mut out = out;
    callee_1801dada0(&mut out, a3, a4, a5, this);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obj() -> W74Object {
        W74Object::new(0xdead_beef)
    }

    // ---- slot 0 ----
    #[test]
    fn slot0_flag_bit0_frees_0x10_bytes() {
        assert_eq!(slot0(&obj(), 1).freed_size, Some(0x10));
        assert_eq!(slot0(&obj(), 3).freed_size, Some(0x10));
    }

    #[test]
    fn slot0_flag_clear_does_not_free_and_only_low_byte_counts() {
        assert_eq!(slot0(&obj(), 0).freed_size, None);
        assert_eq!(slot0(&obj(), 0xfe).freed_size, None);
    }

    #[test]
    fn slot0_leaves_object_unchanged_and_is_idempotent() {
        let o = obj();
        let before = o;
        let a = slot0(&o, 1);
        let b = slot0(&o, 1);
        assert_eq!(a, b);
        assert_eq!(o, before);
        assert_eq!(o.vptr, 0x18046dce0);
        assert_eq!(std::mem::size_of::<W74Object>(), W74_OBJECT_SIZE);
    }

    // ---- slot 4 ----
    #[test]
    fn slot4_forwards_all_arguments_unchanged() {
        let mut seen = None;
        let o = obj();
        slot4(&o, 0u32, 1.5f64, 2u8, 3i64, 4i16, -7, |t, _out, a3, a4, a5, a6, a7| {
            seen = Some((*t, a3, a4, a5, a6, a7));
        });
        assert_eq!(seen, Some((o, 1.5, 2, 3, 4, -7)));
    }

    #[test]
    fn slot4_returns_out_buffer_as_written_by_callee() {
        let r = slot4(&obj(), [0.0f64; 2], (), (), (), (), 0, |_, out, _, _, _, _, _| {
            out[0] = 9.0;
            out[1] = -1.0;
        });
        assert_eq!(r, [9.0, -1.0]);
    }

    #[test]
    fn slot4_does_not_modify_object_and_repeats_identically() {
        let o = obj();
        let call = || slot4(&o, 0i32, (), (), (), (), 5, |_, out, _, _, _, _, a7| *out = a7 * 2);
        assert_eq!(call(), 10);
        assert_eq!(call(), 10);
        assert_eq!(o, obj());
    }

    // ---- slot 5 ----
    #[test]
    fn slot5_reorders_arguments_like_the_thunk() {
        let mut seen = None;
        let o = obj();
        slot5(&o, 0u8, "a3", "a4", 2.5, |_out, a3, a4, a5, t| {
            seen = Some((a3, a4, a5, *t));
        });
        assert_eq!(seen, Some(("a3", "a4", 2.5, o)));
    }

    #[test]
    fn slot5_returns_out_buffer_as_written_by_callee() {
        let r = slot5(&obj(), 0.0f64, (), (), 7.0, |out, _, _, a5, _| *out = a5);
        assert_eq!(r, 7.0);
    }

    #[test]
    fn slot5_does_not_modify_object_and_repeats_identically() {
        let o = obj();
        let call = || slot5(&o, 0i32, (), (), 1.0, |out, _, _, _, t| *out = t.behavior as i32);
        assert_eq!(call(), call());
        assert_eq!(o, obj());
    }
}
