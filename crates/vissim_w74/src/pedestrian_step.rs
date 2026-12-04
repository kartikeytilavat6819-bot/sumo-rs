//! Deterministic social-force movement step over `AgentPopulation`.
//!
//! NOT recovered from the binary: the PedestrianModel2027 step function is not decompiled yet.
//! This is the textbook Helbing social-force model wired to the proven pieces
//! (`SocialForceParams` A/B/lambda getters, `get_social_force_cutoff`, the population grid).
//! shortcut: force formulas and relaxation are Helbing's, not the binary's; replace each function
//! once the PTV step / force routines are decompiled.
//! Exception: with `StepConfig::mean_force` set, the step follows the installed PedestrianModel.dll
//! 2025 (`D:\ptv-re\decomp\PedestrianModel2025`): fellow forces `ComputeForcesWithFellow`
//! (0x18002c8e0), fellow selection `CalculateDistances` (0x18002c300), force assembly and cap
//! 0x18002ad00, wall force `Layer::GetForce` (0x180019740), driving force `CalculateDrivingForce`
//! (0x18002ce40) and the integrator 0x18002bb90 (no speed clamp).
//! shortcut: noise (`CalculateNervousness`, Agent+0x148), the wall-facing slow-down (0x180021590,
//! only for directional objects, none in plain walls) and the heading update are not ported;
//! port them once a scenario has those objects or a noise reference.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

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
    /// Heading mode of `CalculateDrivingForce` (0x18002ce40): `Agent+0x108 & 3 == 0`, the library
    /// default after the constructor, uses the straight line to the target and ignores the potential.
    /// `false` keeps the potential for every agent (the earlier port behaviour).
    pub straight_heading: bool,
    /// Opt-in D3 variant: the anisotropy heading `e_i` of the isotropic term is `(0, 0)` for every
    /// agent, so `w = (1 + lambda)/2`. This is what the binary gives when `Agent+0x108 & 3 != 0` and
    /// `Agent+0xd0` was never written for the walker (0x18002c8e0.c:89-109). Default `false`.
    pub zero_anisotropy_dir: bool,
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

