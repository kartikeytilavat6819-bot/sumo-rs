//! `vissim-engine <vap|rbc|pedestrians> [-|<request.json>]`: the process the SUMO bridge
//! (`tools/sumo_bridge/engine_routes.py`) runs for `/vap`, `/rbc` and `/pedestrians`.
//!
//! Contract (docs/engine-api.md):
//! - one JSON request on stdin (or from the file named by the second argument; `-` or no
//!   argument means stdin), decoded field for field into the `engine_api` request types;
//! - success: one JSON reply on stdout (compact, newline-terminated), exit 0;
//! - `ApiError` or malformed request: `{"error":"<message>"}` on stdout, the same message as the
//!   last (only) line of stderr, exit 1 (the bridge reports stderr's last line as
//!   `engine_rejected`);
//! - bad command line: the problem and the usage line on stderr, exit 2.
//!
//! The JSON shapes follow serde's default rules, which the docs fix as the wire format: field
//! names as in the Rust structs, enums as their variant name, number-keyed maps with string
//! keys, tuples and `[T; 2]` as arrays. Every field is required; unknown fields are ignored.
//! The crate has no serde dependency, so a small strict JSON reader/writer lives below.

use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::process::ExitCode;
use std::str::FromStr;

use vissim_w74::engine_api::{
    PedestrianStepRequest, PedestrianStepResponse, RbcRunRequest, RbcStepRequest,
    RbcStepResponse, VapRunRequest, VapRunResponse, VapStepRequest, handle_pedestrian_step,
    handle_rbc_run, handle_vap_run,
};
use vissim_w74::pedestrian::SocialForceParams;
use vissim_w74::pedestrian_population::{Agent, AgentPopulation, GridSpec};
use vissim_w74::pedestrian_step::{Motion, StepConfig, Wall};
use vissim_w74::rbc_runtime::PhaseConfig;
use vissim_w74::vap_runtime::{ControllerConfig, DetectorInput, SgTiming};

use json::Json;

const USAGE: &str = "usage: vissim-engine <vap|rbc|pedestrians> [-|<request.json>]";

/// `AgentPopulation::new` allocates two vectors per grid cell; refuse grids that would need
/// hundreds of MB instead of aborting on allocation failure.
const MAX_GRID_CELLS: i64 = 1 << 22;

// ------------------------------------------------------------------ command line

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Vap,
    Rbc,
    Pedestrians,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Input {
    Stdin,
    File(String),
}

/// `args` without the program name.
fn parse_args(args: &[String]) -> Result<(Kind, Input), String> {
    let kind = match args.first().map(String::as_str) {
        Some("vap") => Kind::Vap,
        Some("rbc") => Kind::Rbc,
        Some("pedestrians") => Kind::Pedestrians,
        Some(other) => return Err(format!("unknown subcommand {other:?}")),
        None => return Err("missing subcommand".into()),
    };
    if let Some(extra) = args.get(2) {
        return Err(format!("unexpected argument {extra:?}"));
    }
    let input = match args.get(1).map(String::as_str) {
        None | Some("-") => Input::Stdin,
        Some(path) => Input::File(path.to_string()),
    };
    Ok((kind, input))
}

fn main() -> ExitCode {
    // One-line panic report, so the bridge (which shows stderr's last line) gets the message
    // instead of the RUST_BACKTRACE hint.
    std::panic::set_hook(Box::new(|info| {
        let payload = info.payload();
        let msg = payload
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown panic".into());
        let at = info
            .location()
            .map(|l| format!(" ({}:{})", l.file(), l.line()))
            .unwrap_or_default();
        eprintln!("engine panicked: {}{at}", one_line(&msg));
    }));
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let stdin = io::stdin();
    let stdout = io::stdout();
    let stderr = io::stderr();
    let code = run(
        &args,
        &mut stdin.lock(),
        &mut stdout.lock(),
        &mut stderr.lock(),
    );
    ExitCode::from(code)
}

/// The whole program behind `main`, with the streams injected; returns the exit code.
fn run(args: &[String], stdin: &mut dyn Read, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let (kind, input) = match parse_args(args) {
        Ok(v) => v,
        Err(msg) => {
            let _ = writeln!(err, "{msg}");
            let _ = writeln!(err, "{USAGE}");
            return 2;
        }
    };
    let text = match input {
        Input::Stdin => {
            let mut text = String::new();
            match stdin.read_to_string(&mut text) {
                Ok(_) => text,
                Err(e) => return fail(out, err, &format!("cannot read the request from stdin: {e}")),
            }
        }
        Input::File(path) => match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) => return fail(out, err, &format!("cannot read {path}: {e}")),
        },
    };
    let reply = match handle(kind, &text) {
        Ok(reply) => reply,
        Err(msg) => return fail(out, err, &msg),
    };
    match writeln!(out, "{reply}").and_then(|_| out.flush()) {
        Ok(()) => 0,
        Err(e) => {
            let _ = writeln!(err, "cannot write the reply: {e}");
            1
        }
    }
}

/// Report an error both ways the bridge may read it; exit code 1.
fn fail(out: &mut dyn Write, err: &mut dyn Write, msg: &str) -> u8 {
    let line = one_line(msg);
    let mut body = String::from("{\"error\":");
    json::write_str(&mut body, &line);
    body.push('}');
    let _ = writeln!(out, "{body}");
    let _ = out.flush();
    let _ = writeln!(err, "{line}");
    1
}

/// engine_routes.py keeps only stderr's last line, so the message must fit on one.
fn one_line(msg: &str) -> String {
    msg.trim().replace("\r\n", " ").replace(['\r', '\n'], " ")
}

