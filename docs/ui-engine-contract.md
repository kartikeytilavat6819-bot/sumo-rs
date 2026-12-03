# UI ↔ engine contract: VAP, RBC and pedestrian controls

This page defines how the browser UI drives the three VISSIM-port engines: which controls the UI
shows, what each control sends, what it does with the reply, how fast it steps, how it handles
errors, and what Reset means.

Sources:
- `crates/vissim_w74/src/engine_api.rs`: request and response types, handlers, `ApiError`
- `tools/sumo_bridge/engine_routes.py`: the `/vap`, `/rbc` and `/pedestrians` routes and error codes
- `docs/engine-api.md`: field-by-field wire format and worked examples. This page does not repeat
  the field tables; it refers to them.

Rules marked **engine** follow from the code. Rules marked **UI** are choices this contract makes
for the browser. The engine does not check them.

## 1. Ground rules

1. **engine**: The HTTP routes are stateless. Each `POST` builds a new controller or population
   from the request, runs every step in it, replies, and discards it. There is no session id,
   and no start, stop or reset endpoint.
2. **engine**: The runs are deterministic. Equal requests give equal replies
   (`vap_run_matches_runtime_interstage_sequence` checks this).
3. **engine**: A request succeeds or fails as a whole. `handle_vap_run` and `handle_rbc_run`
   collect their steps with `?`, so if step *k* fails, steps before *k* are not returned.
   `handle_pedestrian_step` validates the request before running any step.
4. **UI**: The browser owns all state. It keeps the configuration, the input history and the
   results it has shown. The engine only computes.
5. **UI**: Each engine panel has at most one request in flight. Disable the stepping controls
   while one is pending. Never send a second request to overlap the first.
6. **engine/UI**: The `vissim-engine` binary fixes the field names (see "Status" in
   `docs/engine-api.md`). Keep every request and reply in one adapter module per engine, so a
   rename touches one file. **engine**: every field is required; a missing one gives `422`, for
   example `` bad request: request: missing field `steps` ``.

Transport: `POST <bridge>/vap | /rbc | /pedestrians` with a JSON object body and
`Content-Type: application/json`. The bridge default is `http://127.0.0.1:8765`. CORS is open
(`*`). The bridge stops a request after 30 s.

## 2. Panel states

Every engine panel has these states:

| State | Meaning | Controls enabled |
|---|---|---|
| `empty` | No configuration loaded | Load / edit configuration |
| `dirty` | The configuration was edited since the last check | Validate, Reset |
| `ready` | The configuration passed Validate; at t = 0 or paused | Step, Run N, Play, Reset, input controls, edit configuration |
| `running` | Play is on | Pause, input controls |
| `busy` | A request is in flight | Pause (stops the next tick only) |
| `error` | The last request failed (see §7) | Reset, edit configuration; Retry if the error is retryable |
| `offline` | The bridge is unreachable or no engine is configured | Retry |

Editing the configuration in `ready` or `error` moves the panel to `dirty`, and the shown
results become stale (§8).

## 3. VAP panel (`/vap`)

### Controls

| Control | What it does |
|---|---|
| Load `.vap` / Load `.pua` | Reads the file text into `vap_source` / `pua_source`. Moves to `dirty`. |
| Signal group timings | Edits `config.timings["<sg>"]` = `{amber, red_amber, min_green, min_red}`, in seconds. A group with no entry gets all zeros. |
| Detector ports | Edits `config.detectors`, the ports the logic may query. |
| Validate | Sends the configuration with `steps: []` (§3 requests). |
| Detector buttons, one per port in `config.detectors` | Set that port's `DetectorInput` for the next step (see below). |
| Watch variables | Edits the `read_vars` list. It is sent with every step. |
| Step | Advances one controller step. |
| Run N | Advances N steps in one request. |
| Play / Pause | Calls Step, or Run with a batch, on a timer (§6). |
| Reset | §8 |

