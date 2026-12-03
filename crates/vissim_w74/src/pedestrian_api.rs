//! Typed request/response structs and pure handlers for a stateful pedestrian endpoint:
//! `reset`, `step(dt)` and `frame`, over a `PedestrianRuntime` the caller owns.
//!
//! Not recovered from the binary: a transport-free layer like `engine_api`. Every handler
//! returns a `PedestrianFrameResponse` (or a `PedestrianErrorResponse`), and both render
//! themselves as JSON text with `to_json`, in the shapes documented in `docs/engine-api.md`
//! ("Pedestrian frame fields" and "Error responses"). No serde: the crate has no dependencies.

use std::fmt::Write as _;

use crate::engine_api::ApiError;
use crate::pedestrian_runtime::{PedestrianFrame, PedestrianRuntime};

// ------------------------------------------------------------------ requests

/// `reset`: restore the population and motion given to `PedestrianRuntime::new`, time 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PedestrianResetRequest;

/// `step`: advance one step of length `dt` seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PedestrianDtRequest {
    pub dt: f64,
}

/// `frame`: report the current state without changing it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PedestrianFrameRequest;

/// One request of any of the three endpoints, for a server that dispatches on a route name.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PedestrianCommand {
    Reset(PedestrianResetRequest),
    Step(PedestrianDtRequest),
    Frame(PedestrianFrameRequest),
}

impl PedestrianCommand {
    /// Map a route name (`"reset"`, `"step"`, `"frame"`) to a command. `dt` is only read by
    /// `"step"`; a missing `dt` there is an error (the runtime would reject it anyway).
    pub fn from_route(route: &str, dt: Option<f64>) -> Result<Self, PedestrianErrorResponse> {
        match route {
            "reset" => Ok(PedestrianCommand::Reset(PedestrianResetRequest)),
            "frame" => Ok(PedestrianCommand::Frame(PedestrianFrameRequest)),
            "step" => match dt {
                Some(dt) => Ok(PedestrianCommand::Step(PedestrianDtRequest { dt })),
                None => Err(PedestrianErrorResponse::bad_request("step needs dt")),
            },
            other => Err(PedestrianErrorResponse::bad_request(&format!(
                "unknown pedestrian route: {other}"
            ))),
        }
    }
}

// ------------------------------------------------------------------ responses

/// The runtime state after the request: same fields as `PedestrianFrame`, arrays parallel and
/// in population order.
#[derive(Debug, Clone, PartialEq)]
pub struct PedestrianFrameResponse {
    pub time: f64,
    pub ids: Vec<u64>,
    pub positions: Vec<[f64; 2]>,
    pub speeds: Vec<f64>,
    pub goals: Vec<[f64; 2]>,
}

impl From<PedestrianFrame> for PedestrianFrameResponse {
    fn from(f: PedestrianFrame) -> Self {
        Self {
            time: f.time,
            ids: f.ids,
            positions: f.positions,
            speeds: f.speeds,
            goals: f.goals,
        }
    }
}

impl PedestrianFrameResponse {
    /// `{"time":0.1,"ids":[7],"positions":[[x,y]],"speeds":[s],"goals":[[x,y]]}`.
    /// Floats use Rust's shortest round-trip form (`0.0`, `0.026800000000000004`);
    /// NaN and infinities become `null`.
    pub fn to_json(&self) -> String {
        let mut s = String::from("{\"time\":");
        push_f64(&mut s, self.time);
        s.push_str(",\"ids\":[");
        for (i, id) in self.ids.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            let _ = write!(s, "{id}");
        }
        s.push_str("],\"positions\":");
        push_points(&mut s, &self.positions);
        s.push_str(",\"speeds\":[");
        for (i, v) in self.speeds.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            push_f64(&mut s, *v);
        }
        s.push_str("],\"goals\":");
        push_points(&mut s, &self.goals);
        s.push('}');
        s
    }
}

/// `{"error":{"code":...,"message":...}}`, the bridge's error body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PedestrianErrorResponse {
    /// `engine_rejected` for runtime validation errors, `bad_request` for malformed commands.
    pub code: &'static str,
    pub message: String,
}

impl PedestrianErrorResponse {
    pub fn bad_request(message: &str) -> Self {
        Self {
            code: "bad_request",
            message: message.to_string(),
        }
    }