/// Decode, run the handler, encode. `Err` carries the message for `fail`.
fn handle(kind: Kind, text: &str) -> Result<String, String> {
    let body = json::parse(text).map_err(|e| format!("bad request JSON: {e}"))?;
    match kind {
        Kind::Vap => {
            let req = vap_run_request(&body, "")?;
            let res = handle_vap_run(&req).map_err(|e| e.to_string())?;
            Ok(encode_vap(&res))
        }
        Kind::Rbc => {
            let req = rbc_run_request(&body, "")?;
            let res = handle_rbc_run(&req).map_err(|e| e.to_string())?;
            Ok(encode_rbc(&res))
        }
        Kind::Pedestrians => {
            let (mut pop, mut motion, req) = pedestrian_run_request(&body, "")?;
            let res = handle_pedestrian_step(&mut pop, &mut motion, &req)
                .map_err(|e| e.to_string())?;
            Ok(encode_pedestrians(&res))
        }
    }
}

// ------------------------------------------------------------------ decoding helpers

type R<T> = Result<T, String>;

/// `path` is the dotted location in the request body, empty for the body itself.
fn bad(path: &str, what: impl std::fmt::Display) -> String {
    if path.is_empty() {
        format!("bad request: {what}")
    } else {
        format!("bad request: {path}: {what}")
    }
}

fn join(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.to_string()
    } else {
        format!("{path}.{key}")
    }
}

fn members<'a>(v: &'a Json, path: &str) -> R<&'a [(String, Json)]> {
    match v {
        Json::Obj(fields) => Ok(fields),
        _ => Err(bad(path, "expected an object")),
    }
}

/// Required field `key` of object `v`, decoded with `decode`.
fn field<T>(v: &Json, path: &str, key: &str, decode: impl Fn(&Json, &str) -> R<T>) -> R<T> {
    match members(v, path)?.iter().find(|(k, _)| k == key) {
        Some((_, child)) => decode(child, &join(path, key)),
        None => Err(bad(path, format!("missing field `{key}`"))),
    }
}

fn list<T>(v: &Json, path: &str, decode: impl Fn(&Json, &str) -> R<T>) -> R<Vec<T>> {
    match v {
        Json::Arr(items) => items
            .iter()
            .enumerate()
            .map(|(i, item)| decode(item, &format!("{path}[{i}]")))
            .collect(),
        _ => Err(bad(path, "expected an array")),
    }
}

/// `{"<u32>": T}` (serde's encoding of `BTreeMap<u32, T>`).
fn map_u32<T>(v: &Json, path: &str, decode: impl Fn(&Json, &str) -> R<T>) -> R<BTreeMap<u32, T>> {
    members(v, path)?
        .iter()
        .map(|(k, child)| {
            let key = k
                .parse::<u32>()
                .map_err(|_| bad(path, format!("key {k:?} is not an unsigned 32-bit integer")))?;
            Ok((key, decode(child, &join(path, k))?))
        })
        .collect()
}

/// `[a, b]` as a fixed-size array (serde's encoding of `[T; 2]` and `(T, T)`).
fn pair<T>(v: &Json, path: &str, decode: impl Fn(&Json, &str) -> R<T>) -> R<[T; 2]> {
    let items = list(v, path, decode)?;
    let n = items.len();
    <[T; 2]>::try_from(items).map_err(|_| bad(path, format!("expected 2 elements, got {n}")))
}

fn float(v: &Json, path: &str) -> R<f64> {
    match v {
        Json::Num(t) => t
            .parse::<f64>()
            .ok()
            .filter(|x| x.is_finite())
            .ok_or_else(|| bad(path, format!("number {t} is out of range"))),
        _ => Err(bad(path, "expected a number")),
    }
}

/// Integer fields accept integer literals only (no fraction, no exponent), like serde_json.
fn int<T: FromStr>(v: &Json, path: &str) -> R<T> {
    match v {
        Json::Num(t) if !t.contains(['.', 'e', 'E']) => t
            .parse::<T>()
            .map_err(|_| bad(path, format!("integer {t} is out of range for {}", std::any::type_name::<T>()))),
        _ => Err(bad(
            path,
            format!("expected an integer ({})", std::any::type_name::<T>()),
        )),
    }
}

fn boolean(v: &Json, path: &str) -> R<bool> {
    match v {
        Json::Bool(b) => Ok(*b),
        _ => Err(bad(path, "expected true or false")),
    }
}

fn text(v: &Json, path: &str) -> R<String> {
    match v {
        Json::Str(s) => Ok(s.clone()),
        _ => Err(bad(path, "expected a string")),
    }
}

fn vec2(v: &Json, path: &str) -> R<[f64; 2]> {
    pair(v, path, float)
}

// ------------------------------------------------------------------ VAP request

fn sg_timing(v: &Json, p: &str) -> R<SgTiming> {
    Ok(SgTiming {
        amber: field(v, p, "amber", float)?,
        red_amber: field(v, p, "red_amber", float)?,
        min_green: field(v, p, "min_green", float)?,
        min_red: field(v, p, "min_red", float)?,
    })
}

fn controller_config(v: &Json, p: &str) -> R<ControllerConfig> {
    Ok(ControllerConfig {
        timings: field(v, p, "timings", |x, q| map_u32(x, q, sg_timing))?,
        detectors: field(v, p, "detectors", |x, q| list(x, q, int::<u32>))?
            .into_iter()
            .collect(),
    })
}

fn detector_input(v: &Json, p: &str) -> R<DetectorInput> {
    Ok(DetectorInput {
        front_ends: field(v, p, "front_ends", int::<u32>)?,
        rear_ends: field(v, p, "rear_ends", int::<u32>)?,
        occupancy: field(v, p, "occupancy", float)?,
        headway: field(v, p, "headway", float)?,
        occup_rate: field(v, p, "occup_rate", float)?,
        velocity: field(v, p, "velocity", float)?,
        veh_length: field(v, p, "veh_length", float)?,
    })
}

