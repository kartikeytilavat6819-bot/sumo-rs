//! Project1 signalized controller (Proj1.VAP + its PUA, embedded verbatim in
//! `src/vap.rs`) run through the public signal API (`parse_vap` / `parse_pua`
//! -> `SignalEngine::vap` -> `step`) for two full cycles on empty approaches.
//!
//! With idle detectors (no calls, every headway long enough to gap out) the
//! program cycles stage 2+6 -> 4 -> 8 -> 2+6 with a 55 s period, plus 0.1 s whenever an
//! intergreen reads 1 ulp short on Vissim's SimSec clock (here the second 2->4, see vap_timing_gap.md):
//! - K2/K6 gap out at min green (5 s; recall calls on 4/8 are the conflicting call),
//! - K4 waits intergreen 2->4 (5 s) plus the 4 s LPI timer, K8 another 4 s
//!   (it shares the LPI timer, which K4 resets),
//! - K4/K8 run to max green (K8 32 s; K4 is held until its barrier partner K8 maxes out),
//! - K2/K6 return after intergreen 4->2 / 8->6 (5 s).
//!
//! All times below are controller ticks (VAP_Frequency 10, so 1 tick = 0.1 s).

use std::collections::BTreeMap;

use vissim_w74::signal_engine::{EngineInputs, EngineOutput, SignalEngine};
use vissim_w74::vap::SignalDisplay::{self, Amber, Green, Red};
use vissim_w74::vap::{Pua, parse_pua, parse_vap};
use vissim_w74::vap_runtime::{ControllerConfig, DetectorInput, SgTiming};

/// The Proj1 sample kept verbatim in vap.rs, whose `fixtures` module is
/// test-private; read it from the source text instead.
fn fixture(name: &str) -> &'static str {
    let src = include_str!("../src/vap.rs");
    let head = format!("pub const {name}: &str = r##\"");
    let body = &src[src.find(&head).expect("fixture in vap.rs") + head.len()..];
    &body[..body.find("\"##").expect("fixture end")]
}

const FREQ: u32 = 10;
const AMBER: f64 = 3.0;
const MIN_GREEN: f64 = 5.0;
/// Two full 55 s cycles plus the start of the third.
const TICKS: u32 = 1200;
const PORTS: [u32; 8] = [11, 21, 31, 41, 51, 61, 71, 81];

fn ticks(seconds: f64) -> u32 {
    (seconds * FREQ as f64).round() as u32
}

fn config() -> ControllerConfig {
    let timing = SgTiming {
        amber: AMBER,
        red_amber: 0.0,
        min_green: MIN_GREEN,
        min_red: 0.0,
    };
    ControllerConfig {
        timings: (1..=8).map(|n| (n, timing)).collect(),
        detectors: PORTS.into_iter().collect(),
    }
}

/// Empty approaches: headway 10 s (Headway10 = 100 > MINGAP10 = 30), no occupancy.
fn idle_detectors() -> BTreeMap<u32, DetectorInput> {
    PORTS
        .iter()
        .map(|&p| {
            let d = DetectorInput {
                headway: 10.0,
                ..DetectorInput::default()
            };
            (p, d)
        })
        .collect()
}

/// Parse the program from text and step a fresh engine for `TICKS` ticks.
fn run_project1() -> (Pua, Vec<EngineOutput>) {
    let program = parse_vap(fixture("PROJ1_VAP")).expect("Proj1.VAP parses");
    let pua = parse_pua(fixture("PROJ1_PUA")).expect("Proj1 PUA parses");
    let mut engine = SignalEngine::vap(&program, pua.clone(), config()).expect("engine builds");
    let detectors = idle_detectors();
    let out = (1..=TICKS)
        .map(|k| {
            let inputs = EngineInputs {
                time: k as f64 / FREQ as f64,
                detectors: detectors.clone(),
                ..EngineInputs::default()
            };
            let o = engine.step(&inputs).expect("engine step");
            assert_eq!(o.time, k as f64 / FREQ as f64, "tick {k}");
            assert_eq!(o.states.len(), 8, "tick {k}");
            o
        })
        .collect();
    (pua, out)
}

/// One display period of a signal group: shown from tick `start` (inclusive) to
/// tick `end` (exclusive); `None` while still shown at the end of the run.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Interval {
    display: SignalDisplay,
    start: u32,
    end: Option<u32>,
}

impl Interval {
    fn len(&self) -> Option<u32> {
        self.end.map(|e| e - self.start)
    }
}

fn iv(display: SignalDisplay, start: u32, end: Option<u32>) -> Interval {
    Interval {
        display,
        start,
        end,
    }
}

/// Display periods of `sg`. The first period starts at tick 1, the first frame
/// that shows the starting stage displays (checked separately against frame 1).
fn intervals(out: &[EngineOutput], sg: u32) -> Vec<Interval> {
    let mut res: Vec<Interval> = Vec::new();
    for (idx, frame) in out.iter().enumerate() {
        let tick = idx as u32 + 1;
        let d = frame.states[&sg];
        match res.last_mut() {
            None => res.push(iv(d, tick, None)),
            Some(last) if last.display == d => {}
            Some(last) => {
                last.end = Some(tick);
                res.push(iv(d, tick, None));
            }
        }
    }
    res
}