**UI** detector button conventions. The engine only sees the numbers.
- *Pulse* (one click): for the next step only, send
  `{front_ends: 1, rear_ends: 1, occupancy: 0, headway: 0, occup_rate: 0, velocity: 0, veh_length: 0}`.
- *Hold* (toggle): while it is on, send `front_ends: 1` on the first held step, then
  `occupancy` = seconds held so far. Send `rear_ends: 1` on the step where it is released.
- A port with no button pressed is left out of `detectors`. **engine**: a port left out reads
  as all zeros. **engine**: a port that is not in `config.detectors` is an error.

### Requests

Validate:
```json
{ "vap_source": "...", "pua_source": "...", "config": { "timings": {...}, "detectors": [...] }, "steps": [] }
```
**engine**: this parses both files and builds the runtime, then runs nothing. The reply is
`{ "program": "<name>", "steps": [] }`. Show `program` in the panel header.

Step / Run N, sent with the panel at step *n*:
```json
{ "vap_source": "...", "pua_source": "...", "config": {...},
  "steps": [ <history[0]>, ..., <history[n-1]>, <new[0]>, ..., <new[N-1]> ] }
```
Each entry is a `VapStepRequest`: `{ "detectors": { "<port>": DetectorInput }, "read_vars": [...] }`.
The engine starts from t = 0 every time, so the UI resends the whole input history, followed by
the N new step inputs.

### Reply handling

`VapRunResponse = { program, steps: [VapStepResponse] }`, with
`VapStepResponse = { time, displays: {"<sg>": SignalDisplay}, vars: {"<name>": f64} }`.

- Take the last N entries of `steps` as the new results. Append their inputs to the history.
- **UI** check: entries `0..n-1` should equal the results already shown. If they differ, go to
  `error` with code `desync`: the configuration changed under the history, or the engine is not
  deterministic.
- Draw each signal group from `displays[sg]`. The 11 `SignalDisplay` values and their VAP names
  are listed in `docs/engine-api.md`.
- `time` is the simulation second at the end of the step. **engine**: one step is
  `1 / VAP_Frequency` s. The frequency is set in the `.vap` program and is not in the reply. The
  UI gets the step length from the first reply: `steps[0].time`.
- `vars` keeps the names exactly as requested. Names match without regard to case, and a variable
  that was never assigned reads 0.

## 4. RBC panel (`/rbc`)

### Controls

| Control | What it does |
|---|---|
| Phase table | One row per `PhaseConfig`: `sg_id`, `ring` (0..=3), `barrier_group`, `min_green`, `passage`, `max_green`, `yellow`, `red_clearance`, `recall`. All times are in **tenths of a second**. Show them in seconds and multiply by 10 when sending. |
| Validate | Sends the phases with `steps: []`. |
| Call buttons, one per `sg_id` | Pulse: put the group in `actuated` for the next step only. Hold (toggle): put it in `actuated` on every step while on. |
| Step length | `dt` in tenths of a second. **UI** default: `10` (1 s). |
| Step / Run N / Play / Pause / Reset | As in the VAP panel. |

### Requests

```json
{ "phases": [ PhaseConfig, ... ], "steps": [ { "dt": 10, "actuated": [2] }, ... ] }
```
Validate sends `steps: []`. **engine**: `RbcRuntime::new` checks the phases (ring out of range,
duplicate `sg_id`) and the reply is `[]`. Step and Run N resend the full history plus the new
steps, as in VAP.

### Reply handling

The reply is a **bare JSON array** of `RbcStepResponse = { time, outputs: [SignalGroupOutput] }`.
- `time` is the controller time in tenths of a second. Show `time / 10` s.
- `outputs` has one entry per phase, in `phases` order. **Draw from `interval`**
  (`"Green" | "Yellow" | "RedClearance" | "Red"`). `color`, `vissim_state` and `rbc_state` are
  for diagnostics only; what their codes mean is not confirmed yet.