fn vap_step_request(v: &Json, p: &str) -> R<VapStepRequest> {
    Ok(VapStepRequest {
        detectors: field(v, p, "detectors", |x, q| map_u32(x, q, detector_input))?,
        read_vars: field(v, p, "read_vars", |x, q| list(x, q, text))?,
    })
}

fn vap_run_request(v: &Json, p: &str) -> R<VapRunRequest> {
    Ok(VapRunRequest {
        vap_source: field(v, p, "vap_source", text)?,
        pua_source: field(v, p, "pua_source", text)?,
        config: field(v, p, "config", controller_config)?,
        steps: field(v, p, "steps", |x, q| list(x, q, vap_step_request))?,
    })
}

// ------------------------------------------------------------------ RBC request

fn phase_config(v: &Json, p: &str) -> R<PhaseConfig> {
    Ok(PhaseConfig {
        sg_id: field(v, p, "sg_id", int::<u32>)?,
        ring: field(v, p, "ring", int::<usize>)?,
        barrier_group: field(v, p, "barrier_group", int::<u32>)?,
        min_green: field(v, p, "min_green", int::<u32>)?,
        passage: field(v, p, "passage", int::<u32>)?,
        max_green: field(v, p, "max_green", int::<u32>)?,
        yellow: field(v, p, "yellow", int::<u32>)?,
        red_clearance: field(v, p, "red_clearance", int::<u32>)?,
        recall: field(v, p, "recall", boolean)?,
    })
}

fn rbc_step_request(v: &Json, p: &str) -> R<RbcStepRequest> {
    Ok(RbcStepRequest {
        dt: field(v, p, "dt", int::<u32>)?,
        actuated: field(v, p, "actuated", |x, q| list(x, q, int::<u32>))?,
    })
}

fn rbc_run_request(v: &Json, p: &str) -> R<RbcRunRequest> {
    Ok(RbcRunRequest {
        phases: field(v, p, "phases", |x, q| list(x, q, phase_config))?,
        steps: field(v, p, "steps", |x, q| list(x, q, rbc_step_request))?,
    })
}

// ------------------------------------------------------------------ pedestrian request

fn grid_spec(v: &Json, p: &str) -> R<GridSpec> {
    let grid = GridSpec {
        origin: field(v, p, "origin", vec2)?,
        cell_size: field(v, p, "cell_size", vec2)?,
        nx: field(v, p, "nx", int::<i32>)?,
        ny: field(v, p, "ny", int::<i32>)?,
    };
    // AgentPopulation::new sizes its cell arrays with `(nx * ny) as usize` and add_agent
    // indexes them, so a non-positive or huge grid would panic or exhaust memory.
    if grid.nx < 1 || grid.ny < 1 {
        return Err(bad(
            p,
            format!("nx and ny must be at least 1, got {} x {}", grid.nx, grid.ny),
        ));
    }
    let cells = grid.nx as i64 * grid.ny as i64;
    if cells > MAX_GRID_CELLS {
        return Err(bad(
            p,
            format!("{cells} cells is more than the {MAX_GRID_CELLS} the engine accepts"),
        ));
    }
    Ok(grid)
}

fn agent(v: &Json, p: &str) -> R<Agent> {
    let [ix, iy] = field(v, p, "cell", |x, q| pair(x, q, int::<i32>))?;
    Ok(Agent {
        pos: field(v, p, "pos", vec2)?,
        value_0x30: field(v, p, "value_0x30", float)?,
        cell: (ix, iy),
        group_0x70: field(v, p, "group_0x70", int::<i64>)?,
        flag_0x108: field(v, p, "flag_0x108", boolean)?,
        desired_speed: field(v, p, "desired_speed", float)?,
        ctor_scale: field(v, p, "ctor_scale", float)?,
        parameters: field(v, p, "parameters", int::<usize>)?,
        id: field(v, p, "id", int::<u64>)?,
        kind: field(v, p, "kind", int::<i32>)?,
    })
}

/// Rebuilt with `AgentPopulation::new` + `add_agent` (docs/engine-api.md): the step reads the
/// per-cell buckets add_agent fills, and add_agent recomputes each agent's `cell`.
fn population(v: &Json, p: &str) -> R<AgentPopulation> {
    let grid = field(v, p, "grid", grid_spec)?;
    let agents = field(v, p, "agents", |x, q| list(x, q, agent))?;
    let mut pop = AgentPopulation::new(grid);
    for a in agents {
        pop.add_agent(a);
    }
    Ok(pop)
}

fn motion(v: &Json, p: &str) -> R<Motion> {
    Ok(Motion {
        vel: field(v, p, "vel", vec2)?,
        goal: field(v, p, "goal", vec2)?,
    })
}

fn social_force_params(v: &Json, p: &str) -> R<SocialForceParams> {
    Ok(SocialForceParams {
        ap: field(v, p, "ap", float)?,
        bp: field(v, p, "bp", float)?,
        as_: field(v, p, "as_", float)?,
        bs: field(v, p, "bs", float)?,
        lambda: field(v, p, "lambda", float)?,
    })
}

fn wall(v: &Json, p: &str) -> R<Wall> {
    Ok(Wall {
        a: field(v, p, "a", vec2)?,
        b: field(v, p, "b", vec2)?,
    })
}

fn step_config(v: &Json, p: &str) -> R<StepConfig> {
    Ok(StepConfig {
        dt: field(v, p, "dt", float)?,
        tau: field(v, p, "tau", float)?,
        radius: field(v, p, "radius", float)?,
        cutoff_distance: field(v, p, "cutoff_distance", float)?,
        goal_radius: field(v, p, "goal_radius", float)?,
        // shortcut: the JSON protocol has no Viswalk mean-force block yet; add an optional key when a client needs it.
        mean_force: None,
    })
}

