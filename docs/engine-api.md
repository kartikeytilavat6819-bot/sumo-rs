# Engine API: `/vap`, `/rbc`, `/pedestrians`

This page is for the browser team. It covers the three VISSIM-port engine endpoints that the
SUMO bridge (`tools/sumo_bridge/server.py`) serves.

Sources:
- `crates/vissim_w74/src/engine_api.rs`: request and response types, handlers, errors
- `crates/vissim_w74/src/vap_runtime.rs`: VAP controller (`ControllerConfig`, `DetectorInput`, `SgTiming`)
- `crates/vissim_w74/src/rbc_runtime.rs`: ring-barrier controller (`PhaseConfig`, `SignalGroupOutput`, `Interval`)
- `crates/vissim_w74/src/pedestrian_runtime.rs`: stateful pedestrian runtime (`PedestrianFrame`)
- `tools/sumo_bridge/engine_routes.py`: HTTP routes and error mapping

## Status: read this first

- The engine binary is `vissim-engine` (`crates/vissim_w74/src/bin/vissim-engine.rs`). The
  bridge uses `--engine-bin`, else `$VISSIM_ENGINE_BIN`, else it searches next to `$SUMO_BIN`,
  then `$CARGO_TARGET_DIR/debug` and `/release`, then `PATH` (`engine_bin.py`). If none is found,
  every call returns `503 engine_unavailable`.
- The JSON shapes below copy the Rust structs field for field, using serde's default rules:
  - field names are kept as they are, including `as_`;
  - enums become their variant name as a string (`"Green"`, `"RedClearance"`);
  - maps keyed by number get string keys (`{"1": ...}`);
  - tuples and fixed-size arrays become JSON arrays.

  The binary decodes exactly these shapes. Every example on this page was checked against it.
- **Every field is required.** A missing field is rejected with `422 engine_rejected`, for
  example `` bad request: request: missing field `steps` ``. Unknown fields are ignored.

## Transport

| | |
|---|---|
| Method | `POST` with a JSON object as the body. `OPTIONS` returns 204 with CORS headers. |
| CORS | `Access-Control-Allow-Origin: *`; allowed methods `GET, POST, OPTIONS`; allowed header `Content-Type` |
| Success | `200`, `Content-Type: application/json`, body is the engine's reply |
| Timeout | 30 s per request (`DEFAULT_TIMEOUT_S`) |
| Bridge default | `http://127.0.0.1:8765` |

For each request, the bridge runs `<engine-bin> <kind> -`, where `<kind>` is `vap`, `rbc` or
`pedestrians`:
- the request JSON goes to the engine on stdin;
- the reply JSON comes back on stdout;
- a non-zero exit code means the engine rejected the request, and the last line of stderr
  becomes the error message.

## Starting, stopping and resetting controllers

**Over HTTP, nothing is kept between requests.** There is no start, stop or reset endpoint, and
no session id. Each `POST` does the following:
1. builds a new controller (or pedestrian population) from the request;
2. runs every step in the request;
3. returns the result;
4. discards the controller.

| What you want | How to do it over HTTP |
|---|---|
| Start a controller | Send the full configuration plus the list of steps to run. |
| Run further | Send the same configuration again with a longer `steps` list. The run is deterministic: equal requests give equal replies (tested). |
| Reset | Send any request. Every request starts from t = 0. |
| Stop | Stop sending requests. |
| Pedestrians, frame by frame | Send `steps: 1`. Then build the next request from the reply: copy `pos` into each agent and `vel` into its `motion` entry. Goals and the other agent fields are not in the reply, so keep your own copy. |

In-process Rust callers (not available over HTTP) can keep state:

| Engine | Start | Step | Reset | Stop |
|---|---|---|---|---|
| VAP | `VapRuntime::new(&program, pua, config)` | `handle_vap_step(&mut rt, &req)` | build a new `VapRuntime` | drop it |
| RBC | `RbcRuntime::new(phases)` | `handle_rbc_step(&mut rt, &req)` | build a new `RbcRuntime` | drop it |
| Pedestrians | `PedestrianRuntime::new(pop, motion, params, walls, config)` | `rt.step(dt)` returns a `PedestrianFrame` | `rt.reset()` restores the population and motion given to `new`, and sets time to 0 | drop it |