- The same last-N and prefix-check rules as VAP apply.

## 5. Pedestrian panel (`/pedestrians`)

### Controls

| Control | What it does |
|---|---|
| Scene editor | Grid (`origin`, `cell_size` > 0, `nx`, `ny`); walls as segments `{a: [x,y], b: [x,y]}`; agents (`id`, `pos`, `desired_speed`, `parameters`, goal). |
| Parameter sets | `params[]`, each `{ap, bp, as_, bs, lambda}`. An agent's `parameters` is an index into this list. |
| Step config | `dt` > 0, `tau` > 0, `radius`, `cutoff_distance`, `max_speed_factor`, `goal_radius`. |
| Validate | Sends the current scene with `steps: 0`. |
| Step / Run N | Sends the current state with `steps: 1` or `steps: N`. |
| Play / Pause / Reset | §6, §8 |

### Requests

```json
{ "population": { "grid": GridSpec, "agents": [Agent, ...] },
  "motion": [ { "vel": [vx, vy], "goal": [gx, gy] }, ... ],
  "request": { "params": [...], "walls": [...], "config": StepConfig, "steps": N } }
```
- `request.steps` is **required**: an integer (u32), the number of `config.dt` steps the engine
  runs before it replies. It is a count, not a list of step inputs as in VAP and RBC.
  Example: the `docs/engine-api.md` fixture with `"steps": 10` replies
  `{"agents":[{"id":7,"pos":[0.8615525617664002,0.0],"vel":[1.196118595584,0.0],"cell":[5,5]}]}`.
- `motion[i]` belongs to `agents[i]`. **engine**: the two lists must have the same length.
- Send the agent fields whose meaning is unconfirmed as `value_0x30: 0`, `group_0x70: 0`,
  `flag_0x108: false`, `ctor_scale: 1.0`, `kind: 0`. Never send `cells` or `neighbor_cells`
  (`docs/engine-api.md` explains why).

Unlike VAP and RBC, the pedestrian state goes through the request, so the UI sends the
**current** state, not a history.

### Reply handling

`PedestrianStepResponse = { agents: [{ id, pos, vel, cell }] }`, in request order. It holds the
final state only, not one frame per step.
- For each `i`, copy `pos` and `cell` into `agents[i]` and `vel` into `motion[i]`. Keep goals
  and the other agent fields from the UI's own copy; the reply does not contain them.
- Simulation time is a UI counter: add `steps * config.dt` after every successful reply.
- Speed for display: `sqrt(vx² + vy²)`. This matches `PedestrianFrame.speeds`.
- **UI**: if Run N should animate every step, send N requests with `steps: 1` instead of one
  request with `steps: N`.
- `steps: 0` echoes `pos` and `vel` back unchanged, with `cell` recomputed from `pos`. Use it
  for Validate.

## 6. Step and polling cadence

The engine does not push anything. The UI clock drives every request.

| Setting | **UI** default |
|---|---|
| Sim speed | 1× (also 0.5×, 2×, 5×, 10×, Max) |
| Tick interval | `step_length / speed`: VAP `1/VAP_Frequency` s, RBC `dt/10` s, pedestrians `config.dt` s. At Max, the next tick starts when the previous reply arrives. |
| Batch size while playing | VAP/RBC: 1 step per request while any input control is used. With no pending input, Play may ask for up to 10 steps per request and show them one per tick. Pedestrians: `steps: 1` per request. |

Rules:
1. Send a tick's request only when the previous reply has arrived (§1.5). If a reply arrives
   after its tick time, show it at once and don't queue the missed ticks. The sim then runs
   slower than requested, and the UI shows the achieved speed.
2. A button press affects the **next** step that has not been requested yet. If a batch is
   already in flight, the press goes into the first step after that batch.
3. VAP and RBC resend the whole history, so each request costs more as the run gets longer.
   **UI** limit: stop Play and show "history limit reached, reset to continue" once a reply takes
   longer than 5 s, or the history passes 36 000 steps (1 h at 10 Hz). The bridge times out at
   30 s (`engine_timeout`).
