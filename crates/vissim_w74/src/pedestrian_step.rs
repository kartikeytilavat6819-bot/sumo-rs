//! Deterministic social-force movement step over `AgentPopulation`.
//!
//! NOT recovered from the binary: the PedestrianModel2027 step function is not decompiled yet.
//! This is the textbook Helbing social-force model wired to the proven pieces
//! (`SocialForceParams` A/B/lambda getters, `get_social_force_cutoff`, the population grid).
//! shortcut: force formulas, relaxation and speed clamp are Helbing's, not the binary's; replace
//! each function once the PTV step / force routines are decompiled.
//! Exception: with `StepConfig::mean_force` set, the step follows the installed PedestrianModel.dll
//! 2025 (`D:\ptv-re\decomp\PedestrianModel2025`): fellow forces `ComputeForcesWithFellow`
//! (0x18002c8e0), fellow selection `CalculateDistances` (0x18002c300), force assembly and cap
//! 0x18002ad00, wall force `Layer::GetForce` (0x180019740), driving force `CalculateDrivingForce`
//! (0x18002ce40) and the integrator 0x18002bb90 (no speed clamp).
//! shortcut: noise (`CalculateNervousness`, Agent+0x148), the wall-facing slow-down (0x180021590,
//! only for directional objects, none in plain walls) and the heading update are not ported;
//! port them once a scenario has those objects or a noise reference.

use crate::pedestrian::{SocialForceParams, get_social_force_cutoff};
use crate::pedestrian_population::{Agent, AgentPopulation};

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
    /// Within this distance of the goal the desired velocity is zero (m).
    pub goal_radius: f64,
    /// Parameters of the 2025 binary step; `None` keeps the plain Helbing step.
    pub mean_force: Option<MeanForce>,
}

