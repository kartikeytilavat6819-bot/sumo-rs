//! Deterministic validation checks for the pedestrian social-force step.
//!
//! Not recovered from the binary: invariants the `pedestrian_step` / `pedestrian_runtime`
//! model must hold, checked on `PedestrianFrame`s so they run against any scenario.

use crate::pedestrian_runtime::{PedestrianFrame, PedestrianRuntime};
use crate::pedestrian_step::StepConfig;

/// First invariant broken. `step` is the 1-based step index (0 = initial frame).
#[derive(Debug, Clone, PartialEq)]
pub enum Violation {
    /// Centre distance of agents `i`, `j` fell below the allowed minimum.
    Overlap { step: usize, i: usize, j: usize, distance: f64, min: f64 },
    /// Agent `i` is not closer to its goal at the end than at the start.
    NoProgress { i: usize, start: f64, end: f64 },
    /// Agent `i` moved faster than `max_speed_factor * desired_speed`.
    SpeedExceeded { step: usize, i: usize, speed: f64, max: f64 },
    /// Two runs from the same state produced different frames.
    NonDeterministic { step: usize },
    /// The runtime rejected a step.
    StepFailed { step: usize, message: String },
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    ((a[0] - b[0]) * (a[0] - b[0]) + (a[1] - b[1]) * (a[1] - b[1])).sqrt()
}

/// Every pair of agents keeps a centre distance of at least `min`.
pub fn check_separation(frame: &PedestrianFrame, step: usize, min: f64) -> Result<(), Violation> {
    let p = &frame.positions;
    for i in 0..p.len() {
        for j in i + 1..p.len() {
            let distance = dist(p[i], p[j]);
            if !(distance >= min) {
                return Err(Violation::Overlap { step, i, j, distance, min });
            }
        }
    }
    Ok(())
}

/// Every agent's speed is within `max_speed_factor * desired_speeds[i]`.
/// The clamp rescales `v` by `vmax / |v|`, so `|v|` may exceed `vmax` by rounding: 1e-12 relative slack.
pub fn check_speed_clamp(
    frame: &PedestrianFrame,
    step: usize,
    desired_speeds: &[f64],
    max_speed_factor: f64,
) -> Result<(), Violation> {
    for (i, (&speed, &v0)) in frame.speeds.iter().zip(desired_speeds).enumerate() {
        let max = max_speed_factor * v0;
        if !(speed <= max * (1.0 + 1e-12)) {
            return Err(Violation::SpeedExceeded { step, i, speed, max });
        }
    }
    Ok(())
}

/// Every agent ends strictly closer to its goal than it started, unless it started
/// within `goal_radius` (desired velocity is zero there, so it may drift).
pub fn check_progress(
    start: &PedestrianFrame,
    end: &PedestrianFrame,
    goal_radius: f64,
) -> Result<(), Violation> {
    for i in 0..start.positions.len() {
        let s = dist(start.positions[i], start.goals[i]);
        let e = dist(end.positions[i], end.goals[i]);
        if s > goal_radius && !(e < s) {
            return Err(Violation::NoProgress { i, start: s, end: e });
        }
    }
    Ok(())
}

/// Bitwise frame equality (stricter than `PartialEq`: distinguishes -0.0 and matches NaN payloads).
fn same_bits(a: &PedestrianFrame, b: &PedestrianFrame) -> bool {
    let pts = |x: &[[f64; 2]], y: &[[f64; 2]]| {
        x.len() == y.len()
            && x.iter()
                .zip(y)
                .all(|(p, q)| p[0].to_bits() == q[0].to_bits() && p[1].to_bits() == q[1].to_bits())
    };
    a.time.to_bits() == b.time.to_bits()
        && a.ids == b.ids
        && pts(&a.positions, &b.positions)
        && pts(&a.goals, &b.goals)
        && a.speeds.len() == b.speeds.len()
        && a.speeds.iter().zip(&b.speeds).all(|(x, y)| x.to_bits() == y.to_bits())
}