4. Pause takes effect after the in-flight request. That reply is still shown.

## 7. Error states

The bridge sends every error it produces as
`{ "error": { "code": "...", "message": "..." } }`. Branch on the HTTP status and `code`. Show
`message` exactly as it is.

| HTTP / condition | `code` | Panel goes to | UI behaviour | Retry |
|---|---|---|---|---|
| 400 | `bad_json`, `bad_request` | `error` | UI bug: log the request body and show "internal request error". | No |
| 422 | `engine_rejected` | `error` | The configuration or inputs were rejected. Show `message` next to the configuration. Keep the last good results on screen, and don't add the failed inputs to the history. | After editing |
| 500 | `engine_failed` | `error` | The engine crashed or wrote no JSON. Show `message` and suggest Reset. | Yes |
| 503 | `engine_unavailable` | `offline` | "Engine not configured (VISSIM_ENGINE_BIN)" or "cannot start engine". Disable all stepping. | Yes (manual) |
| 504 | `engine_timeout` | `error` | Stop Play. Suggest a smaller batch or Reset (§6.3). | Yes |
| `fetch` rejects (network) | (UI) `bridge_offline` | `offline` | "Bridge not reachable at <url>". | Yes (manual) |
| 404 / 405, non-JSON body | (UI) `bridge_mismatch` | `offline` | The bridge has no engine routes. Show the status code. | No |
| Prefix check fails | (UI) `desync` | `error` | §3 reply handling. Offer Reset. | No |

Typical `engine_rejected` messages (full list in `docs/engine-api.md`):
- Any route, body does not decode: `bad request: <path>: <what>`, for example
  `` bad request: request: missing field `steps` ``. This is a UI bug, like a 400.
- VAP: `VAP line N: ...`, `PUA line N: ...`, `VAP runtime error: detector port 7 is not defined`
- RBC, in Rust `Debug` text: `RingOutOfRange { sg_id: 1, ring: 4 }`, `DuplicateSignalGroup(3)`
- Pedestrians: `N motion entries for M agents`, `agent <id> uses parameter set <k> of <n>`,
  `dt must be positive, got <dt>`

**engine**: a failed request changes nothing. VAP and RBC hold no state, and the pedestrian
handler validates before it steps. So after any error the UI stays at its last good step and
can continue from there once the cause is fixed.

## 8. Reset semantics

Reset happens entirely in the UI. No request is sent, because the engine keeps nothing between
requests.

| Engine | Reset clears | Reset keeps | Next request |
|---|---|---|---|
| VAP | Input history, shown results, time → 0, pending detector pulses. Hold toggles turn off. | `.vap`/`.pua` text, timings, detector ports, watch list | Starts at t = 0 by itself |
| RBC | Input history, shown results, time → 0, pending calls. Hold toggles turn off. | Phase table, `dt` | Starts at t = 0 by itself |
| Pedestrians | Positions, velocities and cells go back to the **initial snapshot**. Time → 0. | Scene, params, walls, config | Sends the snapshot state |

- **UI** pedestrian snapshot: when the user leaves the scene editor (or presses Validate), save
  `population` and `motion`. Reset restores them. This mirrors `PedestrianRuntime::reset`, which
  restores the population and motion given to `new`.
- Editing the configuration while there are results marks them stale. The UI then offers:
  - **Reset**: the default;
  - **Re-run inputs**: VAP/RBC only. Send the new configuration with the old input history and
    replace every shown result. The prefix check is skipped for this request.
- After Reset the panel goes to `ready` if the configuration was validated, and `dirty`
  otherwise. Reset also clears `error`, but not `offline`.
- **engine**: after a reset, VAP starts with the groups of the first `$STARTING_STAGE`s green,
  all other groups red, and every timer at 0. RBC starts every phase from its initial state at
  time 0.
