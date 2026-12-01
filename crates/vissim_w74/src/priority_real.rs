//! Port of VISSIM 2027 Simulation.dll `CPriorityRuleSimulator::HandlePriorityTree`
//! (0x180172de0). Decompiled C is the source of truth; field meanings are UNPROVEN.
//!
//! Unported callees are injected:
//! - `FUN_180173050` (per-item gap evaluation) -> `eval` callback returning [`GapEval`].
//! - `FUN_18016f2c0(rule+400, 0)` (fired once if any item was blocked) -> return value.
//! - `FUN_18003b4b0(&local_60)` only frees the write-back vector; nothing to port.
//!
//! Note: the analysis doc places the f64 thresholds `+0xf0/+0xf8` on `CPriorityRule`;
//! the decompile reads them from each *conflict marker* (`puVar11[2]`). Rule `+0xf8`
//! is a pointer chain to the SC state instead.

/// Decision inputs read from `CPriorityRule`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PriorityRuleInput {
    /// `CPriorityRule::GetUseSCCondition()`.
    pub use_sc_condition: bool,
    /// `+0x100`. UNPROVEN: 0/1 select which SC states enable the rule.
    pub sc_condition: i32,
    /// `*(*(*(rule+0xf8)+0x98)+0x4f8)`. UNPROVEN: current signal-group state.
    pub sc_state: i32,
}

/// One entry (24 bytes) of the marker's `+0x110` vector. Only words 1 and 2 are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarkerItem {
    /// Word 0, passed to the evaluator. UNPROVEN: vehicle/leaf handle.
    pub key: u64,
    /// Word 1, overwritten with `GapEval::item_value` when blocked. UNPROVEN.
    pub value_08: u64,
    /// Word 2, overwritten via `GapEval::writes` (indexed). UNPROVEN.
    pub value_10: u64,
}

/// A conflict marker, in `GetConflictMarkers()` list order.
#[derive(Debug, Clone, PartialEq)]
pub struct ConflictMarker {
    /// `+0xf0`. UNPROVEN: threshold compared against `GapEval::gap_b`.
    pub threshold_f0: f64,
    /// `+0xf8`. UNPROVEN: threshold compared against `GapEval::gap_a`.
    pub threshold_f8: f64,
    /// `(*(marker+0x110))[3]`, passed to the evaluator. UNPROVEN.
    pub context: u64,
    /// `*(marker+0x110)` vector.
    pub items: Vec<MarkerItem>,
}

/// Output of `FUN_180173050` (stack layout `local_78..local_58`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GapEval {
    /// `local_78`. UNPROVEN.
    pub gap_a: f64,
    /// `local_70`. UNPROVEN.
    pub gap_b: f64,
    /// `local_68`.
    pub item_value: u64,
    /// `local_60..local_58`, 16-byte entries `{u32 index, pad, u64 value}`.
    pub writes: Vec<(u32, u64)>,
}

/// SC-condition gate at the top of `HandlePriorityTree`: `false` = early return.
pub fn sc_condition_allows(rule: &PriorityRuleInput) -> bool {
    if !rule.use_sc_condition {
        return true;
    }
    match rule.sc_condition {
        0 => rule.sc_state == 1,
        // `1 < (uint)(state - 2)` returns, so only states 2 and 3 pass.
        1 => (rule.sc_state.wrapping_sub(2) as u32) <= 1,
        _ => true,
    }
}