    pub fn to_json(&self) -> String {
        let mut s = String::from("{\"error\":{\"code\":");
        push_str(&mut s, self.code);
        s.push_str(",\"message\":");
        push_str(&mut s, &self.message);
        s.push_str("}}");
        s
    }
}

impl From<ApiError> for PedestrianErrorResponse {
    fn from(e: ApiError) -> Self {
        Self {
            code: "engine_rejected",
            message: e.to_string(),
        }
    }
}

// ------------------------------------------------------------------ handlers

pub fn handle_reset(
    rt: &mut PedestrianRuntime,
    _req: &PedestrianResetRequest,
) -> PedestrianFrameResponse {
    rt.reset();
    rt.frame().into()
}

/// On error the runtime is unchanged (the runtime validates before stepping).
pub fn handle_step(
    rt: &mut PedestrianRuntime,
    req: &PedestrianDtRequest,
) -> Result<PedestrianFrameResponse, PedestrianErrorResponse> {
    Ok(rt.step(req.dt)?.into())
}

pub fn handle_frame(
    rt: &PedestrianRuntime,
    _req: &PedestrianFrameRequest,
) -> PedestrianFrameResponse {
    rt.frame().into()
}

pub fn handle_command(
    rt: &mut PedestrianRuntime,
    cmd: &PedestrianCommand,
) -> Result<PedestrianFrameResponse, PedestrianErrorResponse> {
    match cmd {
        PedestrianCommand::Reset(r) => Ok(handle_reset(rt, r)),
        PedestrianCommand::Step(r) => handle_step(rt, r),
        PedestrianCommand::Frame(r) => Ok(handle_frame(rt, r)),
    }
}

/// `handle_command` rendered as a JSON body; `Err` carries the error body.
pub fn handle_command_json(
    rt: &mut PedestrianRuntime,
    cmd: &PedestrianCommand,
) -> Result<String, String> {
    handle_command(rt, cmd)
        .map(|r| r.to_json())
        .map_err(|e| e.to_json())
}

// ------------------------------------------------------------------ JSON helpers

fn push_f64(s: &mut String, v: f64) {
    if v.is_finite() {
        let _ = write!(s, "{v:?}");
    } else {
        s.push_str("null");
    }
}

fn push_points(s: &mut String, pts: &[[f64; 2]]) {
    s.push('[');
    for (i, p) in pts.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push('[');
        push_f64(s, p[0]);
        s.push(',');
        push_f64(s, p[1]);
        s.push(']');
    }
    s.push(']');
}