/// Run two clones of `rt` for `steps` steps of `dt`, checking after every step that both
/// produce bit-identical frames, that centre distances stay >= `cfg.radius` (bodies never
/// overlap by more than one radius) and that the speed clamp holds; finally check progress.
/// `cfg` must be the config `rt` was built with (`dt` is ignored). Returns the frames
/// (initial frame first). `rt` itself is not advanced.
pub fn validate_run(
    rt: &PedestrianRuntime,
    cfg: &StepConfig,
    steps: usize,
    dt: f64,
) -> Result<Vec<PedestrianFrame>, Violation> {
    let desired: Vec<f64> = rt.population().agents.iter().map(|a| a.desired_speed).collect();
    let (mut a, mut b) = (rt.clone(), rt.clone());
    let mut frames = vec![a.frame()];
    check_separation(&frames[0], 0, cfg.radius)?;
    for step in 1..=steps {
        let fail = |e: crate::engine_api::ApiError| Violation::StepFailed { step, message: e.to_string() };
        let fa = a.step(dt).map_err(fail)?;
        let fb = b.step(dt).map_err(fail)?;
        if !same_bits(&fa, &fb) {
            return Err(Violation::NonDeterministic { step });
        }
        check_separation(&fa, step, cfg.radius)?;
        check_speed_clamp(&fa, step, &desired, cfg.max_speed_factor)?;
        frames.push(fa);
    }
    check_progress(&frames[0], &frames[frames.len() - 1], cfg.goal_radius)?;
    Ok(frames)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pedestrian::SocialForceParams;
    use crate::pedestrian_population::{Agent, AgentPopulation, GridSpec};
    use crate::pedestrian_step::Motion;
    use crate::rng::Xoshiro256pp;

    const P: SocialForceParams = SocialForceParams {
        ap: 2.0,
        bp: 0.3,
        as_: 10.0,
        bs: 0.2,
        lambda: 0.5,
    };

    fn cfg() -> StepConfig {
        StepConfig {
            dt: 0.1,
            tau: 0.5,
            radius: 0.2,
            cutoff_distance: 3.0,
            max_speed_factor: 1.3,
            goal_radius: 0.1,
            mean_force: None,
        }
    }

    fn agent(id: u64, pos: [f64; 2], v0: f64) -> Agent {
        Agent {
            pos,
            value_0x30: 0.0,
            cell: (0, 0),
            group_0x70: 0,
            flag_0x108: false,
            desired_speed: v0,
            ctor_scale: 1.0,
            parameters: 0,
            id,
            kind: 0,
        }
    }

    fn grid() -> GridSpec {
        GridSpec {
            origin: [-20.0, -20.0],
            cell_size: [2.0, 2.0],
            nx: 20,
            ny: 20,
        }
    }

    /// Two counter-flowing groups crossing a 10 m corridor; start offsets and desired
    /// speeds drawn from `seed`.
    fn seeded(seed: u64, per_side: usize) -> PedestrianRuntime {
        seeded_with(seed, per_side, STRONG)
    }

    /// Repulsion strong enough for head-on passing (`P`, used by the runtime tests, is not).
    const STRONG: SocialForceParams = SocialForceParams { ap: 10.0, ..P };

    fn seeded_with(seed: u64, per_side: usize, params: SocialForceParams) -> PedestrianRuntime {
        let mut rng = Xoshiro256pp::from_seed(seed);
        let mut pop = AgentPopulation::new(grid());
        let mut motion = Vec::new();
        for k in 0..2 * per_side {
            let left = k % 2 == 0;
            let row = (k / 2) as f64;
            let x = if left { -5.0 } else { 5.0 } + (rng.next_f64() - 0.5) * 0.4;
            let y = row * 0.8 - 2.0 + (rng.next_f64() - 0.5) * 0.2;
            let v0 = 1.1 + rng.next_f64() * 0.4;
            pop.add_agent(agent(k as u64, [x, y], v0));
            motion.push(Motion {
                vel: [0.0, 0.0],
                goal: [if left { 8.0 } else { -8.0 }, y],
            });
        }
        PedestrianRuntime::new(pop, motion, vec![params], vec![], cfg())
    }

    fn frame(positions: Vec<[f64; 2]>, speeds: Vec<f64>, goals: Vec<[f64; 2]>) -> PedestrianFrame {
        PedestrianFrame {
            time: 0.0,
            ids: (0..positions.len() as u64).collect(),
            positions,
            speeds,
            goals,
        }
    }

    #[test]
    fn seeded_counterflow_passes_all_checks() {
        let rt = seeded(42, 4);
        let frames = validate_run(&rt, &cfg(), 100, 0.1).unwrap();
        assert_eq!(frames.len(), 101);
        assert_eq!(frames[100].ids, (0..8).collect::<Vec<u64>>());
    }

    #[test]
    fn weak_repulsion_lets_head_on_agents_overlap() {
        // Agents 0/1 meet almost head-on (seed 7, re-picked after the MathBase seed mixer); with ap = 2 the goal force wins.
        assert!(matches!(
            validate_run(&seeded_with(7, 4, P), &cfg(), 100, 0.1),
            Err(Violation::Overlap { i: 0, j: 1, .. })
        ));
    }

    #[test]
    fn same_seed_same_frames_different_seed_differs() {
        let a = validate_run(&seeded(7, 3), &cfg(), 30, 0.1).unwrap();
        let b = validate_run(&seeded(7, 3), &cfg(), 30, 0.1).unwrap();
        assert!(a.iter().zip(&b).all(|(x, y)| same_bits(x, y)));
        let c = validate_run(&seeded(8, 3), &cfg(), 30, 0.1).unwrap();
        assert_ne!(a[30].positions, c[30].positions);
    }

    #[test]
    fn reset_replays_identical_frames() {
        let mut rt = seeded(3, 2);
        let first: Vec<_> = (0..20).map(|_| rt.step(0.1).unwrap()).collect();
        rt.reset();
        let again: Vec<_> = (0..20).map(|_| rt.step(0.1).unwrap()).collect();
        assert!(first.iter().zip(&again).all(|(x, y)| same_bits(x, y)));
    }

    #[test]
    fn speed_clamp_holds_when_goal_force_is_huge() {
        // tau tiny => goal force alone would push |v| far past the clamp on step 1.
        let mut c = cfg();
        c.tau = 0.001;
        let mut pop = AgentPopulation::new(grid());
        pop.add_agent(agent(1, [0.0, 0.0], 1.34));
        let m = vec![Motion { vel: [0.0, 0.0], goal: [10.0, 0.0] }];
        let mut rt = PedestrianRuntime::new(pop, m, vec![P], vec![], c.clone());
        let f = rt.step(0.1).unwrap();
        // Unclamped: 1.34 / 0.001 * 0.1 = 134 m/s; clamped to 1.3 * 1.34.
        assert!((f.speeds[0] - 1.3 * 1.34).abs() < 1e-12);
        // dt >> tau: explicit Euler flips v between +vmax and -vmax every step, so the clamp
        // holds but the agent never gets anywhere.
        assert!(matches!(
            validate_run(&rt, &c, 20, 0.1),
            Err(Violation::NoProgress { i: 0, .. })
        ));
        for step in 1..=20 {
            let f = rt.step(0.1).unwrap();
            check_speed_clamp(&f, step, &[1.34], c.max_speed_factor).unwrap();
        }
    }

    #[test]
    fn checks_detect_violations() {
        let f = frame(vec![[0.0, 0.0], [0.1, 0.0]], vec![0.0, 2.0], vec![[5.0, 0.0], [5.0, 0.0]]);
        assert_eq!(
            check_separation(&f, 3, 0.2),
            Err(Violation::Overlap { step: 3, i: 0, j: 1, distance: 0.1, min: 0.2 })
        );
        assert!(check_separation(&f, 0, 0.1).is_ok());
        assert!(matches!(
            check_speed_clamp(&f, 1, &[1.0, 1.0], 1.3),
            Err(Violation::SpeedExceeded { i: 1, .. })
        ));
        assert!(check_speed_clamp(&f, 1, &[1.0, 2.0], 1.0).is_ok());

        let moved = frame(vec![[1.0, 0.0], [0.1, 0.0]], vec![0.0, 0.0], f.goals.clone());
        assert_eq!(
            check_progress(&f, &moved, 0.1),
            Err(Violation::NoProgress { i: 1, start: 4.9, end: 4.9 })
        );
        // Agent already inside goal_radius is exempt.
        let at_goal = frame(vec![[5.0, 0.0]], vec![0.0], vec![[5.0, 0.0]]);
        assert!(check_progress(&at_goal, &at_goal, 0.1).is_ok());
    }

    #[test]
    fn validate_run_reports_step_errors() {
        let rt = seeded(1, 1);
        assert!(matches!(
            validate_run(&rt, &cfg(), 1, 0.0),
            Err(Violation::StepFailed { step: 1, .. })
        ));
    }
}