fn pedestrian_step_request(v: &Json, p: &str) -> R<PedestrianStepRequest> {
    Ok(PedestrianStepRequest {
        params: field(v, p, "params", |x, q| list(x, q, social_force_params))?,
        walls: field(v, p, "walls", |x, q| list(x, q, wall))?,
        config: field(v, p, "config", step_config)?,
        steps: field(v, p, "steps", int::<u32>)?,
    })
}

/// `{"population": ..., "motion": [...], "request": PedestrianStepRequest}`.
fn pedestrian_run_request(
    v: &Json,
    p: &str,
) -> R<(AgentPopulation, Vec<Motion>, PedestrianStepRequest)> {
    Ok((
        field(v, p, "population", population)?,
        field(v, p, "motion", |x, q| list(x, q, motion))?,
        field(v, p, "request", pedestrian_step_request)?,
    ))
}

// ------------------------------------------------------------------ encoding

fn encode_vap(res: &VapRunResponse) -> String {
    let mut o = String::from("{\"program\":");
    json::write_str(&mut o, &res.program);
    o.push_str(",\"steps\":[");
    for (i, step) in res.steps.iter().enumerate() {
        if i > 0 {
            o.push(',');
        }
        o.push_str("{\"time\":");
        json::write_f64(&mut o, step.time);
        o.push_str(",\"displays\":{");
        for (j, (sg, display)) in step.displays.iter().enumerate() {
            if j > 0 {
                o.push(',');
            }
            json::write_str(&mut o, &sg.to_string());
            o.push(':');
            // Variant name, as serde would write a unit variant.
            json::write_str(&mut o, &format!("{display:?}"));
        }
        o.push_str("},\"vars\":{");
        for (j, (name, value)) in step.vars.iter().enumerate() {
            if j > 0 {
                o.push(',');
            }
            json::write_str(&mut o, name);
            o.push(':');
            json::write_f64(&mut o, *value);
        }
        o.push_str("}}");
    }
    o.push_str("]}");
    o
}

/// A bare array, one entry per step.
fn encode_rbc(res: &[RbcStepResponse]) -> String {
    let mut o = String::from("[");
    for (i, step) in res.iter().enumerate() {
        if i > 0 {
            o.push(',');
        }
        o.push_str(&format!("{{\"time\":{},\"outputs\":[", step.time));
        for (j, out) in step.outputs.iter().enumerate() {
            if j > 0 {
                o.push(',');
            }
            o.push_str(&format!("{{\"sg_id\":{},\"interval\":", out.sg_id));
            json::write_str(&mut o, &format!("{:?}", out.interval));
            o.push_str(&format!(
                ",\"color\":{},\"vissim_state\":{},\"rbc_state\":{}}}",
                out.color, out.vissim_state, out.rbc_state
            ));
        }
        o.push_str("]}");
    }
    o.push(']');
    o
}

fn encode_pedestrians(res: &PedestrianStepResponse) -> String {
    let mut o = String::from("{\"agents\":[");
    for (i, a) in res.agents.iter().enumerate() {
        if i > 0 {
            o.push(',');
        }
        o.push_str(&format!("{{\"id\":{},\"pos\":[", a.id));
        json::write_f64(&mut o, a.pos[0]);
        o.push(',');
        json::write_f64(&mut o, a.pos[1]);
        o.push_str("],\"vel\":[");
        json::write_f64(&mut o, a.vel[0]);
        o.push(',');
        json::write_f64(&mut o, a.vel[1]);
        o.push_str(&format!("],\"cell\":[{},{}]}}", a.cell.0, a.cell.1));
    }
    o.push_str("]}");
    o
}

// ------------------------------------------------------------------ JSON

mod json {
    //! Strict RFC 8259 reader (numbers kept as their literal text, duplicate keys rejected,
    //! nesting capped) and the two scalar writers the encoders need.

    #[derive(Debug, Clone, PartialEq)]
    pub enum Json {
        Null,
        Bool(bool),
        /// The literal as written, converted by the decoder to the target type.
        Num(String),
        Str(String),
        Arr(Vec<Json>),
        /// In document order.
        Obj(Vec<(String, Json)>),
    }

    const MAX_DEPTH: usize = 128;

    pub fn parse(text: &str) -> Result<Json, String> {
        let mut p = Parser {
            s: text.as_bytes(),
            i: 0,
        };
        p.ws();
        let v = p.value(0)?;
        p.ws();
        if p.i != p.s.len() {
            return Err(p.err("trailing characters after the JSON value"));
        }
        Ok(v)
    }