`VapRuntime::new` sets the starting displays: groups in the first `$STARTING_STAGE`s show green
and all other groups show red. All timers start at 0.

## `/vap`: VAP signal controller

Request `VapRunRequest`:

| Field | Type | Meaning |
|---|---|---|
| `vap_source` | string | Text of the `.vap` logic file |
| `pua_source` | string | Text of the `.pua` file |
| `config.timings` | `{ "<sg no>": SgTiming }` | Signal-group times set in Vissim, not in the PUA file. A group with no entry gets all-zero times. |
| `config.detectors` | `[u32]` | Detector ports the logic may query |
| `steps` | `[VapStepRequest]` | One entry per controller step. A step lasts `1 / VAP_Frequency` s. |

`SgTiming`, all in seconds: `amber`, `red_amber`, `min_green`, `min_red`.

`VapStepRequest`:
- `detectors`: `{ "<port>": DetectorInput }`. A port left out of a step reads as all zeros. A
  port not listed in `config.detectors` is an error.
- `read_vars`: `[string]`. Logic variables to report after the step. Names are matched without
  regard to case. A variable that was never assigned reads as 0.

`DetectorInput` describes what the detector measured during the step:

| Field | Type | Meaning |
|---|---|---|
| `front_ends` | u32 | Vehicle front ends detected |
| `rear_ends` | u32 | Vehicle rear ends detected |
| `occupancy` | f64 | Seconds since the current vehicle arrived; 0 if the detector is empty |
| `headway` | f64 | Seconds since the detector was last occupied; 0 if it is occupied |
| `occup_rate` | f64 | Occupancy rate |
| `velocity` | f64 | Vehicle speed |
| `veh_length` | f64 | Vehicle length |

Response `VapRunResponse`:
- `program`: the program name from the `PROGRAM` line.
- `steps`: one `VapStepResponse` per requested step, each with:
  - `time` (f64): the simulation second at the end of the step;
  - `displays`: `{ "<sg no>": SignalDisplay }` for every signal group in the PUA file;
  - `vars`: `{ "<name as requested>": f64 }`.

`SignalDisplay` values. VAP and PUA files use the names in the second row; JSON uses the first.

| JSON | `Amber` | `AmberFlashing` | `GreenAmber` | `Green` | `GreenFlashing` | `RedGreenFlashing` | `Red` | `RedFlashing` | `RedAmber` | `OffRed` | `Off` |
|---|---|---|---|---|---|---|---|---|---|---|---|
| VAP name | `amber` | `amber_f` | `greenamber` | `green` | `green_f` | `redgreen_f` | `red` | `red_f` | `redamber` | `off_red` | `off` |

Example. This is the fixture from `engine_api.rs` `vap_run_matches_runtime_interstage_sequence`.
The response values are the values that test checks.

```json
{
  "vap_source": "PROGRAM p; ia := Interstage_active(1, 2); IF Stage_active(1) AND (Stage_duration(1) >= 2) THEN Interstage(1, 2) END.",
  "pua_source": "$SIGNAL_GROUPS\n$\n K1 1\n K2 2\n$STAGES\n$\nstage_1 K1\nred K2\nstage_2 K2\nred K1\n$STARTING_STAGE\n$\nstage_1\n$INTERSTAGE ----\nlength [s]  : 3\nfrom stage : 1\nto stage : 2\n$- - -\n K1 -127 0\n K2 3 127\n$END\n",
  "config": {
    "timings": {
      "1": { "amber": 2.0, "red_amber": 0.0, "min_green": 0.0, "min_red": 0.0 },
      "2": { "amber": 0.0, "red_amber": 1.0, "min_green": 0.0, "min_red": 0.0 }
    },
    "detectors": []
  },
  "steps": [
    { "detectors": {}, "read_vars": ["IA"] },
    { "detectors": {}, "read_vars": ["IA"] },
    { "detectors": {}, "read_vars": ["IA"] },
    { "detectors": {}, "read_vars": ["IA"] },
    { "detectors": {}, "read_vars": ["IA"] },
    { "detectors": {}, "read_vars": ["IA"] }
  ]
}
```

