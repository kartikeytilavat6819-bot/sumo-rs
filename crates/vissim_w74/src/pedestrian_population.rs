//! Port of PedestrianModel2027 `AgentPopulation::{AddAgent, CreateAgent, IterateNeighbors}`
//! (0x180003b00, 0x180003cf0, 0x180003930) and `World::GetSocialForceCutoff` (0x18002b950).
//!
//! Raw pointers/offsets are replaced by typed records: agents live in `AgentPopulation::agents`
//! and are referred to by index. Fields whose meaning is not proven by these four functions are
//! named by their byte offset and marked UNPROVEN.

/// Spatial grid header (`*(this + 0x30)`).
#[derive(Clone, Debug, PartialEq)]
pub struct GridSpec {
    /// +0x08 / +0x10.
    pub origin: [f64; 2],
    /// +0x18 / +0x20 (divided with one `divpd`).
    pub cell_size: [f64; 2],
    /// +0x28.
    pub nx: i32,
    /// +0x2c.
    pub ny: i32,
}

impl GridSpec {
    /// The inlined cell computation shared by AddAgent and CreateAgent:
    /// `maxpd(minpd((p - origin) / size, n - 1), 0)` then truncating `(int)` casts.
    pub fn cell_of(&self, x: f64, y: f64) -> (i32, i32) {
        // minpd/maxpd return the second operand when the compare is false (incl. NaN).
        let minpd = |a: f64, b: f64| if a < b { a } else { b };
        let maxpd = |a: f64, b: f64| if a > b { a } else { b };
        let fx = maxpd(
            minpd(
                (x - self.origin[0]) / self.cell_size[0],
                self.nx as f64 - 1.0,
            ),
            0.0,
        );
        let fy = maxpd(
            minpd(
                (y - self.origin[1]) / self.cell_size[1],
                self.ny as f64 - 1.0,
            ),
            0.0,
        );
        (fx as i32, fy as i32)
    }

    /// Row-major index `iy * nx + ix` used by both cell arrays.
    pub fn cell_index(&self, cell: (i32, i32)) -> usize {
        (cell.1 * self.nx + cell.0) as usize
    }
}

/// `AgentTemplate` fields read by CreateAgent.
#[derive(Clone, Debug, PartialEq)]
pub struct AgentTemplate {
    /// +0x08: `Parameters*` forwarded to `Agent::Agent`. UNPROVEN identity; kept as an opaque id.
    pub parameters: usize,
    /// +0x10: low bit copied into Agent +0x108. UNPROVEN meaning.
    pub flag_0x10: bool,
    /// +0x14: int stored (sign-extended) at Agent +0x70 and passed to the speed sampler.
    /// UNPROVEN meaning (group / distribution selector).
    pub group_0x14: i32,
}

/// Agent record (0x218 bytes in the binary); only fields touched here.
#[derive(Clone, Debug, PartialEq)]
pub struct Agent {
    /// +0x00 / +0x08: position, zeroed by CreateAgent.
    pub pos: [f64; 2],
    /// +0x30: result of FUN_180001390(param_3, rng). UNPROVEN meaning.
    pub value_0x30: f64,
    /// +0x38 / +0x3c: grid cell (ix, iy).
    pub cell: (i32, i32),
    /// +0x70: `(i64)template.group_0x14`. UNPROVEN meaning.
    pub group_0x70: i64,
    /// +0x108 bit 0: copied from template +0x10. UNPROVEN meaning.
    pub flag_0x108: bool,
    /// +0x110: clamped desired speed (m/s), see `desired_speed_from_draw`.
    pub desired_speed: f64,
    /// `Agent::Agent` arguments: 1.0 constant (UNPROVEN meaning), parameters, u64 id, int.
    pub ctor_scale: f64,
    pub parameters: usize,
    pub id: u64,
    /// int `param_1` of CreateAgent. UNPROVEN meaning (type / origin index).
    pub kind: i32,
}

/// Random draws CreateAgent takes from the agent's own RNG (Agent +0x120).
/// shortcut: samplers FUN_180001390 / FUN_180002cb0 are not decompiled here, so callers supply
/// their results; upgrade once those functions are ported.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CreateDraws {
    /// FUN_180001390(param_3, rng) -> Agent +0x30.
    pub value_0x30: f64,
    /// FUN_180002cb0(group, rng); presumably a standard-normal draw (UNPROVEN).
    pub speed_draw: f64,
}

