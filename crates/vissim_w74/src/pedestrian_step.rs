//! Deterministic social-force movement step over `AgentPopulation`.
//!
//! NOT recovered from the binary: the PedestrianModel2027 step function is not decompiled yet.
//! This is the textbook Helbing social-force model wired to the proven pieces
//! (`SocialForceParams` A/B/lambda getters, `get_social_force_cutoff`, the population grid).
//! shortcut: force formulas, relaxation and speed clamp are Helbing's, not the binary's; replace
//! each function once the PTV step / force routines are decompiled.

use crate::pedestrian::{SocialForceParams, get_social_force_cutoff};
use crate::pedestrian_population::AgentPopulation;

/// Per-step constants (not stored in the proven parameter block).
#[derive(Clone, Debug, PartialEq)]
pub struct StepConfig {
    /// Time step (s).
    pub dt: f64,
    /// Relaxation time of the goal force (s).
    pub tau: f64,
    /// Body radius (m), same for every agent.
    pub radius: f64,
    /// `limit` passed to `get_social_force_cutoff` (m).
    pub cutoff_distance: f64,
    /// Speed is clamped to `max_speed_factor * desired_speed`.
    pub max_speed_factor: f64,
    /// Within this distance of the goal the desired velocity is zero (m).
    pub goal_radius: f64,
}

/// Straight wall segment `a`-`b`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wall {
    pub a: [f64; 2],
    pub b: [f64; 2],
}

/// Kinematic state the population record does not carry; indexed like `AgentPopulation::agents`.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Motion {
    pub vel: [f64; 2],
    pub goal: [f64; 2],
}