/// Fields of the PedestrianModel `Parameters` block used by the 2025 step beyond
/// `SocialForceParams` (library defaults from `Parameters::Parameters`, 2025 0x18001be50).
/// In this mode `SocialForceParams` keeps its binary meaning: `ap`/`bp` (+0x08/+0x10, defaults
/// 0/10) are the fellow body-contact cap/stiffness, `as_`/`bs` (+0x20/+0x28, Vissim
/// ASocMean/BSocMean) the elliptical term, `lambda` (+0x58) the anisotropy.
#[derive(Clone, Debug, PartialEq)]
pub struct MeanForce {
    /// `+0xa0`, Vissim ASocIso (default 3.0): isotropic term strength.
    pub iso_a: f64,
    /// `+0xa8`, Vissim BSocIso in m (default 0.2): isotropic term range.
    pub iso_b: f64,
    /// `+0x40` (default 100.0): wall contact stiffness, force per m of overlap.
    pub wall_stiffness: f64,
    /// `+0x38` (default 999.0): cap of one wall's contact force.
    pub wall_cap: f64,
    /// `+0x70`, Vissim VD in s (default 2.0): look-ahead applied to the relative velocity.
    pub vd: f64,
    /// `+0xb0`, Vissim ReactToN (default 8).
    pub react_to_n: u32,
    /// `+0x30` (default 10.0): cap on |fellow forces + noise|; walls and drive are added after it.
    pub max_interaction: f64,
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

/// Body radius of an agent: `Agent::value_0x30` (binary Agent+0x30), or `cfg.radius` when unset (0).
// shortcut: 0 means "constructor did not set it" (older callers); upgrade by setting it everywhere.
fn body_radius(a: &Agent, cfg: &StepConfig) -> f64 {
    if a.value_0x30 > 0.0 { a.value_0x30 } else { cfg.radius }
}

/// Repulsion of agent i (at `pi`, heading `e_i`) from agent j, with `rsum = R_i + R_j`:
/// `amp * exp((rsum - d) / range) * w(phi) * cutoff(d) * n_ij`, `w = lambda + (1 - lambda)(1 + cos phi)/2`.
/// `(amp, range)` is `(Ap, Bp)` in plain mode and `(ASocIso, BSocIso)` in mean mode.
pub fn neighbor_force(
    pi: [f64; 2],
    pj: [f64; 2],
    e_i: [f64; 2],
    rsum: f64,
    (amp, range): (f64, f64),
    p: &SocialForceParams,
    cfg: &StepConfig,
) -> [f64; 2] {
    let d = sub(pi, pj);
    let dist = norm(d);
    if dist == 0.0 {
        return [0.0, 0.0]; // coincident agents: direction undefined
    }
    let n = scale(d, 1.0 / dist);
    // The binary floors the distance at 0.1 m inside the exponent.
    let mag = amp
        * ((rsum - dist.max(0.1)) / range).exp()
        * get_social_force_cutoff(cfg.cutoff_distance, dist);
    let cos_phi = -dot(n, e_i);
    let w = p.lambda + (1.0 - p.lambda) * (1.0 + cos_phi) * 0.5;
    scale(n, mag * w)
}

/// Fellow body contact of the 2025 step: `min(cap, overlap * stiffness)` along `n_ij` while the
/// bodies overlap, `cap = P+0x08` (`ap`), `stiffness = P+0x10` (`bp`). Library default cap 0: no force.
pub fn body_contact(pi: [f64; 2], pj: [f64; 2], rsum: f64, p: &SocialForceParams) -> [f64; 2] {
    let d = sub(pi, pj);
    let dist = norm(d);
    let overlap = rsum - dist;
    if dist == 0.0 || overlap <= 0.0 {
        return [0.0, 0.0];
    }
    scale(d, p.ap.min(overlap * p.bp) / dist)
}

/// Elliptical term of `ComputeForcesWithFellow` (Johansson et al. 2007, specification II):
/// `y = VD (v_j - v_i)`, `w = max(d, 0.1) n - y`, `2b = sqrt(max((|w| + max(d, 0.1))^2 - |y|^2, 0.001))`,
/// `f = A exp(-b / B) cutoff(d) (|w| + max(d, 0.1)) / (4b) (w / |w| + n)`, `A`/`B` = `p.as_`/`p.bs`.
/// Only for a fellow ahead of the own velocity; a standing agent gets none (0/0 compares false).
/// The side-preference rotation (`Parameters+0xb8`) is left out: its default angle 0 disables it.
pub fn mean_force(
    pi: [f64; 2],
    vi: [f64; 2],
    pj: [f64; 2],
    vj: [f64; 2],
    p: &SocialForceParams,
    m: &MeanForce,
    cfg: &StepConfig,
) -> [f64; 2] {
    let d = sub(pi, pj);
    let dist = norm(d);
    let cut = get_social_force_cutoff(cfg.cutoff_distance, dist);
    if dist == 0.0 || cut == 0.0 {
        return [0.0, 0.0];
    }
    let n = [d[0] / dist, d[1] / dist];
    let cos = dot(vi, scale(n, -1.0)) / norm(vi);
    if !(0.0 < cos) {
        return [0.0, 0.0];
    }
    let dd = dist.max(0.1);
    let y = scale(sub(vj, vi), m.vd);
    let w = sub(scale(n, dd), y);
    let wn = norm(w);
    let s = wn + dd;
    let b2 = (s * s - dot(y, y)).max(0.001).sqrt();
    let k = s / (b2 * 0.5 * 4.0);
    let e = (-(b2 * 0.5) / p.bs).exp() * cut * p.as_;
    [k * (w[0] / wn + n[0]) * e, k * (w[1] / wn + n[1]) * e]
}

/// `CalculateDistances`: with more than `n` candidates, squared distances go into 128 bins of
/// width `(cell * 5.662511103741872)^2 / 128`; the threshold is the upper edge of the bin where
/// the count reaches `n`. Fellows with `d^2 < threshold` interact. Otherwise `f64::MAX`.
pub fn react_threshold(d2: &[f64], n: u32, cell: f64) -> f64 {
    if d2.len() as u64 <= n as u64 {
        return f64::MAX;
    }
    let width = cell * 5.662511103741872 * cell * 5.662511103741872 * 0.0078125;
    let inv = 1.0 / width;
    let max = d2.iter().fold(0.0, |a: f64, &d| if d <= a { a } else { d });
    let mut hist = [0u32; 128];
    for &d in d2 {
        hist[((d * inv) as u64).min(127) as usize] += (d < max) as u32;
    }
    let (mut cum, mut k) = (0u32, 0usize);
    while k < 128 && cum < n {
        cum += hist[k];
        k += 1;
    }
    k as f64 * width
}

/// Target of the desired direction: `goal`, or, when the straight line to it crosses a wall, the
/// end of the first wall crossed, extended `2 * radius` past it, on the side of the shorter detour.
/// shortcut: one-hop visibility routing stands in for Viswalk's distance-potential direction
/// (the potential branch of `CalculateDrivingForce`); replace once that potential is ported.
pub fn route_aim(pos: [f64; 2], goal: [f64; 2], walls: &[Wall], radius: f64) -> [f64; 2] {
    let r = sub(goal, pos);
    let mut first: Option<(f64, &Wall)> = None;
    for w in walls {
        let s = sub(w.b, w.a);
        let den = r[0] * s[1] - r[1] * s[0];
        if den == 0.0 {
            continue;
        }
        let q = sub(w.a, pos);
        let t = (q[0] * s[1] - q[1] * s[0]) / den;
        let u = (q[0] * r[1] - q[1] * r[0]) / den;
        if t > 0.0 && t <= 1.0 && (0.0..=1.0).contains(&u) && first.is_none_or(|(ft, _)| t < ft) {
            first = Some((t, w));
        }
    }
    let Some((_, w)) = first else { return goal };
    let past = |end: [f64; 2], other: [f64; 2]| add(end, scale(unit(sub(end, other)), 2.0 * radius));
    let (p, q) = (past(w.a, w.b), past(w.b, w.a));
    let detour = |c: [f64; 2]| norm(sub(c, pos)) + norm(sub(goal, c));
    if detour(p) <= detour(q) { p } else { q }
}

/// Vector from the closest point of `wall` to `pos`, and its length.
fn wall_offset(pos: [f64; 2], wall: &Wall) -> ([f64; 2], f64) {
    let ab = sub(wall.b, wall.a);
    let len2 = dot(ab, ab);
    let t = if len2 > 0.0 {
        (dot(sub(pos, wall.a), ab) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let d = sub(pos, add(wall.a, scale(ab, t)));
    (d, norm(d))
}

/// Plain-mode wall repulsion from the closest point: `As * exp((r - d) / Bs) * cutoff(d) * n`.
pub fn wall_force(pos: [f64; 2], wall: &Wall, r: f64, p: &SocialForceParams, cfg: &StepConfig) -> [f64; 2] {
    let (d, dist) = wall_offset(pos, wall);
    if dist == 0.0 {
        return [0.0, 0.0];
    }
    let mag = p.as_
        * ((r - dist) / p.bs).exp()
        * get_social_force_cutoff(cfg.cutoff_distance, dist);
    scale(scale(d, 1.0 / dist), mag)
}

/// Mean-mode wall force of `Layer::GetForce` (0x180019740): a contact spring, zero outside the
/// agent radius `r`, else `min(cap, (r - d) * stiffness)` pushing away from the closest point.
pub fn wall_contact(pos: [f64; 2], wall: &Wall, r: f64, stiffness: f64, cap: f64) -> [f64; 2] {
    let (d, dist) = wall_offset(pos, wall);
    if dist == 0.0 || dist > r {
        return [0.0, 0.0];
    }
    scale(d, cap.min((r - dist) * stiffness) / dist)
}

/// One synchronous step: all forces from the pre-step positions, then the binary integrator
/// (`v += F dt`, `x += v dt + F dt^2 / 2`, 0x18002bb90), then re-bucket agents whose grid cell changed.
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
        let aim = route_aim(a.pos, m.goal, walls, cfg.radius);
        let e = unit(sub(aim, a.pos));
        let mut f = goal_force(a.pos, m.vel, aim, a.desired_speed, cfg);
        let r_i = body_radius(a, cfg);
        let (cx, cy) = a.cell;
        // determinism: force sum order = cells row-major, then bucket insertion order.
        let mut fellows: Vec<usize> = Vec::new();
        for iy in (cy - ry).max(0)..=(cy + ry).min(grid.ny - 1) {
            for ix in (cx - rx).max(0)..=(cx + rx).min(grid.nx - 1) {
                fellows.extend(pop.cells[grid.cell_index((ix, iy))].iter().copied().filter(|&j| j != i));
            }
        }
        match &cfg.mean_force {
            None => {
                for &j in &fellows {
                    let rsum = r_i + body_radius(&pop.agents[j], cfg);
                    let pj = pop.agents[j].pos;
                    f = add(f, neighbor_force(a.pos, pj, e, rsum, (p.ap, p.bp), p, cfg));
                }
                for w in walls {
                    f = add(f, wall_force(a.pos, w, r_i, p, cfg));
                }
            }
            Some(mf) => {
                let d2: Vec<f64> = fellows
                    .iter()
                    .map(|&j| {
                        let d = sub(a.pos, pop.agents[j].pos);
                        dot(d, d)
                    })
                    .collect();
                let thr = react_threshold(&d2, mf.react_to_n, grid.cell_size[0]);
                let mut inter = [0.0, 0.0];
                for (k, &j) in fellows.iter().enumerate() {
                    if d2[k] < thr {
                        let pj = pop.agents[j].pos;
                        let rsum = r_i + body_radius(&pop.agents[j], cfg);
                        inter = add(inter, body_contact(a.pos, pj, rsum, p));
                        inter = add(inter, neighbor_force(a.pos, pj, e, rsum, (mf.iso_a, mf.iso_b), p, cfg));
                        inter = add(inter, mean_force(a.pos, m.vel, pj, motion[j].vel, p, mf, cfg));
                    }
                }
                let s = norm(inter);
                if mf.max_interaction < s {
                    inter = scale([inter[0] / s, inter[1] / s], mf.max_interaction);
                }
                // Walls come after the fellow cap, as in the binary (0x18002ad00).
                f = add(f, inter);
                for w in walls {
                    f = add(f, wall_contact(a.pos, w, r_i, mf.wall_stiffness, mf.wall_cap));
                }
            }
        }
        forces.push(f);
    }

    // shortcut: the binary also adds dt * (G+0x40, G+0x48), a world drift from GlobalParameters
    // (0x18002bb90, via World+0x2b0). Not recovered, so it is left out; add it when the writer is found.
    for i in 0..n {
        let f = forces[i];
        let v = add(motion[i].vel, scale(f, cfg.dt));
        motion[i].vel = v;
        let a = &mut pop.agents[i];
        a.pos = add(a.pos, add(scale(v, cfg.dt), scale(f, 0.5 * cfg.dt * cfg.dt)));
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
            goal_radius: 0.1,
            mean_force: None,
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
        // x = v dt + F dt^2 / 2 with F = v / dt.
        assert!((p.agents[0].pos[0] - 0.15 * v).abs() < 1e-12);
        assert_eq!(p.agents[0].pos[1], 0.0);
    }

    #[test]
    fn integrator_adds_half_a_dt_squared() {
        // Hand-computed, tau = 0.5, dt = 0.1, v0 = 1.34, goal far ahead on +x. F = (v0 - v) / tau.
        let mut p = pop();
        put(&mut p, [0.0, 0.0]);
        let mut m = [Motion { vel: [0.0, 0.0], goal: [10.0, 0.0] }];
        step(&mut p, &mut m, &[P], &[], &cfg());
        // Step 1: F = 2.68, v = 0.268, x = 0.0268 + 0.5 * 2.68 * 0.01 = 0.0402.
        assert!((m[0].vel[0] - 0.268).abs() < 1e-12);
        assert!((p.agents[0].pos[0] - 0.0402).abs() < 1e-12);
        step(&mut p, &mut m, &[P], &[], &cfg());
        // Step 2: F = (1.34 - 0.268) / 0.5 = 2.144, v = 0.4824, x = 0.0402 + 0.04824 + 0.01072.
        assert!((m[0].vel[0] - 0.4824).abs() < 1e-12);
        assert!((p.agents[0].pos[0] - 0.09916).abs() < 1e-12);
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
    fn beyond_cutoff_no_force_and_no_speed_clamp() {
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
        // Agent 1 is on its goal (desired velocity 0): v = 9 + (0 - 9) / 0.5 * 0.1 = 7.2, no clamp.
        assert!((m[1].vel[0] - 7.2).abs() < 1e-12);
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

    /// Cross of two 3 m corridors (|y| <= 1.5 and |x| <= 1.5, arms to 30 m), as in
    /// analysis/pedestrian_validation_real.md.
    fn cross_walls() -> Vec<Wall> {
        let (w, l) = (1.5, 30.0);
        let mut walls = Vec::new();
        for s in [-1.0, 1.0] {
            for t in [-1.0, 1.0] {
                walls.push(Wall { a: [t * w, s * w], b: [t * l, s * w] });
                walls.push(Wall { a: [s * w, t * w], b: [s * w, t * l] });
            }
        }
        walls
    }

    #[test]
    fn agent_pushed_into_side_arm_walks_back_out() {
        // Seed-42 agent 59-like case: W-bound, pushed into the S-N arm against its x = -1.5 wall.
        // A straight goal at (-1000, 0) used to hold it there (wall force = goal force, < 1 m in 30 s).
        let vw = SocialForceParams { ap: 2.72, bp: 0.2, as_: 2.72, bs: 0.2, lambda: 0.176 };
        let c = StepConfig { tau: 0.4, radius: 0.25, ..cfg() };
        let walls = cross_walls();
        assert_eq!(route_aim([-1.25, 6.4], [-1000.0, 0.0], &walls, 0.25), [-1.5, 1.0]);
        let mut p = AgentPopulation::new(GridSpec {
            origin: [-60.0, -60.0],
            cell_size: [1.0, 1.0],
            nx: 120,
            ny: 120,
        });
        put(&mut p, [-1.25, 6.4]);
        let mut m = [Motion { vel: [0.0, 0.0], goal: [-1000.0, 0.0] }];
        for _ in 0..300 {
            step(&mut p, &mut m, &[vw], &walls, &c);
        }
        let [x, y] = p.agents[0].pos;
        assert!(y.abs() < 1.5 && x < -10.0, "still stuck at ({x}, {y})");
    }

    #[test]
    fn route_aim_keeps_visible_goal() {
        let walls = cross_walls();
        assert_eq!(route_aim([-20.0, 1.4], [1000.0, 0.0], &walls, 0.25), [1000.0, 0.0]);
        assert_eq!(route_aim([1.4, -20.0], [0.0, 1000.0], &walls, 0.25), [0.0, 1000.0]);
    }

    #[test]
    fn mean_force_matches_elliptical_closed_form() {
        let p = SocialForceParams { ap: 0.0, bp: 10.0, as_: 0.4, bs: 2.8, lambda: 0.0 };
        let m = MeanForce { iso_a: 3.0, iso_b: 0.2, wall_stiffness: 100.0, wall_cap: 999.0, vd: 3.0, react_to_n: 8, max_interaction: 10.0 };
        let (pi, vi, pj, vj) = ([0.0, 0.0], [1.0, 0.1], [2.0, 0.5], [-0.8, 0.0]);
        let f = mean_force(pi, vi, pj, vj, &p, &m, &cfg());
        // Johansson et al. (2007) spec II with dt = VD, written independently of mean_force.
        let d = sub(pi, pj);
        let y = scale(sub(vj, vi), 3.0);
        let dy = sub(d, y);
        let b = 0.5 * ((norm(d) + norm(dy)).powi(2) - dot(y, y)).sqrt();
        let g = 0.4 * (-b / 2.8).exp() * (norm(d) + norm(dy)) / (2.0 * b) * 0.5;
        let want = scale(add(unit(d), unit(dy)), g);
        assert!((f[0] - want[0]).abs() < 1e-12 && (f[1] - want[1]).abs() < 1e-12, "{f:?} vs {want:?}");
        assert!(f[1] < 0.0, "fellow up-right pushes i down: {f:?}");
        // Fellow behind the own velocity, or a standing agent: no mean force.
        assert_eq!(mean_force(pi, [-1.0, 0.0], pj, vj, &p, &m, &cfg()), [0.0, 0.0]);
        assert_eq!(mean_force(pi, [0.0, 0.0], pj, vj, &p, &m, &cfg()), [0.0, 0.0]);
        // Beyond the cutoff.
        assert_eq!(mean_force(pi, vi, [3.5, 0.0], vj, &p, &m, &cfg()), [0.0, 0.0]);
    }

    fn mean_cfg() -> StepConfig {
        StepConfig {
            mean_force: Some(MeanForce {
                iso_a: 3.0,
                iso_b: 0.2,
                wall_stiffness: 100.0,
                wall_cap: 999.0,
                vd: 3.0,
                react_to_n: 8,
                max_interaction: 10.0,
            }),
            ..cfg()
        }
    }

    #[test]
    fn mean_mode_isotropic_uses_iso_params_not_ap_bp() {
        // ap = 0 (body-contact cap): only the iso term (ASocIso 3.0, BSocIso 0.2) can push.
        let p = SocialForceParams { ap: 0.0, bp: 10.0, as_: 0.0, bs: 2.8, lambda: 0.5 };
        let mut pop = pop();
        put(&mut pop, [-0.5, 0.0]);
        put(&mut pop, [0.5, 0.0]);
        let mut m = [
            Motion { vel: [0.0, 0.0], goal: [-0.5, 0.0] },
            Motion { vel: [0.0, 0.0], goal: [0.5, 0.0] },
        ];
        step(&mut pop, &mut m, &[p], &[], &mean_cfg());
        // rsum 0.4, d 1.0, heading 0 -> w = 0.75.
        let f = 3.0 * ((0.4_f64 - 1.0) / 0.2).exp() * 0.75;
        assert!((m[0].vel[0] + f * 0.1).abs() < 1e-12, "{:?}", m[0].vel);
    }

    #[test]
    fn mean_mode_wall_is_contact_spring_outside_the_cap() {
        // Agent radius 0.25, 0.2 m above a wall: contact force (0.25 - 0.2) * 100 = 5 N/kg.
        let p = SocialForceParams { ap: 0.0, bp: 10.0, as_: 0.4, bs: 2.8, lambda: 0.176 };
        let wall = Wall { a: [-5.0, 0.0], b: [5.0, 0.0] };
        let run = |y: f64, mf: MeanForce| {
            let mut pop = pop();
            put(&mut pop, [0.0, y]);
            pop.agents[0].value_0x30 = 0.25;
            let mut m = [Motion { vel: [0.0, 0.0], goal: [0.0, y] }];
            let c = StepConfig { mean_force: Some(mf), ..cfg() };
            step(&mut pop, &mut m, &[p], &[wall], &c);
            m[0].vel
        };
        let base = MeanForce {
            iso_a: 3.0, iso_b: 0.2, wall_stiffness: 100.0, wall_cap: 999.0,
            vd: 3.0, react_to_n: 8, max_interaction: 10.0,
        };
        let near = |v: [f64; 2], want: f64| {
            assert!(v[0].abs() < 1e-12 && (v[1] - want).abs() < 1e-12, "{v:?} vs {want}");
        };
        near(run(0.2, base.clone()), 5.0 * 0.1);
        // Walls are added after the fellow cap, so a zero fellow cap leaves the wall force intact.
        near(run(0.2, MeanForce { max_interaction: 0.0, ..base.clone() }), 5.0 * 0.1);
        near(run(0.2, MeanForce { wall_cap: 2.0, ..base.clone() }), 2.0 * 0.1);
        // Outside the radius (0.3 > 0.25) there is no wall force at all.
        near(run(0.3, base), 0.0);
    }

    #[test]
    fn react_threshold_is_histogram_bin_edge() {
        let d2: Vec<f64> = (1..=10).map(|k| 0.1 * k as f64).collect();
        let width = 5.662511103741872 * 5.662511103741872 * 0.0078125;
        // Bins of 0.2505 m^2 hold 2, 3, 2, 2 (the maximum 1.0 is not counted): 8 reached in bin 3.
        assert_eq!(react_threshold(&d2, 8, 1.0), 4.0 * width);
        assert_eq!(react_threshold(&d2[..8], 8, 1.0), f64::MAX);
    }
}