/// `d * 0.7140741917751113 + 1.34` clamped to [0.67, 2.01] (literal 2.0100000000000002).
pub fn desired_speed_from_draw(d: f64) -> f64 {
    let v = d * 0.7140741917751113 + 1.34;
    let mut r = 0.67;
    if 0.67 <= v {
        r = 2.0100000000000002;
        if v <= 2.0100000000000002 {
            r = v;
        }
    }
    r
}

/// Entry of the neighbor cell array (+0x18): 16 bytes `{Agent*, int}`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NeighborEntry {
    pub agent: usize,
    /// UNPROVEN meaning (copied into iterator +0x18).
    pub tag: i32,
}

/// `AgentIterator` as built by IterateNeighbors (4 fields: cell*, cursor, agent, tag).
#[derive(Clone, Debug, PartialEq)]
pub struct AgentIterator {
    /// +0x00: index of the cell in `neighbor_cells`.
    pub cell: usize,
    /// +0x08: cursor into the cell's entries.
    pub cursor: usize,
    /// +0x10: current agent (None == null).
    pub agent: Option<usize>,
    /// +0x18: entry tag, or -1 when the cell is empty (end marker).
    pub tag: i32,
}

impl AgentIterator {
    pub fn is_end(&self) -> bool {
        self.tag == -1
    }
}
// shortcut: AgentIterator::operator++ is not in this batch, so advancing (within the cell or to
// adjacent cells) is not ported; only the begin state is. Upgrade when that function is decompiled.

#[derive(Clone, Debug, Default)]
pub struct AgentPopulation {
    /// +0x00: per-cell insertion buckets (32-byte stride, filled by FUN_180021330).
    /// UNPROVEN container type; modelled as an ordered list of agent indices.
    pub cells: Vec<Vec<usize>>,
    /// +0x18: per-cell neighbor lists (std::vector, 24-byte stride) read by IterateNeighbors.
    /// UNPROVEN who fills it (not AddAgent).
    pub neighbor_cells: Vec<Vec<NeighborEntry>>,
    /// +0x30.
    pub grid: Option<GridSpec>,
    /// +0x50: owning agent container (FUN_180020f60). UNPROVEN container type.
    pub agents: Vec<Agent>,
}

impl AgentPopulation {
    pub fn new(grid: GridSpec) -> Self {
        let n = (grid.nx * grid.ny) as usize;
        Self {
            cells: vec![Vec::new(); n],
            neighbor_cells: vec![Vec::new(); n],
            grid: Some(grid),
            agents: Vec::new(),
        }
    }

    fn grid(&self) -> &GridSpec {
        self.grid
            .as_ref()
            .expect("AgentPopulation grid (+0x30) not set")
    }

    /// AddAgent: recompute the cell from the position, bucket the agent, take ownership.
    /// Returns the new agent's index (C++ returns `Agent&`).
    pub fn add_agent(&mut self, mut agent: Agent) -> usize {
        agent.cell = self.grid().cell_of(agent.pos[0], agent.pos[1]);
        let idx = self.agents.len();
        let ci = self.grid().cell_index(agent.cell);
        self.cells[ci].push(idx);
        self.agents.push(agent);
        idx
    }

    /// CreateAgent(int kind, const AgentTemplate&, double param_3, u64 id).
    /// `param_3` is consumed only by FUN_180001390, whose result arrives in `draws`.
    pub fn create_agent(
        &mut self,
        kind: i32,
        tmpl: &AgentTemplate,
        id: u64,
        draws: CreateDraws,
    ) -> usize {
        let mut a = Agent {
            pos: [0.0, 0.0],
            value_0x30: draws.value_0x30,
            cell: (0, 0),
            group_0x70: tmpl.group_0x14 as i64,
            flag_0x108: tmpl.flag_0x10,
            desired_speed: desired_speed_from_draw(draws.speed_draw),
            ctor_scale: 1.0,
            parameters: tmpl.parameters,
            id,
            kind,
        };
        a.cell = self.grid().cell_of(a.pos[0], a.pos[1]); // redundant with AddAgent, kept as in binary
        self.add_agent(a)
    }