/// Ticks at which `sg` turns green after the start.
fn green_onsets(out: &[EngineOutput], sg: u32) -> Vec<u32> {
    intervals(out, sg)
        .into_iter()
        .filter(|i| i.display == Green && i.start > 1)
        .map(|i| i.start)
        .collect()
}

/// Intergreen (seconds) from `from` to `to`, `None` for compatible groups (-127).
fn intergreen(pua: &Pua, from: u32, to: u32) -> Option<i32> {
    let idx = |n: u32| {
        pua.signal_groups
            .iter()
            .position(|g| g.number == n)
            .expect("signal group in PUA")
    };
    let m = pua.intergreen.as_ref().expect("Proj1 PUA has $IGM");
    let v = m[idx(from)][idx(to)];
    (v != -127).then_some(v)
}

#[test]
fn project1_full_cycle_display_timeline() {
    let (_, out) = run_project1();

    // Frame 1 shows the starting stages 2 and 6, so tick-1 periods are exact.
    for g in 1..=8 {
        let want = if g == 2 || g == 6 { Green } else { Red };
        assert_eq!(out[0].states[&g], want, "sg {g} at tick 1");
    }

    let k26 = vec![
        iv(Green, 1, Some(51)),
        iv(Amber, 51, Some(81)),
        iv(Red, 81, Some(551)),
        iv(Green, 551, Some(601)),
        iv(Amber, 601, Some(631)),
        // 2/6 red from 63.1 s: the 2->4 clearance reads 65.1 - 63.1 = 1.999999999999993 s < 2 s on
        // SimSec at tick 651, so the second cycle runs 0.1 s late from K4 on (55.1 s).
        iv(Red, 631, Some(1102)),
        iv(Green, 1102, Some(1152)),
        iv(Amber, 1152, Some(1182)),
        iv(Red, 1182, None),
    ];
    let k4 = vec![
        iv(Red, 1, Some(141)),
        iv(Green, 141, Some(501)),
        iv(Amber, 501, Some(531)),
        iv(Red, 531, Some(692)),
        iv(Green, 692, Some(1052)),
        iv(Amber, 1052, Some(1082)),
        iv(Red, 1082, None),
    ];
    let k8 = vec![
        iv(Red, 1, Some(181)),
        iv(Green, 181, Some(501)),
        iv(Amber, 501, Some(531)),
        iv(Red, 531, Some(732)),
        iv(Green, 732, Some(1052)),
        iv(Amber, 1052, Some(1082)),
        iv(Red, 1082, None),
    ];
    assert_eq!(intervals(&out, 2), k26, "K2");
    assert_eq!(intervals(&out, 6), k26, "K6");
    assert_eq!(intervals(&out, 4), k4, "K4");
    assert_eq!(intervals(&out, 8), k8, "K8");
    // Left turns 1, 3, 5, 7 have no recall and no calls: never served.
    for g in [1, 3, 5, 7] {
        assert_eq!(intervals(&out, g), vec![iv(Red, 1, None)], "K{g}");
    }
}

#[test]
fn project1_stage_order_and_cycle_length() {
    let (_, out) = run_project1();

    // Green onsets grouped by tick: stage order 2+6 -> 4 -> 8 -> 2+6 -> 4 -> 8 -> 2+6.
    let mut onsets: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for g in 1..=8 {
        for t in green_onsets(&out, g) {
            onsets.entry(t).or_default().push(g);
        }
    }
    let order: Vec<(u32, Vec<u32>)> = onsets.into_iter().collect();
    assert_eq!(
        order,
        vec![
            (141, vec![4]),
            (181, vec![8]),
            (551, vec![2, 6]),
            (692, vec![4]),
            (732, vec![8]),
            (1102, vec![2, 6]),
        ]
    );

    // Cycle length 55 s + the 0.1 s SimSec clearance tick (see the K2 timeline) for every served stage.
    let cycle = ticks(55.1);
    for g in [2, 4, 6, 8] {
        let on = green_onsets(&out, g);
        for w in on.windows(2) {
            assert_eq!(w[1] - w[0], cycle, "K{g} cycle");
        }
    }
    // Barrier partners 2/6 and 4/8 end green together.
    for (a, b) in [(2, 6), (4, 8)] {
        let ends = |g| {
            intervals(&out, g)
                .into_iter()
                .filter(|i| i.display == Amber)
                .map(|i| i.start)
                .collect::<Vec<_>>()
        };
        assert_eq!(ends(a), ends(b), "K{a}/K{b} green end");
    }
}

