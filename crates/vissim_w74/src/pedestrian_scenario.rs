//! Deterministic scenario runner: spawns agents on a schedule, steps them with
//! `engine_api::handle_pedestrian_step` and emits one `PedestrianFrame` per step.
//!
//! Not recovered from the binary (like `pedestrian_runtime`): a driver over the ported pieces.
//! `PedestrianRuntime` cannot add agents after construction, so this owns its own population.

use crate::engine_api::{ApiError, PedestrianStepRequest, handle_pedestrian_step};
use crate::pedestrian::SocialForceParams;
use crate::pedestrian_population::{Agent, AgentPopulation, GridSpec};
use crate::pedestrian_runtime::PedestrianFrame;
use crate::pedestrian_step::{Motion, StepConfig, Wall};

/// An agent entering the scenario once simulation time reaches `time`.
#[derive(Debug, Clone, PartialEq)]
pub struct Spawn {
    pub time: f64,
    /// `cell` is recomputed by `AgentPopulation::add_agent`.
    pub agent: Agent,
    pub motion: Motion,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PedestrianScenario {
    pub grid: GridSpec,
    /// Indexed by `Agent::parameters`.
    pub params: Vec<SocialForceParams>,
    pub walls: Vec<Wall>,
    /// `config.dt` is the step length.
    pub config: StepConfig,
    pub spawns: Vec<Spawn>,
    pub steps: u32,
}

/// Sink: an agent is gone once it crosses the ±25 m line on the goal side (E/W: |x| ≥ 25, N: y ≥ 25),
/// as Viswalk's `IBehaviorAtGoal` removes it. Spawns sit beyond the line on their own side, so only the
/// goal side counts. shortcut: the sink is a fixed ±25 m line on the goal's dominant axis.
fn at_sink(pos: [f64; 2], goal: [f64; 2]) -> bool {
    const SINK: f64 = 25.0;
    if goal[0].abs() >= goal[1].abs() {
        (goal[0] > 0.0 && pos[0] >= SINK) || (goal[0] < 0.0 && pos[0] <= -SINK)
    } else {
        (goal[1] > 0.0 && pos[1] >= SINK) || (goal[1] < 0.0 && pos[1] <= -SINK)
    }
}

/// Run the scenario. Before each step every pending spawn with `time <= t` is added (t = sum of
/// the previous `dt`s, starting at 0), so an agent first appears in that step's frame.
/// Agents due after the last step never enter.
pub fn run_scenario(sc: &PedestrianScenario) -> Result<Vec<PedestrianFrame>, ApiError> {
    let bad = |m: String| Err(ApiError::Pedestrian(m));
    // add_agent indexes the cell arrays before handle_pedestrian_step's checks would run.
    if sc.grid.nx <= 0 || sc.grid.ny <= 0 {
        return bad(format!(
            "grid must have cells, got {}x{}",
            sc.grid.nx, sc.grid.ny
        ));
    }
    if let Some(s) = sc.spawns.iter().find(|s| !s.time.is_finite()) {
        return bad(format!("agent {} has spawn time {}", s.agent.id, s.time));
    }
    let mut pending: Vec<&Spawn> = sc.spawns.iter().collect();
    // determinism: stable sort, ties spawn in input order.
    pending.sort_by(|a, b| a.time.total_cmp(&b.time));
    let mut pending = pending.into_iter().peekable();

    let mut pop = AgentPopulation::new(sc.grid.clone());
    let mut motion = Vec::new();
    let req = PedestrianStepRequest {
        params: sc.params.clone(),
        walls: sc.walls.clone(),
        config: sc.config.clone(),
        steps: 1,
    };
    let mut time = 0.0;
    let mut frames = Vec::with_capacity(sc.steps as usize);
    for _ in 0..sc.steps {
        while let Some(s) = pending.next_if(|s| s.time <= time) {
            pop.add_agent(s.agent.clone());
            motion.push(s.motion);
        }
        handle_pedestrian_step(&mut pop, &mut motion, &req)?;
        if pop.agents.iter().zip(&motion).any(|(a, m)| at_sink(a.pos, m.goal)) {
            // Rebuild the population without the arrivals: cell buckets hold agent indices.
            let mut kept = AgentPopulation::new(sc.grid.clone());
            let mut kept_motion = Vec::with_capacity(motion.len());
            for (a, m) in std::mem::take(&mut pop.agents).into_iter().zip(motion) {
                if !at_sink(a.pos, m.goal) {
                    kept.add_agent(a);
                    kept_motion.push(m);
                }
            }
            pop = kept;
            motion = kept_motion;
        }
        time += sc.config.dt;
        frames.push(PedestrianFrame {
            time,
            ids: pop.agents.iter().map(|a| a.id).collect(),
            positions: pop.agents.iter().map(|a| a.pos).collect(),
            speeds: motion
                .iter()
                .map(|m| (m.vel[0] * m.vel[0] + m.vel[1] * m.vel[1]).sqrt())
                .collect(),
            goals: motion.iter().map(|m| m.goal).collect(),
        });
    }
    Ok(frames)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pedestrian_runtime::PedestrianRuntime;

    const P: SocialForceParams = SocialForceParams {
        ap: 2.0,
        bp: 0.3,
        as_: 10.0,
        bs: 0.2,
        lambda: 0.5,
    };

    fn agent(id: u64, pos: [f64; 2]) -> Agent {
        Agent {
            pos,
            value_0x30: 0.0,
            cell: (0, 0),
            group_0x70: 0,
            flag_0x108: false,
            desired_speed: 1.34,
            ctor_scale: 1.0,
            parameters: 0,
            id,
            kind: 0,
        }
    }

    fn spawn(time: f64, id: u64, pos: [f64; 2], goal: [f64; 2]) -> Spawn {
        Spawn {
            time,
            agent: agent(id, pos),
            motion: Motion {
                vel: [0.0, 0.0],
                goal,
            },
        }
    }

    fn grid() -> GridSpec {
        GridSpec {
            origin: [-10.0, -10.0],
            cell_size: [2.0, 2.0],
            nx: 10,
            ny: 10,
        }
    }

    fn scenario(spawns: Vec<Spawn>, steps: u32) -> PedestrianScenario {
        PedestrianScenario {
            grid: grid(),
            params: vec![P],
            walls: vec![Wall {
                a: [-5.0, -1.0],
                b: [5.0, -1.0],
            }],
            // dt = 0.25 so accumulated times are exact.
            config: StepConfig {
                dt: 0.25,
                tau: 0.5,
                radius: 0.2,
                cutoff_distance: 3.0,
                max_speed_factor: 1.3,
                goal_radius: 0.1,
                mean_force: None,
            },
            spawns,
            steps,
        }
    }

    #[test]
    fn spawns_enter_on_schedule_in_time_then_input_order() {
        let sc = scenario(
            vec![
                spawn(0.5, 3, [0.0, 2.0], [0.0, -3.0]),
                spawn(0.0, 1, [-2.0, 0.1], [3.0, 0.0]),
                spawn(0.5, 2, [2.0, -0.1], [-3.0, 0.0]),
                spawn(99.0, 4, [0.0, 0.0], [1.0, 0.0]),
            ],
            4,
        );
        let f = run_scenario(&sc).unwrap();
        let ids: Vec<_> = f.iter().map(|f| f.ids.clone()).collect();
        // Spawn time 0.5 is reached before the third step; agent 4 (t = 99) never enters.
        assert_eq!(ids, vec![vec![1], vec![1], vec![1, 3, 2], vec![1, 3, 2]]);
        assert_eq!(
            f.iter().map(|f| f.time).collect::<Vec<_>>(),
            vec![0.25, 0.5, 0.75, 1.0]
        );
        assert_eq!(f[2].goals, vec![[3.0, 0.0], [0.0, -3.0], [-3.0, 0.0]]);
        assert!(f[0].speeds[0] > 0.0);
        // Late agents move during their first frame.
        assert_ne!(f[2].positions[1], [0.0, 2.0]);
    }

    #[test]
    fn arrivals_leave_the_population() {
        // Agent 1 is 0.1 m short of the +25 m line on its goal side and crosses it in the first step.
        let sc = scenario(
            vec![
                spawn(0.0, 1, [24.9, 0.0], [1000.0, 0.0]),
                spawn(0.0, 2, [0.0, 0.0], [-1000.0, 0.0]),
            ],
            2,
        );
        let f = run_scenario(&sc).unwrap();
        assert_eq!(f[0].ids, vec![2]);
        assert_eq!(f[1].ids, vec![2]);
    }

    #[test]
    fn matches_runtime_when_everyone_starts_at_zero() {
        let spawns = vec![
            spawn(0.0, 7, [-2.0, 0.1], [3.0, 0.0]),
            spawn(0.0, 9, [2.0, -0.1], [-3.0, 0.0]),
        ];
        let sc = scenario(spawns.clone(), 6);
        let mut pop = AgentPopulation::new(grid());
        for s in &spawns {
            pop.add_agent(s.agent.clone());
        }
        let motion = spawns.iter().map(|s| s.motion).collect();
        let mut rt = PedestrianRuntime::new(
            pop,
            motion,
            sc.params.clone(),
            sc.walls.clone(),
            sc.config.clone(),
        );
        let direct: Vec<_> = (0..6).map(|_| rt.step(0.25).unwrap()).collect();
        assert_eq!(run_scenario(&sc).unwrap(), direct);
    }

    #[test]
    fn deterministic_rerun() {
        let sc = scenario(
            vec![
                spawn(0.0, 1, [-2.0, 0.1], [3.0, 0.0]),
                spawn(0.25, 2, [2.0, -0.1], [-3.0, 0.0]),
                spawn(0.25, 3, [0.0, 1.5], [0.0, -3.0]),
            ],
            30,
        );
        assert_eq!(run_scenario(&sc).unwrap(), run_scenario(&sc).unwrap());
    }

    #[test]
    fn bad_input_is_rejected() {
        let ped_err =
            |sc: &PedestrianScenario| matches!(run_scenario(sc), Err(ApiError::Pedestrian(_)));
        assert!(ped_err(&scenario(
            vec![spawn(f64::NAN, 1, [0.0, 0.0], [1.0, 0.0])],
            1
        )));
        let mut sc = scenario(vec![], 1);
        sc.grid.nx = 0;
        assert!(ped_err(&sc));
        let mut sc = scenario(vec![spawn(0.0, 1, [0.0, 0.0], [1.0, 0.0])], 1);
        sc.config.dt = 0.0;
        assert!(ped_err(&sc));
        sc.spawns[0].agent.parameters = 5;
        sc.config.dt = 0.25;
        assert!(ped_err(&sc));
        // No steps: nothing runs, no frames.
        assert_eq!(run_scenario(&scenario(vec![], 0)).unwrap(), vec![]);
    }
}