    /// IterateNeighbors(const Agent&): iterator positioned at the first entry of the agent's cell.
    pub fn iterate_neighbors(&self, agent: &Agent) -> AgentIterator {
        let cell = self.grid().cell_index(agent.cell);
        let mut it = AgentIterator {
            cell,
            cursor: 0,
            agent: None,
            tag: 0,
        };
        match self.neighbor_cells[cell].first() {
            None => it.tag = -1,
            Some(e) => {
                it.agent = Some(e.agent);
                it.tag = e.tag;
            }
        }
        it
    }
}

/// World::GetSocialForceCutoff(d, r): 1 when r <= 0.9 d, linear ramp to 0 at r == d, 0 beyond.
pub fn social_force_cutoff(p1: f64, p2: f64) -> f64 {
    let ramp = if p2 <= p1 {
        (p1 - p2) / (p1 * 0.1)
    } else {
        0.0
    };
    if p2 <= p1 * 0.9 {
        return 1.0;
    }
    ramp
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid() -> GridSpec {
        GridSpec {
            origin: [-10.0, 0.0],
            cell_size: [2.0, 5.0],
            nx: 4,
            ny: 3,
        }
    }

    #[test]
    fn cell_clamps_and_truncates() {
        let g = grid();
        assert_eq!(g.cell_of(-10.0, 0.0), (0, 0));
        assert_eq!(g.cell_of(-6.5, 7.0), (1, 1));
        assert_eq!(g.cell_of(100.0, 100.0), (3, 2));
        assert_eq!(g.cell_of(-50.0, -1.0), (0, 0));
        // NaN: minpd yields n-1, maxpd keeps it.
        assert_eq!(g.cell_of(f64::NAN, 0.0), (3, 0));
        assert_eq!(g.cell_index((1, 2)), 9);
    }

    #[test]
    fn desired_speed_clamp() {
        assert_eq!(desired_speed_from_draw(0.0), 1.34);
        assert_eq!(desired_speed_from_draw(-5.0), 0.67);
        assert_eq!(desired_speed_from_draw(5.0), 2.0100000000000002);
        assert_eq!(desired_speed_from_draw(f64::NAN), 0.67);
        assert_eq!(
            desired_speed_from_draw(0.5),
            0.5 * 0.7140741917751113 + 1.34
        );
    }

    #[test]
    fn create_and_iterate() {
        let mut p = AgentPopulation::new(grid());
        let t = AgentTemplate {
            parameters: 7,
            flag_0x10: true,
            group_0x14: -3,
        };
        let i = p.create_agent(
            2,
            &t,
            42,
            CreateDraws {
                value_0x30: 0.25,
                speed_draw: 0.0,
            },
        );
        let a = &p.agents[i];
        // position (0,0) -> ((0+10)/2, 0/5) = (5 -> clamped 3, 0)
        assert_eq!(a.cell, (3, 0));
        assert_eq!(
            (a.group_0x70, a.flag_0x108, a.id, a.kind, a.value_0x30),
            (-3, true, 42, 2, 0.25)
        );
        assert_eq!(p.cells[3], vec![0]);

        let a = p.agents[i].clone();
        assert!(p.iterate_neighbors(&a).is_end());
        p.neighbor_cells[3].push(NeighborEntry { agent: 0, tag: 5 });
        let it = p.iterate_neighbors(&a);
        assert_eq!(
            it,
            AgentIterator {
                cell: 3,
                cursor: 0,
                agent: Some(0),
                tag: 5
            }
        );
    }

    #[test]
    fn add_agent_recomputes_cell() {
        let mut p = AgentPopulation::new(grid());
        let a = Agent {
            pos: [-7.0, 11.0],
            value_0x30: 0.0,
            cell: (9, 9),
            group_0x70: 0,
            flag_0x108: false,
            desired_speed: 1.34,
            ctor_scale: 1.0,
            parameters: 0,
            id: 1,
            kind: 0,
        };
        let i = p.add_agent(a);
        assert_eq!(p.agents[i].cell, (1, 2));
        assert_eq!(p.cells[9], vec![0]);
    }

    #[test]
    fn cutoff() {
        assert_eq!(social_force_cutoff(10.0, 5.0), 1.0);
        assert_eq!(social_force_cutoff(10.0, 8.9), 1.0);
        assert_eq!(social_force_cutoff(10.0, 9.5), (10.0 - 9.5) / (10.0 * 0.1));
        assert_eq!(social_force_cutoff(10.0, 11.0), 0.0);
    }
}