fn push_str(s: &mut String, v: &str) {
    s.push('"');
    for c in v.chars() {
        match c {
            '"' => s.push_str("\\\""),
            '\\' => s.push_str("\\\\"),
            '\n' => s.push_str("\\n"),
            '\r' => s.push_str("\\r"),
            '\t' => s.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(s, "\\u{:04x}", c as u32);
            }
            c => s.push(c),
        }
    }
    s.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pedestrian::SocialForceParams;
    use crate::pedestrian_population::{Agent, AgentPopulation, GridSpec};
    use crate::pedestrian_step::{Motion, StepConfig};

    const P: SocialForceParams = SocialForceParams {
        ap: 2.0,
        bp: 0.3,
        as_: 10.0,
        bs: 0.2,
        lambda: 0.5,
    };

    /// The `docs/engine-api.md` fixture: one agent at the origin walking toward (10, 0).
    fn runtime() -> PedestrianRuntime {
        let mut p = AgentPopulation::new(GridSpec {
            origin: [-10.0, -10.0],
            cell_size: [2.0, 2.0],
            nx: 10,
            ny: 10,
        });
        p.add_agent(Agent {
            pos: [0.0, 0.0],
            value_0x30: 0.0,
            cell: (0, 0),
            group_0x70: 0,
            flag_0x108: false,
            desired_speed: 1.34,
            ctor_scale: 1.0,
            parameters: 0,
            id: 7,
            kind: 0,
        });
        let m = vec![Motion {
            vel: [0.0, 0.0],
            goal: [10.0, 0.0],
        }];
        let cfg = StepConfig {
            dt: 0.1,
            tau: 0.5,
            radius: 0.2,
            cutoff_distance: 3.0,
            max_speed_factor: 1.3,
            goal_radius: 0.1,
            mean_force: None,
        };
        PedestrianRuntime::new(p, m, vec![P], vec![], cfg)
    }

    #[test]
    fn step_returns_documented_frame_json() {
        let mut rt = runtime();
        let r = handle_step(&mut rt, &PedestrianDtRequest { dt: 0.1 }).unwrap();
        assert_eq!(
            r.to_json(),
            "{\"time\":0.1,\"ids\":[7],\"positions\":[[0.026800000000000004,0.0]],\
             \"speeds\":[0.268],\"goals\":[[10.0,0.0]]}"
        );
    }

    #[test]
    fn frame_does_not_advance_and_matches_runtime() {
        let mut rt = runtime();
        handle_step(&mut rt, &PedestrianDtRequest { dt: 0.1 }).unwrap();
        let a = handle_frame(&rt, &PedestrianFrameRequest);
        let b = handle_frame(&rt, &PedestrianFrameRequest);
        assert_eq!(a, b);
        assert_eq!(a, PedestrianFrameResponse::from(rt.frame()));
        assert_eq!(a.time, 0.1);
    }

    #[test]
    fn reset_returns_initial_frame() {
        let mut rt = runtime();
        let start = handle_frame(&rt, &PedestrianFrameRequest);
        handle_step(&mut rt, &PedestrianDtRequest { dt: 0.1 }).unwrap();
        handle_step(&mut rt, &PedestrianDtRequest { dt: 0.1 }).unwrap();
        let r = handle_reset(&mut rt, &PedestrianResetRequest);
        assert_eq!(r, start);
        assert_eq!(
            r.to_json(),
            "{\"time\":0.0,\"ids\":[7],\"positions\":[[0.0,0.0]],\"speeds\":[0.0],\"goals\":[[10.0,0.0]]}"
        );
    }

    #[test]
    fn bad_dt_gives_error_body_and_no_change() {
        let mut rt = runtime();
        let before = handle_frame(&rt, &PedestrianFrameRequest);
        let e = handle_step(&mut rt, &PedestrianDtRequest { dt: 0.0 }).unwrap_err();
        assert_eq!(e.code, "engine_rejected");
        assert_eq!(e.message, "dt must be positive, got 0");
        assert_eq!(
            e.to_json(),
            "{\"error\":{\"code\":\"engine_rejected\",\"message\":\"dt must be positive, got 0\"}}"
        );
        assert_eq!(handle_frame(&rt, &PedestrianFrameRequest), before);
    }

    #[test]
    fn command_dispatch_and_routes() {
        let mut rt = runtime();
        let step = PedestrianCommand::from_route("step", Some(0.1)).unwrap();
        let s = handle_command_json(&mut rt, &step).unwrap();
        assert!(s.starts_with("{\"time\":0.1,"));
        let f = PedestrianCommand::from_route("frame", None).unwrap();
        assert_eq!(handle_command_json(&mut rt, &f).unwrap(), s);
        let r = PedestrianCommand::from_route("reset", Some(5.0)).unwrap();
        assert!(
            handle_command_json(&mut rt, &r)
                .unwrap()
                .starts_with("{\"time\":0.0,")
        );

        assert_eq!(
            PedestrianCommand::from_route("step", None)
                .unwrap_err()
                .to_json(),
            "{\"error\":{\"code\":\"bad_request\",\"message\":\"step needs dt\"}}"
        );
        let e = PedestrianCommand::from_route("go\"\n", None).unwrap_err();
        assert_eq!(e.code, "bad_request");
        assert_eq!(
            e.to_json(),
            "{\"error\":{\"code\":\"bad_request\",\"message\":\"unknown pedestrian route: go\\\"\\n\"}}"
        );
    }

    #[test]
    fn non_finite_floats_become_null() {
        let r = PedestrianFrameResponse {
            time: f64::NAN,
            ids: vec![1, 2],
            positions: vec![[f64::INFINITY, 1.5], [0.0, -2.0]],
            speeds: vec![1e-7, f64::NEG_INFINITY],
            goals: vec![],
        };
        assert_eq!(
            r.to_json(),
            "{\"time\":null,\"ids\":[1,2],\"positions\":[[null,1.5],[0.0,-2.0]],\
             \"speeds\":[1e-7,null],\"goals\":[]}"
        );
    }
}