/// `HandlePriorityTree`. Returns `true` when the C++ would call
/// `FUN_18016f2c0(rule+400, 0)` (any item blocked); `false` on early return or none blocked.
// determinism: markers are a linked list walked head->next; items in vector order.
pub fn handle_priority_tree<F>(
    rule: &PriorityRuleInput,
    markers: &mut [ConflictMarker],
    mut eval: F,
) -> bool
where
    F: FnMut(&ConflictMarker, u64, u64) -> GapEval,
{
    if !sc_condition_allows(rule) {
        return false;
    }
    let mut any_blocked = false;
    for marker in markers.iter_mut() {
        for i in 0..marker.items.len() {
            let r = eval(marker, marker.context, marker.items[i].key);
            // NaN compares false -> not blocked, same as the C `<`.
            let blocked = r.gap_b < marker.threshold_f0 || r.gap_a < marker.threshold_f8;
            if blocked {
                marker.items[i].value_08 = r.item_value;
                for &(idx, value) in &r.writes {
                    // C++ calls a no-return range-error routine (FUN_1800f7f50).
                    let slot = marker
                        .items
                        .get_mut(idx as usize)
                        .expect("priority marker item index out of range");
                    slot.value_10 = value;
                }
            }
            any_blocked = blocked || any_blocked;
        }
    }
    any_blocked
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(use_sc: bool, cond: i32, state: i32) -> PriorityRuleInput {
        PriorityRuleInput {
            use_sc_condition: use_sc,
            sc_condition: cond,
            sc_state: state,
        }
    }

    fn item(key: u64) -> MarkerItem {
        MarkerItem {
            key,
            value_08: 0,
            value_10: 0,
        }
    }

    #[test]
    fn sc_gate() {
        assert!(sc_condition_allows(&rule(false, 0, 99)));
        assert!(sc_condition_allows(&rule(true, 0, 1)));
        assert!(!sc_condition_allows(&rule(true, 0, 2)));
        for s in [-1, 0, 1, 4, i32::MIN] {
            assert!(!sc_condition_allows(&rule(true, 1, s)), "state {s}");
        }
        assert!(sc_condition_allows(&rule(true, 1, 2)));
        assert!(sc_condition_allows(&rule(true, 1, 3)));
        assert!(sc_condition_allows(&rule(true, 7, 0)));
    }

    #[test]
    fn blocked_items_write_back() {
        let mut markers = vec![ConflictMarker {
            threshold_f0: 5.0,
            threshold_f8: 2.0,
            context: 42,
            items: vec![item(10), item(11)],
        }];
        let fired = handle_priority_tree(&rule(false, 0, 0), &mut markers, |_, ctx, key| {
            assert_eq!(ctx, 42);
            if key == 10 {
                GapEval {
                    gap_a: 3.0,
                    gap_b: 4.0,
                    item_value: 7,
                    writes: vec![(1, 99)],
                }
            } else {
                GapEval {
                    gap_a: 3.0,
                    gap_b: 6.0,
                    item_value: 8,
                    writes: vec![(0, 55)],
                }
            }
        });
        assert!(fired);
        // key 10 blocked (4 < 5): word1 = 7, item[1].word2 = 99. key 11 free: untouched.
        assert_eq!(
            markers[0].items[0],
            MarkerItem {
                key: 10,
                value_08: 7,
                value_10: 0
            }
        );
        assert_eq!(
            markers[0].items[1],
            MarkerItem {
                key: 11,
                value_08: 0,
                value_10: 99
            }
        );
    }

    #[test]
    fn none_blocked_or_gated() {
        let mk = || {
            vec![ConflictMarker {
                threshold_f0: 1.0,
                threshold_f8: 1.0,
                context: 0,
                items: vec![item(1)],
            }]
        };
        let free = |_: &ConflictMarker, _, _| GapEval {
            gap_a: 1.0,
            gap_b: f64::NAN,
            ..Default::default()
        };
        assert!(!handle_priority_tree(&rule(false, 0, 0), &mut mk(), free));
        let mut called = false;
        assert!(!handle_priority_tree(
            &rule(true, 0, 0),
            &mut mk(),
            |_, _, _| {
                called = true;
                GapEval::default()
            }
        ));
        assert!(!called);
    }

    #[test]
    #[should_panic]
    fn out_of_range_write_aborts() {
        let mut markers = vec![ConflictMarker {
            threshold_f0: 1.0,
            threshold_f8: 1.0,
            context: 0,
            items: vec![item(1)],
        }];
        handle_priority_tree(&rule(false, 0, 0), &mut markers, |_, _, _| GapEval {
            gap_a: 0.0,
            gap_b: 0.0,
            item_value: 0,
            writes: vec![(1, 0)],
        });
    }
}
