//! Deterministic validation checks for the priority-rule / conflict-area model.
//!
//! Not recovered from the binary: invariants a minor-road vehicle at a priority rule must
//! hold, built only from [`crate::priority_real`], [`crate::conflict_gap`] and
//! [`crate::conflict_handlers`].
//! ASSUMPTION: the marker thresholds (+0xf0/+0xf8) act as the critical gap (s) and
//! `GapEval::gap_a`/`gap_b` as the major-road time gap (s) to the conflict point.

use crate::conflict_gap::{
    CheckGapInput, ConflictAreaResult, CrossingInput, CrossingState, LaneConflictType,
    check_conflict_area_gap, handle_crossing,
};
use crate::conflict_handlers::{BlockingVehicle, CrossingRowInput, handle_crossing_with_right_of_way};
use crate::priority_real::{ConflictMarker, GapEval, MarkerItem, PriorityRuleInput, handle_priority_tree};

/// SC condition off, so `handle_priority_tree` always evaluates its markers.
const ALWAYS_ON: PriorityRuleInput = PriorityRuleInput {
    use_sc_condition: false,
    sc_condition: 0,
    sc_state: 0,
};

/// `true` when the minor vehicle must yield: any major time gap is below `critical_gap`.
/// The decompile compares with a strict `<`, so a gap equal to the critical gap is accepted.
pub fn minor_yields(critical_gap: f64, major_gaps: &[f64]) -> bool {
    let mut markers = [ConflictMarker {
        threshold_f0: critical_gap,
        threshold_f8: critical_gap,
        context: 0,
        items: (0..major_gaps.len() as u64)
            .map(|key| MarkerItem {
                key,
                value_08: 0,
                value_10: 0,
            })
            .collect(),
    }];
    handle_priority_tree(&ALWAYS_ON, &mut markers, |_, _, key| {
        let g = major_gaps[key as usize];
        GapEval {
            gap_a: g,
            gap_b: g,
            ..Default::default()
        }
    })
}

fn never() -> ConflictAreaResult {
    unreachable!("only the crossing path is dispatched")
}

/// Conflict-area check for the queue head: blocked while `blocker = (id, remaining s)` is
/// still inside. Routed `CheckConflictAreaGap` -> crossing state 3 -> `HandleCrossingWithRightOfWay`.
pub fn conflict_area_free(blocker: Option<(usize, f64)>, diagnostics: &mut Vec<String>) -> bool {
    let input = CheckGapInput {
        conflict_type: LaneConflictType::Crossing,
        // Foe on the first link: other key (2) != own key (1), so the crossing handler runs.
        conflict_vehicle_link: 1,
        links: [1, 2],
        link_keys: [1, 2],
        own_key: 1,
    };
    let row = CrossingRowInput {
        slot_0x08: false,
        slot_0x10: false,
        slot_0x18: false,
        blocking_vehicle: blocker.map(|(id, remaining)| BlockingVehicle {
            description: format!("minor {id}"),
            f64_0x20: remaining,
        }),
        slot_0x28: 0.0,
    };
    let crossing = || {
        handle_crossing(
            &CrossingInput {
                state: CrossingState::S3,
                own_vehicle_f64_0x40: 0.0,
                f64_0x18: 0.0,
            },
            || {
                let r = handle_crossing_with_right_of_way(&row, Some(diagnostics));
                ConflictAreaResult {
                    may_proceed: r.flag,
                    flag_0x10: false,
                    gap: r.gap_0x18,
                }
            },
            never,
        )
    };
    check_conflict_area_gap(&input, crossing, never, never)
        .expect("conflict vehicle link is one of the lane-conflict links")
        .may_proceed
}