```json
{
  "program": "p",
  "steps": [
    { "time": 1.0, "displays": { "1": "Green", "2": "Red" },      "vars": { "IA": 0.0 } },
    { "time": 2.0, "displays": { "1": "Amber", "2": "Red" },      "vars": { "IA": 0.0 } },
    { "time": 3.0, "displays": { "1": "Amber", "2": "Red" },      "vars": { "IA": 1.0 } },
    { "time": 4.0, "displays": { "1": "Red",   "2": "Red" },      "vars": { "IA": 1.0 } },
    { "time": 5.0, "displays": { "1": "Red",   "2": "RedAmber" }, "vars": { "IA": 0.0 } },
    { "time": 6.0, "displays": { "1": "Red",   "2": "Green" },    "vars": { "IA": 0.0 } }
  ]
}
```

## `/rbc`: ring-barrier (NEMA-style) controller

Request `RbcRunRequest`: `phases`, a list of `PhaseConfig`, and `steps`, a list of
`RbcStepRequest`. All times are in **tenths of a second**.

`PhaseConfig`:

| Field | Type | Meaning |
|---|---|---|
| `sg_id` | u32 | Signal group. Must be unique. |
| `ring` | usize | Ring `0..=3` |
| `barrier_group` | u32 | Barrier groups are served in ascending order, then the cycle repeats |
| `min_green` | u32 | Minimum green time |
| `passage` | u32 | Gap-out time: green ends this long after the last detection, once `min_green` is over |
| `max_green` | u32 | Maximum green time, counted from the start of green |
| `yellow` | u32 | Yellow time |
| `red_clearance` | u32 | Red-clearance time |
| `recall` | bool | Minimum recall: the phase is called whenever it is not green |

`RbcStepRequest`:
- `dt` (u32): step length.
- `actuated` (`[u32]`): signal groups whose detectors report presence during this step.

Response: a **bare JSON array**, one `RbcStepResponse` per step. Each has:
- `time` (u64): controller time, in tenths of a second;
- `outputs`: one `SignalGroupOutput` per phase, in the same order as `phases`.

`SignalGroupOutput`:

| Field | Meaning |
|---|---|
| `sg_id` | Signal group |
| `interval` | `"Green"`, `"Yellow"`, `"RedClearance"` or `"Red"`. **Use this field to draw the signal.** |
| `color` | Output code: Green 0, Yellow 1, Red 2, RedClearance 3. Which code means which color has not been confirmed from the DLL. |
| `vissim_state` | Code sent to Vissim: color 0 → 2, color 1 → 1, colors 2 and 3 → 8 |
| `rbc_state` | RBC-internal state after the write: Green 0, Yellow 2, either red 3. What these values mean is unconfirmed. |

A green phase stays green when no other phase is calling.

Example. This is the fixture from `engine_api.rs` `rbc_run_matches_direct_runtime`. Phase 1 is on
recall. Phase 2 is detected in step 1. Phase 1 gaps out after its 5 s minimum green.

```json
{
  "phases": [
    { "sg_id": 1, "ring": 0, "barrier_group": 0, "min_green": 50, "passage": 20, "max_green": 200, "yellow": 30, "red_clearance": 20, "recall": true },
    { "sg_id": 2, "ring": 0, "barrier_group": 0, "min_green": 50, "passage": 20, "max_green": 200, "yellow": 30, "red_clearance": 20, "recall": false }
  ],
  "steps": [
    { "dt": 10, "actuated": [2] },
    { "dt": 10, "actuated": [] },
    { "dt": 10, "actuated": [] },
    { "dt": 10, "actuated": [] },
    { "dt": 10, "actuated": [] },
    { "dt": 10, "actuated": [] }
  ]
}
```

```json
[
  { "time": 10, "outputs": [
      { "sg_id": 1, "interval": "Green", "color": 0, "vissim_state": 2, "rbc_state": 0 },
      { "sg_id": 2, "interval": "Red",   "color": 2, "vissim_state": 8, "rbc_state": 3 } ] },
  { "time": 20, "outputs": [ "...same as time 10..." ] },
  { "time": 30, "outputs": [ "...same as time 10..." ] },
  { "time": 40, "outputs": [ "...same as time 10..." ] },
  { "time": 50, "outputs": [ "...same as time 10..." ] },
  { "time": 60, "outputs": [
      { "sg_id": 1, "interval": "Yellow", "color": 1, "vissim_state": 1, "rbc_state": 2 },
      { "sg_id": 2, "interval": "Red",    "color": 2, "vissim_state": 8, "rbc_state": 3 } ] }
]
```