    struct Parser<'a> {
        s: &'a [u8],
        i: usize,
    }

    impl Parser<'_> {
        fn err(&self, msg: &str) -> String {
            format!("{msg} at byte {}", self.i)
        }

        fn peek(&self) -> Option<u8> {
            self.s.get(self.i).copied()
        }

        fn ws(&mut self) {
            while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
                self.i += 1;
            }
        }

        fn eat(&mut self, c: u8) -> bool {
            if self.peek() == Some(c) {
                self.i += 1;
                true
            } else {
                false
            }
        }

        fn literal(&mut self, word: &str, v: Json) -> Result<Json, String> {
            if self.s[self.i..].starts_with(word.as_bytes()) {
                self.i += word.len();
                Ok(v)
            } else {
                Err(self.err("expected a value"))
            }
        }

        fn value(&mut self, depth: usize) -> Result<Json, String> {
            match self.peek() {
                None => Err(self.err("unexpected end of input, expected a value")),
                Some(b'n') => self.literal("null", Json::Null),
                Some(b't') => self.literal("true", Json::Bool(true)),
                Some(b'f') => self.literal("false", Json::Bool(false)),
                Some(b'"') => Ok(Json::Str(self.string()?)),
                Some(b'-' | b'0'..=b'9') => self.number(),
                Some(b'[') => {
                    if depth >= MAX_DEPTH {
                        return Err(self.err("nesting too deep"));
                    }
                    self.i += 1;
                    let mut items = Vec::new();
                    self.ws();
                    if self.eat(b']') {
                        return Ok(Json::Arr(items));
                    }
                    loop {
                        self.ws();
                        items.push(self.value(depth + 1)?);
                        self.ws();
                        if self.eat(b',') {
                            continue;
                        }
                        if self.eat(b']') {
                            return Ok(Json::Arr(items));
                        }
                        return Err(self.err("expected ',' or ']'"));
                    }
                }
                Some(b'{') => {
                    if depth >= MAX_DEPTH {
                        return Err(self.err("nesting too deep"));
                    }
                    self.i += 1;
                    let mut fields: Vec<(String, Json)> = Vec::new();
                    self.ws();
                    if self.eat(b'}') {
                        return Ok(Json::Obj(fields));
                    }
                    loop {
                        self.ws();
                        if self.peek() != Some(b'"') {
                            return Err(self.err("expected a string key"));
                        }
                        let key = self.string()?;
                        self.ws();
                        if !self.eat(b':') {
                            return Err(self.err("expected ':'"));
                        }
                        self.ws();
                        let v = self.value(depth + 1)?;
                        if fields.iter().any(|(k, _)| *k == key) {
                            return Err(self.err(&format!("duplicate key {key:?}")));
                        }
                        fields.push((key, v));
                        self.ws();
                        if self.eat(b',') {
                            continue;
                        }
                        if self.eat(b'}') {
                            return Ok(Json::Obj(fields));
                        }
                        return Err(self.err("expected ',' or '}'"));
                    }
                }
                Some(_) => Err(self.err("expected a value")),
            }
        }

        /// At the opening quote.
        fn string(&mut self) -> Result<String, String> {
            self.i += 1;
            let mut out = String::new();
            loop {
                let start = self.i;
                while let Some(c) = self.peek() {
                    if c == b'"' || c == b'\\' || c < 0x20 {
                        break;
                    }
                    self.i += 1;
                }
                // The input is a &str and the run stops only at ASCII bytes, so it is UTF-8.
                let run = std::str::from_utf8(&self.s[start..self.i])
                    .map_err(|_| self.err("invalid UTF-8 in string"))?;
                out.push_str(run);
                match self.peek() {
                    None => return Err(self.err("unterminated string")),
                    Some(b'"') => {
                        self.i += 1;
                        return Ok(out);
                    }
                    Some(b'\\') => {
                        self.i += 1;
                        let Some(c) = self.peek() else {
                            return Err(self.err("unterminated string"));
                        };
                        self.i += 1;
                        match c {
                            b'"' => out.push('"'),
                            b'\\' => out.push('\\'),
                            b'/' => out.push('/'),
                            b'b' => out.push('\u{8}'),
                            b'f' => out.push('\u{c}'),
                            b'n' => out.push('\n'),
                            b'r' => out.push('\r'),
                            b't' => out.push('\t'),
                            b'u' => {
                                let hi = self.hex4()?;
                                let code = if (0xD800..0xDC00).contains(&hi) {
                                    if !(self.eat(b'\\') && self.eat(b'u')) {
                                        return Err(self.err("unpaired surrogate in \\u escape"));
                                    }
                                    let lo = self.hex4()?;
                                    if !(0xDC00..0xE000).contains(&lo) {
                                        return Err(self.err("unpaired surrogate in \\u escape"));
                                    }
                                    0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00)
                                } else {
                                    hi
                                };
                                match char::from_u32(code) {
                                    Some(ch) => out.push(ch),
                                    None => {
                                        return Err(self.err("unpaired surrogate in \\u escape"));
                                    }
                                }
                            }
                            _ => return Err(self.err("invalid escape")),
                        }
                    }
                    Some(_) => return Err(self.err("control character in string")),
                }
            }
        }

        fn hex4(&mut self) -> Result<u32, String> {
            let s = self.s;
            let v = s
                .get(self.i..self.i + 4)
                .and_then(|digits| {
                    digits
                        .iter()
                        .try_fold(0u32, |acc, &c| (c as char).to_digit(16).map(|d| acc * 16 + d))
                })
                .ok_or_else(|| self.err("invalid \\u escape"))?;
            self.i += 4;
            Ok(v)
        }

        fn digits(&mut self) {
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.i += 1;
            }
        }

        /// `-? (0 | [1-9][0-9]*) (. [0-9]+)? ([eE] [+-]? [0-9]+)?`
        fn number(&mut self) -> Result<Json, String> {
            let start = self.i;
            self.eat(b'-');
            match self.peek() {
                Some(b'0') => self.i += 1,
                Some(b'1'..=b'9') => self.digits(),
                _ => return Err(self.err("invalid number")),
            }
            if self.eat(b'.') {
                if !matches!(self.peek(), Some(b'0'..=b'9')) {
                    return Err(self.err("invalid number"));
                }
                self.digits();
            }
            if matches!(self.peek(), Some(b'e' | b'E')) {
                self.i += 1;
                if matches!(self.peek(), Some(b'+' | b'-')) {
                    self.i += 1;
                }
                if !matches!(self.peek(), Some(b'0'..=b'9')) {
                    return Err(self.err("invalid number"));
                }
                self.digits();
            }
            let literal = std::str::from_utf8(&self.s[start..self.i])
                .map_err(|_| self.err("invalid number"))?;
            Ok(Json::Num(literal.to_string()))
        }
    }

    /// Quoted and escaped; non-ASCII as `\u` escapes so the reply survives any stdout
    /// decoding on the bridge side (Python on Windows reads it with the locale codepage).
    pub fn write_str(out: &mut String, s: &str) {
        out.push('"');
        for c in s.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c if (c as u32) < 0x20 || (c as u32) > 0x7e => {
                    let mut buf = [0u16; 2];
                    for unit in c.encode_utf16(&mut buf) {
                        out.push_str(&format!("\\u{unit:04x}"));
                    }
                }
                c => out.push(c),
            }
        }
        out.push('"');
    }

    /// Shortest round-trip text (`1.0`, `0.026800000000000004`, `1e-7`); non-finite as `null`,
    /// as serde_json does.
    pub fn write_f64(out: &mut String, x: f64) {
        if x.is_finite() {
            out.push_str(&format!("{x:?}"));
        } else {
            out.push_str("null");
        }
    }
}

