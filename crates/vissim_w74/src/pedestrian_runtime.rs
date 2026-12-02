//! Stateful frame-output wrapper over `AgentPopulation` + `pedestrian_step::step`.
//!
//! Not recovered from the binary: a convenience layer that owns the population, its motion
//! state and the step inputs, advances one step per `step(dt)` call and reports per-agent
//! positions, speeds and goals. Validation is delegated to `engine_api::handle_pedestrian_step`.

use crate::engine_api::{ApiError, PedestrianStepRequest, handle_pedestrian_step};
use crate::pedestrian::SocialForceParams;
use crate::pedestrian_population::AgentPopulation;
use crate::pedestrian_step::{Motion, StepConfig, Wall};

/// Per-agent output of one step, in `AgentPopulation::agents` order.
#[derive(Debug, Clone, PartialEq)]
pub struct PedestrianFrame {
    /// Simulation time after the step (s), sum of the `dt`s since construction or `reset`.
    pub time: f64,
    pub ids: Vec<u64>,
    pub positions: Vec<[f64; 2]>,
    /// Speed magnitudes `|vel|` (m/s).
    pub speeds: Vec<f64>,
    pub goals: Vec<[f64; 2]>,
}

#[derive(Debug, Clone)]
pub struct PedestrianRuntime {
    initial: (AgentPopulation, Vec<Motion>),
    pop: AgentPopulation,
    motion: Vec<Motion>,
    /// Reused for every step; `config.dt` is overwritten and `steps` is always 1.
    req: PedestrianStepRequest,
    time: f64,
}

impl PedestrianRuntime {
    /// `config.dt` is ignored: each `step` call supplies its own.
    pub fn new(
        pop: AgentPopulation,
        motion: Vec<Motion>,
        params: Vec<SocialForceParams>,
        walls: Vec<Wall>,
        config: StepConfig,
    ) -> Self {
        Self {
            initial: (pop.clone(), motion.clone()),
            pop,
            motion,
            req: PedestrianStepRequest {
                params,
                walls,
                config,
                steps: 1,
            },
            time: 0.0,
        }
    }

    /// Advance one step of length `dt`. On error nothing changes (validation runs before stepping).
    pub fn step(&mut self, dt: f64) -> Result<PedestrianFrame, ApiError> {
        self.req.config.dt = dt;
        handle_pedestrian_step(&mut self.pop, &mut self.motion, &self.req)?;
        self.time += dt;
        Ok(self.frame())
    }

    /// Restore the population and motion given to `new`, and time 0.
    pub fn reset(&mut self) {
        self.pop = self.initial.0.clone();
        self.motion = self.initial.1.clone();
        self.time = 0.0;
    }

    pub fn time(&self) -> f64 {
        self.time
    }

    pub fn positions(&self) -> Vec<[f64; 2]> {
        self.pop.agents.iter().map(|a| a.pos).collect()
    }

    pub fn speeds(&self) -> Vec<f64> {
        self.motion
            .iter()
            .map(|m| (m.vel[0] * m.vel[0] + m.vel[1] * m.vel[1]).sqrt())
            .collect()
    }

    pub fn goals(&self) -> Vec<[f64; 2]> {
        self.motion.iter().map(|m| m.goal).collect()
    }

    /// Current state as a frame (also what `step` returns).
    pub fn frame(&self) -> PedestrianFrame {
        PedestrianFrame {
            time: self.time,
            ids: self.pop.agents.iter().map(|a| a.id).collect(),
            positions: self.positions(),
            speeds: self.speeds(),
            goals: self.goals(),
        }
    }

    pub fn population(&self) -> &AgentPopulation {
        &self.pop
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pedestrian_population::{Agent, GridSpec};
    use crate::pedestrian_step;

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

    fn setup() -> (AgentPopulation, Vec<Motion>) {
        let mut p = AgentPopulation::new(GridSpec {
            origin: [-10.0, -10.0],
            cell_size: [2.0, 2.0],
            nx: 10,
            ny: 10,
        });
        for (id, pos) in [(7, [-2.0, 0.1]), (9, [2.0, -0.1])] {
            p.add_agent(Agent {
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
            });
        }
        let m = vec![
            Motion {
                vel: [0.0, 0.0],
                goal: [3.0, 0.0],
            },
            Motion {
                vel: [0.0, 0.0],
                goal: [-3.0, 0.0],
            },
        ];
        (p, m)
    }

    fn runtime() -> PedestrianRuntime {
        let (p, m) = setup();
        PedestrianRuntime::new(p, m, vec![P], vec![], cfg())
    }

    #[test]
    fn step_matches_direct_step_and_reports_frame() {
        let mut rt = runtime();
        let (mut p, mut m) = setup();
        let mut c = cfg();
        c.dt = 0.2;
        for _ in 0..5 {
            pedestrian_step::step(&mut p, &mut m, &[P], &[], &c);
            rt.step(0.2).unwrap();
        }
        let f = rt.frame();
        assert_eq!(f.time, 0.2 + 0.2 + 0.2 + 0.2 + 0.2);
        assert_eq!(f.ids, vec![7, 9]);
        assert_eq!(f.positions, vec![p.agents[0].pos, p.agents[1].pos]);
        assert_eq!(f.goals, vec![[3.0, 0.0], [-3.0, 0.0]]);
        let s0 = (m[0].vel[0] * m[0].vel[0] + m[0].vel[1] * m[0].vel[1]).sqrt();
        assert_eq!(f.speeds[0], s0);
        assert!(s0 > 0.0);
    }

    #[test]
    fn first_step_speed_is_goal_acceleration() {
        let mut rt = runtime();
        let f = rt.step(0.1).unwrap();
        // Agents are 4 m apart, beyond the 3 m cutoff, so only the goal force acts:
        // |v| = v0 / tau * dt.
        let v = 1.34 * (1.0 / 0.5) * 0.1;
        assert!((f.speeds[0] - v).abs() < 1e-12);
        assert!((f.speeds[1] - v).abs() < 1e-12);
    }

    #[test]
    fn reset_restores_initial_state() {
        let mut rt = runtime();
        let start = rt.frame();
        rt.step(0.1).unwrap();
        rt.step(0.1).unwrap();
        assert_ne!(rt.positions(), start.positions);
        rt.reset();
        assert_eq!(rt.frame(), start);
        assert_eq!(rt.time(), 0.0);
        // Same trajectory after reset.
        let a = rt.step(0.1).unwrap();
        let mut fresh = runtime();
        assert_eq!(a, fresh.step(0.1).unwrap());
    }

    #[test]
    fn bad_dt_is_rejected_without_change() {
        let mut rt = runtime();
        let before = rt.frame();
        assert!(matches!(rt.step(0.0), Err(ApiError::Pedestrian(_))));
        assert!(rt.step(f64::NAN).is_err());
        assert_eq!(rt.frame(), before);
    }
}