The `"...same as time 10..."` entries are shortened for this page. The real reply repeats the
full two-element `outputs` array.

## `/pedestrians`: social-force pedestrian step

Request: `{ "population": ..., "motion": [...], "request": PedestrianStepRequest }`. Field names
come from the `engine_routes.py` docstring.

`population`, built from `AgentPopulation`:
- `grid`: `GridSpec`, with these fields:
  - `origin`: `[x, y]`;
  - `cell_size`: `[sx, sy]`, both > 0;
  - `nx`, `ny`: i32.
- `agents`: `[Agent]`, with these fields:
  - `id`: u64;
  - `pos`: `[x, y]`, in m;
  - `desired_speed`: m/s;
  - `parameters`: an index into `request.params`;
  - `cell`: `[ix, iy]`, recomputed by the engine;
  - `value_0x30`, `group_0x70`, `flag_0x108`, `ctor_scale`, `kind`: carried through as given.
    Their meaning is unconfirmed; send `0`, `0`, `false`, `1.0`, `0`.

`nx` and `ny` must each be at least 1, and `nx * ny` at most 4 194 304.

The engine rebuilds the population with `AgentPopulation::new(grid)` plus `add_agent` for each
agent, because the step reads the per-cell buckets that `add_agent` fills. Don't send `cells` or
`neighbor_cells`; the engine ignores them.

`motion`: one `{ "vel": [vx, vy], "goal": [gx, gy] }` per agent, in the same order as `agents`.

`request` (`PedestrianStepRequest`):

| Field | Type | Meaning |
|---|---|---|
| `params` | `[SocialForceParams]` | Each has `ap`, `bp`, `as_`, `bs`, `lambda`. The names follow Helbing; what each one means is unconfirmed. |
| `walls` | `[{ "a": [x, y], "b": [x, y] }]` | Straight wall segments |
| `config.dt` | f64 | Time step (s). Must be > 0 and finite. |
| `config.tau` | f64 | Relaxation time of the goal force (s). Must be > 0 and finite. |
| `config.radius` | f64 | Body radius (m), the same for every agent |
| `config.cutoff_distance` | f64 | Social-force cutoff (m) |
| `config.max_speed_factor` | f64 | Speed is capped at `max_speed_factor * desired_speed` |
| `config.goal_radius` | f64 | Inside this distance of its goal, an agent's desired velocity is 0 (m) |
| `steps` | u32 | **Required.** How many steps of `config.dt` the engine runs before it replies with the final state. An integer, not a list as in `/vap` and `/rbc`. `0` returns `pos` and `vel` unchanged, with `cell` recomputed from `pos`. |

Response `PedestrianStepResponse`: `agents`, in the same order as the request. Each entry has:
- `id`;
- `pos`: `[x, y]`;
- `vel`: `[vx, vy]`;
- `cell`: `[ix, iy]`.

The response holds only the **final** state, not one frame per step.

### Pedestrian frame fields (`PedestrianFrame`)

`PedestrianRuntime::step(dt)` and `frame()` return a `PedestrianFrame`. The HTTP route does not
return frames yet. A player should still use this shape: it is what a stateful or streaming
endpoint would send.

| Field | Type | Meaning |
|---|---|---|
| `time` | f64 | Simulation time after the step (s): the sum of every `dt` since `new` or `reset` |
| `ids` | `[u64]` | Agent ids |
| `positions` | `[[x, y]]` | Positions (m) |
| `speeds` | `[f64]` | Speed magnitude `sqrt(vx² + vy²)` (m/s) |
| `goals` | `[[x, y]]` | Goal points (m) |

The arrays are parallel: index `i` is the same agent in every array, in population order. A step
that fails changes nothing. `PedestrianRuntime::new` ignores `config.dt`; each `step(dt)` call
supplies its own step length.

Example. This is the fixture from `engine_api.rs` `pedestrian_step_reports_state`: one agent
walks from the origin toward (10, 0).