// ------------------------------------------------------------------ tests

#[cfg(test)]
mod tests {
    use super::*;

    fn call(args: &[&str], stdin: &str) -> (u8, String, String) {
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        let mut input = stdin.as_bytes();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run(&args, &mut input, &mut out, &mut err);
        (
            code,
            String::from_utf8(out).unwrap(),
            String::from_utf8(err).unwrap(),
        )
    }

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    // ---------------------------------------------------------------- arguments

    #[test]
    fn parses_subcommand_and_input() {
        assert_eq!(parse_args(&args(&["vap"])), Ok((Kind::Vap, Input::Stdin)));
        assert_eq!(parse_args(&args(&["rbc", "-"])), Ok((Kind::Rbc, Input::Stdin)));
        assert_eq!(
            parse_args(&args(&["pedestrians", "req.json"])),
            Ok((Kind::Pedestrians, Input::File("req.json".into())))
        );
        assert!(parse_args(&args(&[])).is_err());
        assert!(parse_args(&args(&["VAP", "-"])).is_err());
        assert!(parse_args(&args(&["signals", "-"])).is_err());
        assert!(parse_args(&args(&["vap", "-", "extra"])).is_err());
    }

    #[test]
    fn unknown_subcommand_prints_usage_and_exits_2() {
        let (code, out, err) = call(&["bogus", "-"], "{}");
        assert_eq!(code, 2);
        assert_eq!(out, "");
        assert_eq!(err, format!("unknown subcommand \"bogus\"\n{USAGE}\n"));
        let (code, _, err) = call(&[], "{}");
        assert_eq!(code, 2);
        assert!(err.ends_with(&format!("{USAGE}\n")));
    }

    #[test]
    fn unreadable_file_is_an_error() {
        let (code, out, err) = call(&["rbc", "no/such/dir/request.json"], "");
        assert_eq!(code, 1);
        assert!(out.starts_with("{\"error\":\"cannot read no/such/dir/request.json: "));
        assert!(err.starts_with("cannot read no/such/dir/request.json: "));
    }

    // ---------------------------------------------------------------- VAP (engine_api fixture)

    const VAP: &str = "PROGRAM p; ia := Interstage_active(1, 2); \
        IF Stage_active(1) AND (Stage_duration(1) >= 2) THEN Interstage(1, 2) END.";

    const PUA: &str = "$SIGNAL_GROUPS\n$\n K1 1\n K2 2\n$STAGES\n$\nstage_1 K1\nred K2\nstage_2 K2\nred K1\n\
        $STARTING_STAGE\n$\nstage_1\n\
        $INTERSTAGE ----\nlength [s]  : 3\nfrom stage : 1\nto stage : 2\n$- - -\n K1 -127 0\n K2 3 127\n\
        $END\n";