/// One minor approach queued at a single conflict point with a major stream.
#[derive(Debug, Clone, PartialEq)]
pub struct QueueConfig {
    /// Critical gap (s), written to both marker thresholds.
    pub critical_gap: f64,
    /// Time (s) a minor vehicle occupies the conflict area after entering it.
    pub follow_up: f64,
    /// Time (s) a major vehicle still counts after reaching the conflict point.
    pub clear_time: f64,
    /// Major-road arrival times (s) at the conflict point.
    pub major_arrivals: Vec<f64>,
    pub minor_count: usize,
    pub dt: f64,
    pub max_steps: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct QueueRun {
    /// Conflict-area entry time (s) of each minor vehicle, in queue order.
    pub departures: Vec<f64>,
    pub diagnostics: Vec<String>,
}

/// First invariant broken.
#[derive(Debug, Clone, PartialEq)]
pub enum Violation {
    /// Only `served` of `total` minor vehicles entered within `steps` steps.
    Deadlock { served: usize, total: usize, steps: usize },
    /// Two runs of the same config differed.
    NonDeterministic,
}

/// Each step the queue head enters when the area is free and no major gap is below critical.
pub fn run_queue(cfg: &QueueConfig) -> QueueRun {
    let mut run = QueueRun {
        departures: Vec::new(),
        diagnostics: Vec::new(),
    };
    for step in 0..cfg.max_steps {
        if run.departures.len() == cfg.minor_count {
            break;
        }
        // Integer step count: no drift from repeated `t += dt`.
        let t = step as f64 * cfg.dt;
        let gaps: Vec<f64> = cfg
            .major_arrivals
            .iter()
            .filter(|&&a| a > t - cfg.clear_time)
            .map(|&a| a - t)
            .collect();
        let blocker = run
            .departures
            .last()
            .map(|&d| (run.departures.len() - 1, cfg.follow_up - (t - d)))
            .filter(|&(_, remaining)| remaining > 0.0);
        if conflict_area_free(blocker, &mut run.diagnostics) && !minor_yields(cfg.critical_gap, &gaps) {
            run.departures.push(t);
        }
    }
    run
}

/// Every minor vehicle enters the conflict area within `max_steps`.
pub fn check_no_deadlock(cfg: &QueueConfig) -> Result<QueueRun, Violation> {
    let run = run_queue(cfg);
    if run.departures.len() < cfg.minor_count {
        return Err(Violation::Deadlock {
            served: run.departures.len(),
            total: cfg.minor_count,
            steps: cfg.max_steps,
        });
    }
    Ok(run)
}

/// Two runs of `cfg` agree bit for bit.
pub fn check_deterministic(cfg: &QueueConfig) -> Result<QueueRun, Violation> {
    let (a, b) = (run_queue(cfg), run_queue(cfg));
    let bits = |r: &QueueRun| r.departures.iter().map(|d| d.to_bits()).collect::<Vec<_>>();
    if bits(&a) != bits(&b) || a.diagnostics != b.diagnostics {
        return Err(Violation::NonDeterministic);
    }
    Ok(a)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Marker threshold used by the `full_model` / `sumo_adapters` priority fixtures.
    const CRITICAL_GAP: f64 = 2.0;

    fn cfg(major_arrivals: Vec<f64>, max_steps: usize) -> QueueConfig {
        QueueConfig {
            critical_gap: CRITICAL_GAP,
            follow_up: 2.0,
            clear_time: 1.0,
            major_arrivals,
            minor_count: 5,
            // Binary-exact step, so boundary comparisons are exact.
            dt: 0.5,
            max_steps,
        }
    }

    #[test]
    fn yields_below_critical_gap() {
        assert!(minor_yields(CRITICAL_GAP, &[1.9]));
        assert!(minor_yields(CRITICAL_GAP, &[0.0]));
        // Major vehicle already at/inside the conflict point.
        assert!(minor_yields(CRITICAL_GAP, &[-0.5]));
        // Any one short gap blocks.
        assert!(minor_yields(CRITICAL_GAP, &[5.0, 1.0]));
    }

    #[test]
    fn proceeds_at_or_above_critical_gap() {
        assert!(!minor_yields(CRITICAL_GAP, &[2.1]));
        assert!(!minor_yields(CRITICAL_GAP, &[CRITICAL_GAP]));
        assert!(!minor_yields(CRITICAL_GAP, &[3.0, 10.0]));
        assert!(!minor_yields(CRITICAL_GAP, &[]));
    }

    #[test]
    fn conflict_area_blocks_while_occupied() {
        let mut d = Vec::new();
        assert!(conflict_area_free(None, &mut d));
        assert!(!conflict_area_free(Some((0, 1.0)), &mut d));
        assert_eq!(
            d,
            [
                "No blocking conflicting vehicle",
                "Conflicting minor 0 blocks or can't/won't stop"
            ]
        );
    }

    #[test]
    fn queue_drains_after_major_platoon() {
        // Majors every 1 s until 3 s (gaps < 2 s); free from 4 s, then one per follow-up.
        let run = check_no_deadlock(&cfg(vec![0.0, 1.0, 2.0, 3.0], 100)).unwrap();
        assert_eq!(run.departures, [4.0, 6.0, 8.0, 10.0, 12.0]);
    }

    #[test]
    fn queue_uses_gap_equal_to_critical() {
        // t=4: next major at 6 is exactly 2 s away -> accepted; t=6 blocked until 8.
        let run = check_no_deadlock(&cfg(vec![0.0, 1.0, 6.0, 7.0], 100)).unwrap();
        assert_eq!(run.departures, [2.0, 4.0, 8.0, 10.0, 12.0]);
    }

    #[test]
    fn deadlock_is_reported() {
        let dense = (0..100u32).map(f64::from).collect();
        assert_eq!(
            check_no_deadlock(&cfg(dense, 20)),
            Err(Violation::Deadlock {
                served: 0,
                total: 5,
                steps: 20
            })
        );
    }

    #[test]
    fn two_runs_identical() {
        let run = check_deterministic(&cfg(vec![0.0, 1.0, 6.0, 7.0], 100)).unwrap();
        assert_eq!(run.departures.len(), 5);
        assert!(!run.diagnostics.is_empty());
    }
}