fn add(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] + b[0], a[1] + b[1]]
}
fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}
fn scale(a: [f64; 2], s: f64) -> [f64; 2] {
    [a[0] * s, a[1] * s]
}
fn dot(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn norm(a: [f64; 2]) -> f64 {
    dot(a, a).sqrt()
}
fn unit(a: [f64; 2]) -> [f64; 2] {
    let n = norm(a);
    if n > 0.0 {
        scale(a, 1.0 / n)
    } else {
        [0.0, 0.0]
    }
}

/// `(v0 * e - v) / tau`, desired velocity zero inside `goal_radius`.
pub fn goal_force(
    pos: [f64; 2],
    vel: [f64; 2],
    goal: [f64; 2],
    v0: f64,
    cfg: &StepConfig,
) -> [f64; 2] {
    let to = sub(goal, pos);
    let d = norm(to);
    let desired = if d <= cfg.goal_radius {
        [0.0, 0.0]
    } else {
        scale(to, v0 / d)
    };
    scale(sub(desired, vel), 1.0 / cfg.tau)
}

/// Repulsion of agent i (at `pi`, heading `e_i`) from agent j:
/// `Ap * exp((2r - d) / Bp) * w(phi) * cutoff(d) * n_ij`, `w = lambda + (1 - lambda)(1 + cos phi)/2`.
pub fn neighbor_force(
    pi: [f64; 2],
    pj: [f64; 2],
    e_i: [f64; 2],
    p: &SocialForceParams,
    cfg: &StepConfig,
) -> [f64; 2] {
    let d = sub(pi, pj);
    let dist = norm(d);
    if dist == 0.0 {
        return [0.0, 0.0]; // coincident agents: direction undefined
    }
    let n = scale(d, 1.0 / dist);
    let mag = p.ap
        * ((2.0 * cfg.radius - dist) / p.bp).exp()
        * get_social_force_cutoff(cfg.cutoff_distance, dist);
    let cos_phi = -dot(n, e_i);
    let w = p.lambda + (1.0 - p.lambda) * (1.0 + cos_phi) * 0.5;
    scale(n, mag * w)
}

/// Repulsion from the closest point of a wall: `As * exp((r - d) / Bs) * cutoff(d) * n`.
pub fn wall_force(pos: [f64; 2], wall: &Wall, p: &SocialForceParams, cfg: &StepConfig) -> [f64; 2] {
    let ab = sub(wall.b, wall.a);
    let len2 = dot(ab, ab);
    let t = if len2 > 0.0 {
        (dot(sub(pos, wall.a), ab) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let d = sub(pos, add(wall.a, scale(ab, t)));
    let dist = norm(d);
    if dist == 0.0 {
        return [0.0, 0.0];
    }
    let mag = p.as_
        * ((cfg.radius - dist) / p.bs).exp()
        * get_social_force_cutoff(cfg.cutoff_distance, dist);
    scale(scale(d, 1.0 / dist), mag)
}

/// One synchronous step: all forces from the pre-step positions, then semi-implicit Euler
/// (`v += F dt`, clamp, `x += v dt`), then re-bucket agents whose grid cell changed.
/// `params` is indexed by `Agent::parameters`.
pub fn step(
    pop: &mut AgentPopulation,
    motion: &mut [Motion],
    params: &[SocialForceParams],
    walls: &[Wall],
    cfg: &StepConfig,
) {
    let n = pop.agents.len();
    assert_eq!(motion.len(), n, "motion must have one entry per agent");
    let grid = pop
        .grid
        .clone()
        .expect("AgentPopulation grid (+0x30) not set");
    // Cell radius that covers the cutoff disc, so the grid search never misses a neighbor.
    let rx = (cfg.cutoff_distance / grid.cell_size[0]).ceil().max(0.0) as i32;
    let ry = (cfg.cutoff_distance / grid.cell_size[1]).ceil().max(0.0) as i32;

    let mut forces = Vec::with_capacity(n);
    for i in 0..n {
        let a = &pop.agents[i];
        let p = &params[a.parameters];
        let m = &motion[i];
        let e = unit(sub(m.goal, a.pos));
        let mut f = goal_force(a.pos, m.vel, m.goal, a.desired_speed, cfg);
        let (cx, cy) = a.cell;
        // determinism: force sum order = cells row-major, then bucket insertion order.
        for iy in (cy - ry).max(0)..=(cy + ry).min(grid.ny - 1) {
            for ix in (cx - rx).max(0)..=(cx + rx).min(grid.nx - 1) {
                for &j in &pop.cells[grid.cell_index((ix, iy))] {
                    if j != i {
                        f = add(f, neighbor_force(a.pos, pop.agents[j].pos, e, p, cfg));
                    }
                }
            }
        }
        for w in walls {
            f = add(f, wall_force(a.pos, w, p, cfg));
        }
        forces.push(f);
    }

    for i in 0..n {
        let v = add(motion[i].vel, scale(forces[i], cfg.dt));
        let vmax = cfg.max_speed_factor * pop.agents[i].desired_speed;
        let s = norm(v);
        let v = if s > vmax { scale(v, vmax / s) } else { v };
        motion[i].vel = v;
        let a = &mut pop.agents[i];
        a.pos = add(a.pos, scale(v, cfg.dt));
        let old = a.cell;
        let new = grid.cell_of(a.pos[0], a.pos[1]);
        if new != old {
            a.cell = new;
            pop.cells[grid.cell_index(old)].retain(|&k| k != i);
            pop.cells[grid.cell_index(new)].push(i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pedestrian_population::{Agent, GridSpec};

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
        }
    }

    fn pop() -> AgentPopulation {
        AgentPopulation::new(GridSpec {
            origin: [-10.0, -10.0],
            cell_size: [2.0, 2.0],
            nx: 10,
            ny: 10,
        })
    }

    fn put(p: &mut AgentPopulation, pos: [f64; 2]) -> usize {
        p.add_agent(Agent {
            pos,
            value_0x30: 0.0,
            cell: (0, 0),
            group_0x70: 0,
            flag_0x108: false,
            desired_speed: 1.34,
            ctor_scale: 1.0,
            parameters: 0,
            id: 0,
            kind: 0,
        })
    }

    #[test]
    fn lone_agent_accelerates_to_goal() {
        let mut p = pop();
        put(&mut p, [0.0, 0.0]);
        let mut m = [Motion {
            vel: [0.0, 0.0],
            goal: [10.0, 0.0],
        }];
        step(&mut p, &mut m, &[P], &[], &cfg());
        let v = (10.0 * (1.34 / 10.0) - 0.0) * (1.0 / 0.5) * 0.1;
        assert_eq!(m[0].vel, [v, 0.0]);
        assert_eq!(p.agents[0].pos, [v * 0.1, 0.0]);
    }

    #[test]
    fn neighbors_repel_symmetrically() {
        let mut p = pop();
        put(&mut p, [-0.5, 0.0]);
        put(&mut p, [0.5, 0.0]);
        let mut m = [
            Motion {
                vel: [0.0, 0.0],
                goal: [-0.5, 0.0],
            },
            Motion {
                vel: [0.0, 0.0],
                goal: [0.5, 0.0],
            },
        ];
        step(&mut p, &mut m, &[P], &[], &cfg());
        // heading 0 -> w = 0.5 + 0.5 * 1 * 0.5
        let f = 2.0 * ((0.4_f64 - 1.0) / 0.3).exp() * 1.0 * 0.75;
        assert_eq!(m[0].vel, [-(f * 0.1), 0.0]);
        assert_eq!(p.agents[0].pos[0], -p.agents[1].pos[0]);
        assert!(p.agents[0].pos[0] < -0.5);
    }

    #[test]
    fn wall_pushes_away() {
        let mut p = pop();
        put(&mut p, [0.0, 0.5]);
        let mut m = [Motion {
            vel: [0.0, 0.0],
            goal: [0.0, 0.5],
        }];
        let wall = Wall {
            a: [-5.0, 0.0],
            b: [5.0, 0.0],
        };
        step(&mut p, &mut m, &[P], &[wall], &cfg());
        assert_eq!(
            m[0].vel,
            [0.0, 10.0 * ((0.2_f64 - 0.5) / 0.2).exp() * 1.0 * 0.1]
        );
    }

    #[test]
    fn beyond_cutoff_no_force_and_speed_clamped() {
        let mut p = pop();
        put(&mut p, [0.0, 0.0]);
        put(&mut p, [5.0, 0.0]);
        let mut m = [
            Motion {
                vel: [0.0, 0.0],
                goal: [0.0, 0.0],
            },
            Motion {
                vel: [9.0, 0.0],
                goal: [5.0, 0.0],
            },
        ];
        step(&mut p, &mut m, &[P], &[], &cfg());
        assert_eq!(m[0].vel, [0.0, 0.0]);
        assert!((m[1].vel[0] - 1.3 * 1.34).abs() < 1e-12);
    }

    #[test]
    fn rebuckets_on_cell_change() {
        let mut p = pop();
        put(&mut p, [-0.01, 0.0]);
        let g = p.grid.clone().unwrap();
        assert_eq!(p.agents[0].cell, (4, 5));
        let mut m = [Motion {
            vel: [0.0, 0.0],
            goal: [10.0, 0.0],
        }];
        step(&mut p, &mut m, &[P], &[], &cfg());
        assert_eq!(p.agents[0].cell, (5, 5));
        assert!(p.cells[g.cell_index((4, 5))].is_empty());
        assert_eq!(p.cells[g.cell_index((5, 5))], vec![0]);
    }

    #[test]
    fn deterministic_rerun() {
        let run = || {
            let mut p = pop();
            put(&mut p, [-2.0, 0.1]);
            put(&mut p, [2.0, -0.1]);
            put(&mut p, [0.0, 1.5]);
            let mut m = [
                Motion {
                    vel: [0.0, 0.0],
                    goal: [3.0, 0.0],
                },
                Motion {
                    vel: [0.0, 0.0],
                    goal: [-3.0, 0.0],
                },
                Motion {
                    vel: [0.0, 0.0],
                    goal: [0.0, -3.0],
                },
            ];
            let walls = [Wall {
                a: [-5.0, -1.0],
                b: [5.0, -1.0],
            }];
            for _ in 0..30 {
                step(&mut p, &mut m, &[P], &walls, &cfg());
            }
            (p.agents, m)
        };
        assert_eq!(run(), run());
    }
}