    /// engine_api.rs `vap_request(steps)` as the docs/engine-api.md wire JSON.
    fn vap_json(vap_source: &str, steps: usize, step: &str) -> String {
        let (mut vap, mut pua) = (String::new(), String::new());
        json::write_str(&mut vap, vap_source);
        json::write_str(&mut pua, PUA);
        format!(
            r#"{{"vap_source": {vap}, "pua_source": {pua},
              "config": {{"timings": {{
                  "1": {{"amber": 2.0, "red_amber": 0.0, "min_green": 0.0, "min_red": 0.0}},
                  "2": {{"amber": 0.0, "red_amber": 1.0, "min_green": 0.0, "min_red": 0}}}},
                "detectors": []}},
              "steps": [{}]}}"#,
            vec![step; steps].join(", ")
        )
    }

    const VAP_STEP: &str = r#"{"detectors": {}, "read_vars": ["IA"]}"#;

    #[test]
    fn vap_request_decodes_to_the_engine_api_fixture() {
        let body = json::parse(&vap_json(VAP, 2, VAP_STEP)).unwrap();
        let expected = VapRunRequest {
            vap_source: VAP.into(),
            pua_source: PUA.into(),
            config: ControllerConfig {
                timings: [
                    (
                        1,
                        SgTiming {
                            amber: 2.0,
                            ..SgTiming::default()
                        },
                    ),
                    (
                        2,
                        SgTiming {
                            red_amber: 1.0,
                            ..SgTiming::default()
                        },
                    ),
                ]
                .into_iter()
                .collect(),
                ..ControllerConfig::default()
            },
            steps: vec![
                VapStepRequest {
                    read_vars: vec!["IA".into()],
                    ..VapStepRequest::default()
                };
                2
            ],
        };
        assert_eq!(vap_run_request(&body, ""), Ok(expected));
    }

    #[test]
    fn vap_round_trip_matches_interstage_sequence() {
        let (code, out, err) = call(&["vap", "-"], &vap_json(VAP, 6, VAP_STEP));
        assert_eq!((code, err.as_str()), (0, ""));
        // Same expectations as engine_api::tests::vap_run_matches_runtime_interstage_sequence.
        let expected = [
            ("Green", "Red", "0.0"),
            ("Amber", "Red", "0.0"),
            ("Amber", "Red", "1.0"),
            ("Red", "Red", "1.0"),
            ("Red", "RedAmber", "0.0"),
            ("Red", "Green", "0.0"),
        ];
        let steps: Vec<String> = expected
            .iter()
            .enumerate()
            .map(|(k, (k1, k2, ia))| {
                format!(
                    r#"{{"time":{}.0,"displays":{{"1":"{k1}","2":"{k2}"}},"vars":{{"IA":{ia}}}}}"#,
                    k + 1
                )
            })
            .collect();
        assert_eq!(
            out,
            format!("{{\"program\":\"p\",\"steps\":[{}]}}\n", steps.join(","))
        );
    }

    #[test]
    fn vap_error_exits_1_with_message() {
        let (code, out, err) = call(&["vap"], &vap_json("PROGRAM p; x := Presence(9).", 1, VAP_STEP));
        assert_eq!(code, 1);
        assert!(err.starts_with("VAP runtime error: "), "{err}");
        assert_eq!(err.lines().count(), 1);
        let mut expected = String::from("{\"error\":");
        json::write_str(&mut expected, err.trim_end());
        assert_eq!(out, expected + "}\n");
        // A detector port missing from config.detectors.
        let step = r#"{"detectors": {"7": {"front_ends": 0, "rear_ends": 0, "occupancy": 0.0,
            "headway": 0.0, "occup_rate": 0.0, "velocity": 0.0, "veh_length": 0.0}}, "read_vars": []}"#;
        let (code, _, err) = call(&["vap"], &vap_json(VAP, 1, step));
        assert_eq!(code, 1);
        assert!(err.starts_with("VAP runtime error: "), "{err}");
    }

    // ---------------------------------------------------------------- RBC (engine_api fixture)

    const RBC: &str = r#"{
      "phases": [
        {"sg_id": 1, "ring": 0, "barrier_group": 0, "min_green": 50, "passage": 20,
         "max_green": 200, "yellow": 30, "red_clearance": 20, "recall": true},
        {"sg_id": 2, "ring": 0, "barrier_group": 0, "min_green": 50, "passage": 20,
         "max_green": 200, "yellow": 30, "red_clearance": 20, "recall": false}
      ],
      "steps": [{"dt": 10, "actuated": [2]}, {"dt": 10, "actuated": []},
                {"dt": 10, "actuated": []}, {"dt": 10, "actuated": []},
                {"dt": 10, "actuated": []}, {"dt": 10, "actuated": []}]
    }"#;

    fn phase(sg_id: u32, recall: bool) -> PhaseConfig {
        PhaseConfig {
            sg_id,
            ring: 0,
            barrier_group: 0,
            min_green: 50,
            passage: 20,
            max_green: 200,
            yellow: 30,
            red_clearance: 20,
            recall,
        }
    }

    #[test]
    fn rbc_round_trip_matches_direct_handler() {
        let req = RbcRunRequest {
            phases: vec![phase(1, true), phase(2, false)],
            steps: (1..=6)
                .map(|s| RbcStepRequest {
                    dt: 10,
                    actuated: if s == 1 { vec![2] } else { vec![] },
                })
                .collect(),
        };
        assert_eq!(rbc_run_request(&json::parse(RBC).unwrap(), ""), Ok(req.clone()));
        let (code, out, err) = call(&["rbc", "-"], RBC);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(out, encode_rbc(&handle_rbc_run(&req).unwrap()) + "\n");
        // Gap-out after min green, as in engine_api::tests::rbc_run_matches_direct_runtime.
        assert!(out.contains(r#"{"time":50,"outputs":[{"sg_id":1,"interval":"Green","#));
        assert!(out.contains(r#"{"time":60,"outputs":[{"sg_id":1,"interval":"Yellow","#));
        assert!(out.starts_with('[') && out.ends_with("]\n"));
    }

    #[test]
    fn rbc_errors_exit_1() {
        let bad_ring = RBC.replacen(r#""ring": 0"#, r#""ring": 4"#, 1);
        let (code, out, err) = call(&["rbc"], &bad_ring);
        assert_eq!(code, 1);
        assert_eq!(err, "RingOutOfRange { sg_id: 1, ring: 4 }\n");
        assert_eq!(out, "{\"error\":\"RingOutOfRange { sg_id: 1, ring: 4 }\"}\n");

        let (code, _, err) = call(&["rbc"], r#"{"phases": [], "steps": [{"dt": 10}]}"#);
        assert_eq!(code, 1);
        assert_eq!(err, "bad request: steps[0]: missing field `actuated`\n");

        let (code, _, err) = call(&["rbc"], r#"{"phases": [], "steps": [{"dt": -1, "actuated": []}]}"#);
        assert_eq!(code, 1);
        assert_eq!(err, "bad request: steps[0].dt: integer -1 is out of range for u32\n");

        let (code, _, err) = call(&["rbc"], r#"{"phases": [], "steps": [{"dt": 1.5, "actuated": []}]}"#);
        assert_eq!(code, 1);
        assert_eq!(err, "bad request: steps[0].dt: expected an integer (u32)\n");

        let (code, out, err) = call(&["rbc"], "{not json");
        assert_eq!(code, 1);
        assert!(err.starts_with("bad request JSON: "), "{err}");
        assert!(out.starts_with("{\"error\":\"bad request JSON: "));

        let (code, _, err) = call(&["rbc"], "[1, 2]");
        assert_eq!(code, 1);
        assert_eq!(err, "bad request: expected an object\n");
    }

    // ---------------------------------------------------------------- pedestrians (fixture)

    fn ped_json(tau: &str, nx: i32) -> String {
        format!(
            r#"{{
              "population": {{
                "grid": {{"origin": [-10.0, -10.0], "cell_size": [2.0, 2.0], "nx": {nx}, "ny": 10}},
                "agents": [{{"id": 7, "pos": [0.0, 0.0], "cell": [0, 0], "desired_speed": 1.34,
                  "parameters": 0, "value_0x30": 0.0, "group_0x70": 0, "flag_0x108": false,
                  "ctor_scale": 1.0, "kind": 0}}]
              }},
              "motion": [{{"vel": [0.0, 0.0], "goal": [10.0, 0.0]}}],
              "request": {{
                "params": [{{"ap": 2.0, "bp": 0.3, "as_": 10.0, "bs": 0.2, "lambda": 0.5}}],
                "walls": [],
                "config": {{"dt": 0.1, "tau": {tau}, "radius": 0.2, "cutoff_distance": 3.0,
                            "goal_radius": 0.1}},
                "steps": 1
              }}
            }}"#
        )
    }

    #[test]
    fn pedestrian_round_trip_reports_state() {
        let (code, out, err) = call(&["pedestrians", "-"], &ped_json("0.5", 10));
        assert_eq!((code, err.as_str()), (0, ""));
        assert!(out.ends_with('\n'));
        // Same value as engine_api::tests::pedestrian_step_reports_state.
        let v = (10.0 * (1.34 / 10.0) - 0.0) * (1.0 / 0.5) * 0.1;
        let body = json::parse(&out).unwrap();
        let agents = field(&body, "", "agents", |x, q| list(x, q, |a, _p| Ok(a.clone()))).unwrap();
        assert_eq!(agents.len(), 1);
        let a = &agents[0];
        assert_eq!(field(a, "", "id", int::<u64>), Ok(7));
        // x = v dt + F dt^2 / 2 with F = v / dt (binary integrator), so x = 0.15 v.
        let x = field(a, "", "pos", vec2).unwrap()[0];
        assert!((x - 0.15 * v).abs() < 1e-12, "{x}");
        assert_eq!(field(a, "", "vel", vec2), Ok([v, 0.0]));
        assert_eq!(field(a, "", "cell", |x, q| pair(x, q, int::<i32>)), Ok([5, 5]));
        assert_eq!(members(a, "").unwrap().len(), 4);
    }

    #[test]
    fn pedestrian_errors_exit_1() {
        let (code, out, err) = call(&["pedestrians"], &ped_json("0", 10));
        assert_eq!(code, 1);
        assert_eq!(err, "tau must be positive, got 0\n");
        assert_eq!(out, "{\"error\":\"tau must be positive, got 0\"}\n");
        // Rejected before AgentPopulation::new could panic on it.
        let (code, _, err) = call(&["pedestrians"], &ped_json("0.5", 0));
        assert_eq!(code, 1);
        assert_eq!(
            err,
            "bad request: population.grid: nx and ny must be at least 1, got 0 x 10\n"
        );
        let (code, _, err) = call(&["pedestrians"], &ped_json("0.5", 1 << 20));
        assert_eq!(code, 1);
        assert!(err.starts_with("bad request: population.grid: 10485760 cells"), "{err}");
    }

    #[test]
    fn error_messages_are_one_line() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        assert_eq!(fail(&mut out, &mut err, "first\nsecond\r\nthird\n"), 1);
        assert_eq!(String::from_utf8(err).unwrap(), "first second third\n");
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "{\"error\":\"first second third\"}\n"
        );
    }

    // ---------------------------------------------------------------- JSON

    #[test]
    fn json_reads_values_and_escapes() {
        let v = json::parse(r#" {"a": [1, -2.5e3, true, false, null, "x\u00e9\ud83d\ude00\n\"\/"], "b": {}} "#)
            .unwrap();
        assert_eq!(
            v,
            Json::Obj(vec![
                (
                    "a".into(),
                    Json::Arr(vec![
                        Json::Num("1".into()),
                        Json::Num("-2.5e3".into()),
                        Json::Bool(true),
                        Json::Bool(false),
                        Json::Null,
                        Json::Str("x\u{e9}\u{1f600}\n\"/".into()),
                    ])
                ),
                ("b".into(), Json::Obj(vec![])),
            ])
        );
        assert_eq!(float(&Json::Num("-2.5e3".into()), ""), Ok(-2500.0));
        assert!(float(&Json::Num("1e400".into()), "").is_err());
    }

    #[test]
    fn json_rejects_malformed_input() {
        for bad in [
            "", "[1,]", "{\"a\":1,}", "01", "1.", "-", "1e", "+1", "[1 2]", "1 2", "nul",
            "{\"a\":1,\"a\":2}", "\"\\ud800\"", "\"\\udc00\"", "\"\\x\"", "\"a\nb\"", "\"abc",
            "{a:1}", "[\"\\u12\"]",
        ] {
            assert!(json::parse(bad).is_err(), "accepted {bad:?}");
        }
        assert!(json::parse(&"[".repeat(1000)).is_err());
        assert!(json::parse(&format!("{}{}", "[".repeat(100), "]".repeat(100))).is_ok());
    }

    #[test]
    fn json_writes_ascii_strings_and_shortest_floats() {
        let mut s = String::new();
        json::write_str(&mut s, "\u{e9}\u{1f600}\"\\\n\u{1}");
        assert_eq!(s, r#""\u00e9\ud83d\ude00\"\\\n\u0001""#);
        let mut s = String::new();
        for x in [1.0, 0.1 * 3.0, -0.5, 1e-7, f64::NAN, f64::INFINITY] {
            json::write_f64(&mut s, x);
            s.push(' ');
        }
        assert_eq!(s, "1.0 0.30000000000000004 -0.5 1e-7 null null ");
        // What we write, we read back to the same bits.
        let x = 0.1 * 3.0;
        let mut t = String::new();
        json::write_f64(&mut t, x);
        assert_eq!(float(&json::parse(&t).unwrap(), ""), Ok(x));
    }
}