```json
{
  "population": {
    "grid": { "origin": [-10.0, -10.0], "cell_size": [2.0, 2.0], "nx": 10, "ny": 10 },
    "agents": [
      { "id": 7, "pos": [0.0, 0.0], "cell": [0, 0], "desired_speed": 1.34, "parameters": 0,
        "value_0x30": 0.0, "group_0x70": 0, "flag_0x108": false, "ctor_scale": 1.0, "kind": 0 }
    ]
  },
  "motion": [ { "vel": [0.0, 0.0], "goal": [10.0, 0.0] } ],
  "request": {
    "params": [ { "ap": 2.0, "bp": 0.3, "as_": 10.0, "bs": 0.2, "lambda": 0.5 } ],
    "walls": [],
    "config": { "dt": 0.1, "tau": 0.5, "radius": 0.2, "cutoff_distance": 3.0,
                "max_speed_factor": 1.3, "goal_radius": 0.1 },
    "steps": 1
  }
}
```

```json
{ "agents": [ { "id": 7, "pos": [0.026800000000000004, 0.0], "vel": [0.268, 0.0], "cell": [5, 5] } ] }
```

The same request with `"steps": 10` runs 1 s and replies:

```json
{ "agents": [ { "id": 7, "pos": [0.8615525617664002, 0.0], "vel": [1.196118595584, 0.0], "cell": [5, 5] } ] }
```

Without `steps`, the bridge replies `422`:

```json
{ "error": { "code": "engine_rejected", "message": "bad request: request: missing field `steps`" } }
```

A `PedestrianFrame` for the same state looks like this:

```json
{ "time": 0.1, "ids": [7], "positions": [[0.026800000000000004, 0.0]], "speeds": [0.268], "goals": [[10.0, 0.0]] }
```

## Error responses

Every error the bridge produces has this body:

```json
{ "error": { "code": "engine_rejected", "message": "VAP runtime error: detector port 7 is not defined" } }
```

| HTTP | `code` | When |
|---|---|---|
| 400 | `bad_json` | The body is not JSON |
| 400 | `bad_request` | The body is JSON but not an object |
| 422 | `engine_rejected` | The engine exited with a non-zero code. `message` is the last line of its stderr: the `ApiError` text described below, or `engine exited with code N` if stderr was empty. |
| 500 | `engine_failed` | The engine exited with code 0 but its stdout was not JSON |
| 503 | `engine_unavailable` | No engine binary is configured, or it cannot be started |
| 504 | `engine_timeout` | The engine took longer than 30 s, for example `vap took longer than 30 s` |

Other failures come from tornado, not from the bridge, and are not JSON: an unknown path gives a
404 page, and `GET` on these routes gives 405.

`ApiError` message texts, which appear as `message` in `engine_rejected` errors:

- **All routes**, a request that does not decode: `bad request: <path>: <what>`, where `<path>`
  is the dotted location in the body. For example:
  - `` bad request: request: missing field `steps` ``
  - `bad request: request.steps: expected an integer (u32)`
  - `` bad request: motion[0]: missing field `vel` ``
  - `bad request: population.grid: nx and ny must be at least 1, got 0 x 10`
- **VAP** (`VapError`'s `Display`):
  - `VAP line N: <msg>`: syntax error
  - `line N: unsupported construct: <c>`
  - `PUA line N: <msg>`
  - `VAP: <msg>`: semantic error, for example assigning to a timer
  - `VAP runtime error: <msg>`, for example:
    - `detector port 7 is not defined`
    - `signal group 9 is not defined`
- **RBC** (Rust `Debug` formatting, not friendly text):
  - `RingOutOfRange { sg_id: 1, ring: 4 }`: the ring is above 3
  - `DuplicateSignalGroup(3)`
  - `Rbc(UnknownSignalGroup(5))`, `Rbc(InvalidVissimState(n))`, `Rbc(InvalidRbcState(n))`
- **Pedestrians**: checked before any step runs, so a rejected request moves no agents:
  - `N motion entries for M agents`
  - `population grid is not set`
  - `grid cell size must be positive`
  - `agent <id> uses parameter set <k> of <n>`
  - `dt must be positive, got <dt>`
  - `tau must be positive, got <tau>`

Show `message` to the user as it is. Branch on `code` and the HTTP status, not on the message
text.