#[test]
fn project1_min_green_and_amber_durations() {
    let (_, out) = run_project1();
    let (min_green, amber) = (ticks(MIN_GREEN), ticks(AMBER));

    for g in 1..=8 {
        let ivs = intervals(&out, g);
        for (k, i) in ivs.iter().enumerate() {
            let Some(len) = i.len() else { continue };
            match i.display {
                Green => assert!(len >= min_green, "K{g} green {len} ticks at {}", i.start),
                Amber => {
                    assert_eq!(len, amber, "K{g} amber at {}", i.start);
                    // Amber only between green and red (red_amber is 0).
                    assert_eq!(ivs[k - 1].display, Green, "K{g} before amber");
                    assert_eq!(ivs[k + 1].display, Red, "K{g} after amber");
                }
                Red => {}
                other => panic!("K{g} shows {other:?} at {}", i.start),
            }
        }
    }

    let greens = |g| -> Vec<u32> {
        intervals(&out, g)
            .into_iter()
            .filter(|i| i.display == Green)
            .filter_map(|i| i.len())
            .collect()
    };
    // Through phases 2/6 gap out exactly at min green (conflicting recall calls on 4/8).
    assert_eq!(greens(2), vec![min_green; 3]);
    assert_eq!(greens(6), vec![min_green; 3]);
    // K8 maxes out at MAXGREEN[8] = 32 s; K4 (MAXGREEN[4] = 32 s, started 4 s
    // earlier) is held until its barrier partner K8 maxes out: 36 s.
    assert_eq!(greens(8), vec![ticks(32.0); 2]);
    assert_eq!(greens(4), vec![ticks(36.0); 2]);
}

#[test]
fn project1_intergreen_and_red_clearance() {
    let (pua, out) = run_project1();
    let all: BTreeMap<u32, Vec<Interval>> = (1..=8).map(|g| (g, intervals(&out, g))).collect();

    // For every green onset, each conflicting group is red and its last green
    // end (amber start) lies at least the PUA intergreen back.
    let mut checked = 0;
    for (&g, ivs) in &all {
        for on in ivs.iter().filter(|i| i.display == Green && i.start > 1) {
            for (&h, hivs) in &all {
                if h == g {
                    continue;
                }
                let Some(ig) = intergreen(&pua, h, g) else {
                    continue;
                };
                let at = hivs
                    .iter()
                    .find(|i| i.start <= on.start && i.end.is_none_or(|e| on.start < e))
                    .expect("interval covering onset");
                assert_eq!(at.display, Red, "K{h} at K{g} onset {}", on.start);
                if let Some(end) = hivs
                    .iter()
                    .filter(|i| i.display == Amber && i.start <= on.start)
                    .map(|i| i.start)
                    .last()
                {
                    let gap = on.start - end;
                    assert!(
                        gap >= ticks(ig as f64),
                        "K{h}->K{g}: {gap} ticks < intergreen {ig} s"
                    );
                    checked += 1;
                }
            }
        }
    }
    assert!(checked > 0);

    // Exact red clearances (start of red of the closing group -> next green):
    // 4/8 -> 2/6 return as soon as intergreen 5 s ends: 5 s - 3 s amber = 2 s all red.
    // 2/6 -> 4: the same 2 s all red plus the 4 s leading-pedestrian (LPI) timer.
    assert_eq!(intergreen(&pua, 4, 2), Some(5));
    assert_eq!(intergreen(&pua, 8, 6), Some(5));
    assert_eq!(intergreen(&pua, 2, 4), Some(5));
    let clearance = ticks(5.0 - AMBER);
    let red_start = |g: u32, after: u32| {
        all[&g]
            .iter()
            .find(|i| i.display == Red && i.start > after)
            .map(|i| i.start)
            .expect("red period")
    };
    let green_start = |g: u32, after: u32| {
        all[&g]
            .iter()
            .find(|i| i.display == Green && i.start > after)
            .map(|i| i.start)
            .expect("green period")
    };
    // The second 2 -> 4 clearance (red at 63.1 s) takes one extra tick on SimSec.
    for (after, late) in [(1, 0), (600, 1)] {
        assert_eq!(green_start(2, after) - red_start(4, after), clearance);
        assert_eq!(green_start(6, after) - red_start(8, after), clearance);
        assert_eq!(
            green_start(4, after) - red_start(2, after),
            clearance + ticks(4.0) + late
        );
    }

    // Conflicting groups are never open (green or amber) at the same time.
    for (idx, frame) in out.iter().enumerate() {
        for a in 1..=8u32 {
            for b in (a + 1)..=8 {
                if intergreen(&pua, a, b).is_none() {
                    continue;
                }
                let open = |g: u32| frame.states[&g] != Red;
                assert!(
                    !(open(a) && open(b)),
                    "K{a} and K{b} both open at tick {}",
                    idx + 1
                );
            }
        }
    }
}

#[test]
fn project1_is_deterministic() {
    // Two independent parses and engines from the same text and inputs.
    let (pua_a, a) = run_project1();
    let (pua_b, b) = run_project1();
    assert_eq!(pua_a, pua_b);
    assert_eq!(a.len(), TICKS as usize);
    assert_eq!(a, b);
    for g in 1..=8 {
        assert_eq!(intervals(&a, g), intervals(&b, g), "K{g}");
    }
}