/// `(v0 * e - v) / tau` with `e = dir`, desired velocity zero within `goal_radius` of `goal`.
pub fn goal_force(
    pos: [f64; 2],
    vel: [f64; 2],
    goal: [f64; 2],
    dir: [f64; 2],
    v0: f64,
    cfg: &StepConfig,
) -> [f64; 2] {
    let desired = if norm(sub(goal, pos)) <= cfg.goal_radius {
        [0.0, 0.0]
    } else {
        scale(dir, v0)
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
    // The binary floors the distance at 0.1 m in the overlap (0x18002c8e0.c:110-111), as in `neighbor_force`.
    let overlap = rsum - dist.max(0.1);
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

/// Grid cell of the distance potential (m).
// shortcut: the binary's grid resolution is not recovered; 0.5 m keeps each wall band two cells thick.
const POTENTIAL_CELL: f64 = 0.5;

/// Propagation moves: the 8 neighbours plus the 8 knight moves (cost = Euclidean length).
const MOVES: [(i64, i64); 16] = [
    (0, 1), (1, 1), (1, 0), (1, -1), (0, -1), (-1, -1), (-1, 0), (-1, 1),
    (1, 2), (2, 1), (2, -1), (1, -2), (-1, -2), (-2, -1), (-2, 1), (-1, 2),
];

/// Neighbour offsets in the binary's order (0x180024540): N, NE, E, SE, S, SW, W, NW.
const NEIGHBOURS: [(i64, i64); 8] = [(0, 1), (1, 1), (1, 0), (1, -1), (0, -1), (-1, -1), (-1, 0), (-1, 1)];

/// Distance potential toward one goal, over a grid that covers the walls plus 1 m.
// shortcut: the binary reads a model-owned static potential (GenericModel::GetOrCreateStaticPotentialField,
// its update rule not recovered). Here it is a Dijkstra from the free cell nearest the goal, 8-neighbour
// Euclidean-length costs over the 16 moves, built on every call (no cache); blocked = cell centre
// closer than max(radius, cell) to a wall, so every wall band is at least two cells thick. With only
// the 8 neighbours (diagonal sqrt(2)) the distance grows at a constant 0.41 per metre of lateral offset,
// which pulled all agents onto the corridor centre line and jammed them (stuck 35-45 in that run).
// Direction extraction follows CalculateDrivingForce (0x18002ce40) with FUN_180024350 / FUN_180024540.
#[derive(Clone, Debug)]
pub struct DistancePotential {
    origin: [f64; 2],
    nx: usize,
    ny: usize,
    /// Distance from the goal in cells; `INFINITY` for blocked or unreachable cells.
    dist: Vec<f64>,
}

impl DistancePotential {
    /// `None` without walls or without a free cell.
    pub fn new(walls: &[Wall], radius: f64, goal: [f64; 2]) -> Option<Self> {
        if walls.is_empty() {
            return None;
        }
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for p in walls.iter().flat_map(|w| [w.a, w.b]) {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let origin = [lo[0] - 1.0, lo[1] - 1.0];
        let nx = ((hi[0] - lo[0] + 2.0) / POTENTIAL_CELL).ceil() as usize + 1;
        let ny = ((hi[1] - lo[1] + 2.0) / POTENTIAL_CELL).ceil() as usize + 1;
        let centre = |c: usize| {
            [
                origin[0] + ((c % nx) as f64 + 0.5) * POTENTIAL_CELL,
                origin[1] + ((c / nx) as f64 + 0.5) * POTENTIAL_CELL,
            ]
        };
        let clear = radius.max(POTENTIAL_CELL);
        let free: Vec<bool> = (0..nx * ny)
            .map(|c| walls.iter().all(|w| wall_offset(centre(c), w).1 >= clear))
            .collect();
        // Seeds: free cells within one cell of the nearest free cell to the goal (clamped onto the grid
        // when it lies outside). A region, not one cell, so no tie-break makes the field symmetric.
        let g = [
            goal[0].clamp(origin[0], origin[0] + nx as f64 * POTENTIAL_CELL),
            goal[1].clamp(origin[1], origin[1] + ny as f64 * POTENTIAL_CELL),
        ];
        let to_goal = |c: usize| norm(sub(centre(c), g));
        let near = (0..nx * ny).filter(|&c| free[c]).map(to_goal).fold(f64::INFINITY, f64::min);
        if !near.is_finite() {
            return None;
        }
        // Integer costs in units of 1/1000 cell keep the heap order exact.
        let mut best = vec![u64::MAX; nx * ny];
        let mut heap = BinaryHeap::new();
        for s in (0..nx * ny).filter(|&c| free[c] && to_goal(c) <= near + POTENTIAL_CELL) {
            best[s] = 0;
            heap.push(Reverse((0u64, s)));
        }
        while let Some(Reverse((d, c))) = heap.pop() {
            if d > best[c] {
                continue;
            }
            let (x, y) = ((c % nx) as i64, (c / nx) as i64);
            for (dx, dy) in MOVES {
                let (u, v) = (x + dx, y + dy);
                if u < 0 || v < 0 || u >= nx as i64 || v >= ny as i64 {
                    continue;
                }
                let j = v as usize * nx + u as usize;
                if !free[j] {
                    continue;
                }
                let nd = d + ((((dx * dx + dy * dy) as f64).sqrt() * 1000.0).round() as u64);
                if nd < best[j] {
                    best[j] = nd;
                    heap.push(Reverse((nd, j)));
                }
            }
        }
        let dist = best
            .iter()
            .map(|&d| if d == u64::MAX { f64::INFINITY } else { d as f64 / 1000.0 })
            .collect();
        Some(Self { origin, nx, ny, dist })
    }

    /// Unit desired direction at `pos`, or `None` when the gradient is short or `pos` is outside the grid.
    /// The gradient is the descent direction of the distance: 4-neighbour differences where the centre
    /// is valid (one-sided at invalid neighbours), else the step to the lowest valid neighbour.
    /// Accepted only when |g| > 0.5 cells (`0.25 < g.g`), as the binary does. The binary blends it with
    /// the previous heading and limits the turn per step; neither is ported (see `step`).
    pub fn direction(&self, pos: [f64; 2]) -> Option<[f64; 2]> {
        let (nx, ny) = (self.nx as i64, self.ny as i64);
        // Truncate toward zero and clamp to the grid as the binary does; border cells get no gradient.
        let x = (((pos[0] - self.origin[0]) / POTENTIAL_CELL) as i64).clamp(0, nx - 1);
        let y = (((pos[1] - self.origin[1]) / POTENTIAL_CELL) as i64).clamp(0, ny - 1);
        if x < 1 || y < 1 || x > nx - 2 || y > ny - 2 {
            return None;
        }
        let d = |u: i64, v: i64| self.dist[(v * nx + u) as usize];
        let ok = |u: i64, v: i64| d(u, v).is_finite();
        // One axis of FUN_180024350: `lo` and `hi` are the two neighbours along the axis, `mid` the centre.
        let axis = |lo_ok: bool, hi_ok: bool, lo: f64, hi: f64, mid: f64| match (lo_ok, hi_ok) {
            (false, false) => 0.0,
            (false, true) => 2.0 * (mid - hi),
            (true, false) => 2.0 * (lo - mid),
            (true, true) => lo - hi,
        };
        let g = if ok(x, y) {
            let (l, r, dn, up) = ((x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1));
            let mid = d(x, y);
            [
                axis(ok(l.0, l.1), ok(r.0, r.1), d(l.0, l.1), d(r.0, r.1), mid),
                axis(ok(dn.0, dn.1), ok(up.0, up.1), d(dn.0, dn.1), d(up.0, up.1), mid),
            ]
        } else {
            // FUN_180024540: a blocked centre steps toward the lowest valid neighbour (first on ties).
            let mut best: Option<(f64, [f64; 2])> = None;
            for (dx, dy) in NEIGHBOURS {
                if ok(x + dx, y + dy) && best.is_none_or(|(b, _)| d(x + dx, y + dy) < b) {
                    best = Some((d(x + dx, y + dy), [dx as f64, dy as f64]));
                }
            }
            best.map_or([0.0, 0.0], |(_, o)| unit(o))
        };
        (dot(g, g) > 0.25).then(|| unit(g))
    }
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

    // One distance potential per distinct goal. Without walls the straight line to the goal is used
    // (the binary's flags&3 == 0 branch; the two agree in open space).
    let straight = cfg.mean_force.as_ref().is_some_and(|mf| mf.straight_heading);
    let mut fields: Vec<([f64; 2], DistancePotential)> = Vec::new();
    for m in motion.iter() {
        if !straight && !walls.is_empty() && !fields.iter().any(|(g, _)| *g == m.goal) {
            if let Some(f) = DistancePotential::new(walls, cfg.radius, m.goal) {
                fields.push((m.goal, f));
            }
        }
    }
    let mut forces = Vec::with_capacity(n);
    for i in 0..n {
        let a = &pop.agents[i];
        let p = &params[a.parameters];
        let m = &motion[i];
        let dir = fields
            .iter()
            .find(|(g, _)| *g == m.goal)
            .and_then(|(_, f)| f.direction(a.pos))
            .unwrap_or_else(|| unit(sub(m.goal, a.pos)));
        let e = dir;
        let mut f = goal_force(a.pos, m.vel, m.goal, dir, a.desired_speed, cfg);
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
                let e_w = if mf.zero_anisotropy_dir { [0.0, 0.0] } else { e };
                let mut inter = [0.0, 0.0];
                for (k, &j) in fellows.iter().enumerate() {
                    if d2[k] < thr {
                        let pj = pop.agents[j].pos;
                        let rsum = r_i + body_radius(&pop.agents[j], cfg);
                        inter = add(inter, body_contact(a.pos, pj, rsum, p));
                        inter = add(inter, neighbor_force(a.pos, pj, e_w, rsum, (mf.iso_a, mf.iso_b), p, cfg));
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
        // Standing in the N arm, the potential sends it back down toward the crossing, not into the wall.
        let d = DistancePotential::new(&walls, 0.25, [-1000.0, 0.0]).unwrap().direction([-1.25, 6.4]).unwrap();
        assert!(d[1] < 0.0, "{d:?}");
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
    fn potential_lattice_pull_in_a_corridor_is_bounded() {
        // Corridor |y| < 1.5, goal on the axis: an agent 0.75 m off-axis, 35 m away. The lattice residual
        // of the 16 moves is sqrt(a^2 + 1) - a = 0.236 per cell of offset for the knight move, so the
        // tilt is about 0.23 toward the axis, constant with distance. Guards against regressing to the
        // 8-neighbour pull (0.41).
        let walls = [
            Wall { a: [-30.0, 1.5], b: [30.0, 1.5] },
            Wall { a: [-30.0, -1.5], b: [30.0, -1.5] },
        ];
        let pot = DistancePotential::new(&walls, 0.264, [25.0, 0.0]).unwrap();
        let d = pot.direction([-10.0, 0.75]).unwrap();
        assert!(d[0] > 0.9 && d[1].abs() < 0.3, "lateral pull toward the axis: {d:?}");
    }

    #[test]
    fn potential_gradient_bends_around_a_wall() {
        // Wall x = 0 for |y| <= 2 with a floor at y = -4 so the grid covers the agent at (-2, 0).
        // The straight line from (-2, 0.3) to the goal (2, 0) runs into the wall. Off the symmetry axis
        // y = 0, where the y gradient would vanish and both detours tie.
        let walls = [
            Wall { a: [0.0, -2.0], b: [0.0, 2.0] },
            Wall { a: [-4.0, -4.0], b: [4.0, -4.0] },
        ];
        let pot = DistancePotential::new(&walls, 0.25, [2.0, 0.0]).unwrap();
        let d = pot.direction([-2.0, 0.3]).unwrap();
        assert!(d[1].abs() > 0.2, "gradient goes straight into the wall: {d:?}");
        // Follow the field: it must pass the wall's end, never the wall itself.
        let (mut p, mut crossed) = ([-2.0, 0.3], false);
        for _ in 0..200 {
            let Some(d) = pot.direction(p) else { break };
            let q = add(p, scale(d, 0.1));
            if p[0] < 0.0 && q[0] >= 0.0 {
                assert!(q[1].abs() > 2.0, "crossed the wall at {q:?}");
                crossed = true;
            }
            p = q;
        }
        assert!(crossed, "never got past the wall, ended at {p:?}");
    }

    #[test]
    fn mean_force_matches_elliptical_closed_form() {
        let p = SocialForceParams { ap: 0.0, bp: 10.0, as_: 0.4, bs: 2.8, lambda: 0.0 };
        let m = MeanForce { iso_a: 3.0, iso_b: 0.2, wall_stiffness: 100.0, wall_cap: 999.0, vd: 3.0, react_to_n: 8, max_interaction: 10.0, straight_heading: false, zero_anisotropy_dir: false };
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
                straight_heading: false,
                zero_anisotropy_dir: false,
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
    fn body_contact_floors_distance_at_0_1_m() {
        // Closed form: overlap = rsum - max(d, 0.1) = 0.5 - 0.1 = 0.4 (not 0.49); bp = 1 keeps min(ap, 0.4 * 1) = 0.4.
        let p = SocialForceParams { ap: 2.0, bp: 1.0, as_: 0.0, bs: 1.0, lambda: 0.5 };
        let f = body_contact([0.01, 0.0], [0.0, 0.0], 0.5, &p);
        assert!((f[0] - 0.4).abs() < 1e-12 && f[1] == 0.0, "{f:?}");
    }

    #[test]
    fn straight_heading_ignores_the_potential() {
        // Walls with an obstacle directly between agent and goal. The potential bends the heading;
        // straight_heading keeps the line from the agent to the goal.
        let walls = [Wall { a: [0.0, -2.0], b: [0.0, 2.0] }, Wall { a: [-4.0, -4.0], b: [4.0, -4.0] }];
        let p = SocialForceParams { ap: 0.0, bp: 10.0, as_: 0.0, bs: 1.0, lambda: 0.5 };
        let run = |straight: bool| {
            let mut pop = pop();
            put(&mut pop, [-2.0, 0.3]);
            let mut m = [Motion { vel: [0.0, 0.0], goal: [2.0, 0.0] }];
            let mf = MeanForce { straight_heading: straight, ..mean_cfg().mean_force.unwrap() };
            let c = StepConfig { mean_force: Some(mf), ..cfg() };
            step(&mut pop, &mut m, &[p], &walls, &c);
            m[0].vel
        };
        // Straight line from (-2, 0.3) to (2, 0): direction (4, -0.3), so vy/vx = -0.3/4.
        let straight = run(true);
        assert!((straight[1] / straight[0] + 0.3 / 4.0).abs() < 1e-12, "{straight:?}");
        let bent = run(false);
        assert!((bent[1] / bent[0] + 0.3 / 4.0).abs() > 1e-3, "potential should bend the heading: {bent:?}");
    }

    #[test]
    fn zero_anisotropy_dir_gives_half_plus_lambda_weight() {
        // Agent 0 moves at its desired speed along +x (goal force 0), fellow 1 m ahead on +x, so the
        // isotropic push is along -x with cos phi = 1: w = 1 normally, (1 + lambda)/2 with the switch.
        let p = SocialForceParams { ap: 0.0, bp: 10.0, as_: 0.0, bs: 2.8, lambda: 0.5 };
        let run = |zero: bool| {
            let mut pop = pop();
            put(&mut pop, [-0.5, 0.0]);
            put(&mut pop, [0.5, 0.0]);
            pop.agents[0].desired_speed = 1.0;
            let mut m = [
                Motion { vel: [1.0, 0.0], goal: [5.0, 0.0] },
                Motion { vel: [0.0, 0.0], goal: [0.5, 0.0] },
            ];
            let mf = MeanForce { zero_anisotropy_dir: zero, ..mean_cfg().mean_force.unwrap() };
            let c = StepConfig { mean_force: Some(mf), ..cfg() };
            step(&mut pop, &mut m, &[p], &[], &c);
            m[0].vel[0]
        };
        let f = 3.0 * ((0.4_f64 - 1.0) / 0.2).exp();
        assert!((run(false) - (1.0 - f * 1.0 * 0.1)).abs() < 1e-12, "{}", run(false));
        assert!((run(true) - (1.0 - f * 0.75 * 0.1)).abs() < 1e-12, "{}", run(true));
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
            vd: 3.0, react_to_n: 8, max_interaction: 10.0, straight_heading: false,
            zero_anisotropy_dir: false,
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
