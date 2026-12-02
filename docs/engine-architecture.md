# Engine architecture: `crates/vissim_w74`

This page maps the Rust engine modules and shows how data moves through them. It covers the
W74 step, the SUMO adapters, lane change, priority and conflict areas, the signal engine
(VAP and RBC), the pedestrian runtime, the engine API and the RNG. For each area it says what
has been checked against the decompiled binary and what has not.

Companion pages:
- `docs/engine-api.md`: the wire contract for `/vap`, `/rbc` and `/pedestrians`.
- `crates/vissim_w74/README.md`: the address → function table.
- `crates/vissim_w74/analysis/*.md`: the evidence behind each port.

## Terms used here

| Term | Meaning |
|---|---|
| **Proven** | Control flow and arithmetic copied from the Ghidra decompile of a named address. Offsets are proven. |
| **UNPROVEN meaning** | The offset and how it is used are proven, but the *name* of the field or state is a guess. The code marks these `UNPROVEN`. |
| **Not from the binary** | Written from a manual or a textbook model, or plain glue code. Nothing in it was recovered from the binary. |
| **Injected** | A callee that has not been ported is passed in as a trait, closure or typed input. The port never guesses its body. |

## Source binaries

| Binary | Areas |
|---|---|
| VISSIM 2027 `Simulation.dll` | W74 car-following, lane change, priority rules, conflict areas, the internal two-stage signal controller, insertion, platoon, RNG call sites |
| `RBCController.dll` (RBC2025) | Ring-barrier signal-group state tables and the `SC_DLL_Calculate` output mapping |
| PedestrianModel 2027 | Social-force parameter getters, the cutoff, and the agent population and grid |
| "VAP - Manual.pdf" (Vissim 2025) | The VAP/PUA language. This is a manual, not a binary. |
| `MATHBASE.DLL` (not decompiled) | The xoshiro256++ core. Only its inlined call sites have been seen. |

## Module map

The crate has no dependencies (`[dependencies]` is empty in `Cargo.toml`). In the dependency
lists below, every `→` is a `use crate::…` import.

### 1. W74 longitudinal step

| Module | Role | Source | Depends on |
|---|---|---|---|
| `lib.rs` | `CarFollowingModel` factory (with the platooning wrapper), `FollowingBehavior`, `approximate_gross_safety_distance`, `get_w74_ax_add_internal` | Proven: 0x18003faa0, 0x180042ef0, 0x180043780 | none |
| `step.rs` | `step()`: runs slot 13, then clamps to `[-emergency_decel, max_accel]`. Codes 0–2 call the injected `fallback` closure. | Composition | `slot13`, `acceleration_builder` |
| `slot13.rs` | Outer dispatcher. Picks state code 0..4. Code 3 → candidates, code 4 → slot 14, codes 0/1/2 → `Unsupported` | Proven: 0x1800433a0 | `state_fill`, `acceleration_candidates`, `acceleration_builder` |
| `state_fill.rs` | Six-double W74 state filler | Proven: 0x180043190 | none |
| `acceleration_candidates.rs` | Acceleration-candidate builder (code 3) | Proven: 0x1800445b0 | none |
| `acceleration_builder.rs` | Slot 14 result builder (code 4). `ZS` and the recovery flag are passed in. | Proven: 0x1800442a0 | none |
| `controller.rs` | Stable desired-distance controller. SUMO falls back to it. | Not from the binary (manual formula) | `desired_distance` |
| `desired_distance.rs` | `d = ax + (bx_add + bx_mult·z)·√v` | Manual §1.20.11.7 | none |
| `full_model.rs` | `decide(Request, &mut impl Network)`: one typed dispatch over longitudinal, lane-change, rear-reach, priority and signal requests. Adds `gap_guard` on the longitudinal path. | Composition. `gap_guard` is not from the binary. | `step`, `acceleration_builder`, `lane_change`, `priority_real`, `signal_real` |

**Standalone W74 ports.** These are proven leaf ports, but `step` does not call them yet. Each one
has its own unit tests.
- `state_extract` (slots 1/2) and `state_real` → `gap_real`, `state_extract`
- `gap_real` (0x1800437e0, 0x18003fc60, 0x180043990)
- `cached_lookup` (0x180077d50, 0x180042530, 0x18003fd20)
- `comfort_gap` (slots 6/12) and `comfort_gap_real` (0x180043d80, 0x1801d79d0)
- `closing_threshold` (slot 7)
- `thresholds` (slot 10 and the W74/W99 shared helpers)
- `action` (slot 11)
- `platoon` (0x180385db0, 0x180386360)
- `insertion` (0x1800559c0, 0x1801114b0)
- `mapping`, which maps SUMO-like state onto the `gap_real` and `acceleration_builder` structs → `gap_real`, `acceleration_builder`

### 2. Lane change

| Module | Role | Source | Depends on |
|---|---|---|---|
| `lane_change.rs` | `wunsch_spw_richtung` (lane-change desire and direction) and `rear_adjacent_reaches_front_earlier` | Proven: 0x1801db2a0 (decision tail), 0x1801d1f00, 0x1801daff0, 0x1801ab9f0 | none |
| `lane_change_gap.rs` | Winner-ALC gap acceptance: front vehicle allows, gap check, second-next-lane cancel, must-cancel (`MustCancelOps` is injected) | Proven: 0x1801ab550, 0x1801abd00, 0x1801ac270, 0x1801ac3b0 | `lane_change` |

The lane-info concretizer, the speed estimates and the route lookups are typed inputs. The
stochastic lane choice (`ILaneInfoConcretizer::StochasticChoiceMode`, which consumes RNG) is not
ported.

### 3. Priority and conflict areas

| Module | Role | Source | Depends on |
|---|---|---|---|
| `priority_real.rs` | `handle_priority_tree`. The per-item gap evaluation `FUN_180173050` is injected as `eval` (through `Network::evaluate_gap`). | Proven: 0x180172de0 | none |
| `conflict_gap.rs` | `check_conflict_area_gap` and `handle_crossing` dispatch. The crossing-state classifier is a typed input. | Proven: 0x18004aea0, 0x18004d910 | none |
| `conflict_handlers.rs` | Leaf handlers: right of way, crossing state 5, merging, default | Proven: 0x180048d40, 0x18004d630, 0x18004b0c0, 0x18004afd0 | none |

### 4. SUMO adapters

| Module | Role | Depends on |
|---|---|---|
| `sumo_adapters.rs` | Converts SUMO-shaped data into decompile-shaped inputs: 0-based lanes counted from the right, positive decelerations, link ids, seconds. Entry point: `decide_sumo_step(SumoStepInput, &mut impl SumoEnv) -> SumoDecision`. `SumoEnv: Network` adds the unported conflict and lane-change-gap callbacks. | `full_model`, `step`, `acceleration_builder`, `lane_change`, `lane_change_gap`, `priority_real`, `conflict_gap`, `conflict_handlers`, `signal_real`, `signal_controller` |
| `sumo_signal_adapter.rs` | Converts SUMO detector ids, `SUMOTime` ms and occupancy % into `EngineInputs`. Writes the displays back as a SUMO `LinkState` string. `SumoSignalSource` is injected. | `signal_engine`, `vap`, `vap_runtime`, `rbc_runtime` |

Neither adapter adds any behaviour.

**Not compiled:** `sumo_signal_adapter.rs` and `pedestrian_validation.rs` are in `src/` but not
declared in `lib.rs`. They are untracked in git, so neither they nor their tests are built yet. The same holds for
`pedestrian_api.rs` (a stateful `reset`/`step`/`frame` layer over `PedestrianRuntime` with its own
`to_json`), which appeared while this page was being written.

**Consumer:** `crates/sumo_core/src/microsim/cfmodels/mscf_model_wiedemann.rs` is the only crate
that depends on this one. It is opt-in per `vType` param:
- `vissimW74`: `vissim_secure_gap` replaces `get_secure_gap`.
- `vissimW74Full`: calls `step::step` directly, with the 2 m one-step gap check and a fallback to `controller::acceleration`.
- `vissimW74FullModel`: goes through `sumo_adapters::decide_sumo_step`. Only longitudinal inputs are sent.

`WiedemannNetwork` implements `SumoEnv`. For slot-13 codes 0–2 it returns SUMO's own Wiedemann
acceleration.

### 5. Signal engine

| Module | Role | Source | Depends on |
|---|---|---|---|
| `signal_real.rs` | `SetCurrentState`, `UpdateSignalGroups`, `advance_next_state` | Proven: 0x1803c4a80, 0x1803b24e0, 0x1803b20b0. State names are UNPROVEN. | none |
| `signal_controller.rs` | Two-stage controller `Start` and the stop-sign "only on red" loop | Proven: 0x1803b23c0, 0x1803d0370 | `signal_real` |
| `vap.rs` | VAP/PUA parser and the `Machine` interpreter (state in `BTreeMap`s; `VapEnv` trait) | VAP manual ch. 3 and 5. Not from the binary. | none |
| `vap_runtime.rs` | `VapRuntime::step`: detector inputs in, displays out. Time is counted in integer controller ticks. | VAP manual §3.4, 3.6, 3.7 | `vap` |
| `rbc_controller.rs` | VISSIM↔RBC signal-group state tables | Proven: `FUN_180087810`, `FUN_1800875d0`. Names are UNPROVEN. | none |
| `rbc_runtime.rs` | Ring-barrier loop in integer tenths of a second, color → state output mapping | Output mapping proven (`FUN_180014e30`). The timing rules are standard NEMA (`shortcut:`). | `rbc_controller` |
| `signal_engine.rs` | `SignalEngine::{Vap, Rbc}`: one `step(&EngineInputs) -> EngineOutput`. A time that is off the engine's grid returns an error; it is never rounded. | Glue | `vap`, `vap_runtime`, `rbc_runtime` |
| `signal_scenario.rs` | Scripted-demand runner on a fixed grid `time = k·step` | Glue | `signal_engine`, `vap`, `vap_runtime`, `rbc_runtime` |

`signal_real` and `signal_controller` model VISSIM's *internal* two-stage controller.
`signal_engine` covers the *external* controllers (VAP, RBC). The two signal paths do not share
any code.

### 6. Pedestrian runtime

| Module | Role | Source | Depends on |
|---|---|---|---|
| `pedestrian.rs` | `SocialForceParams` (A, B, λ getters) and `get_social_force_cutoff` | Proven: `Agent::GetAp/GetBp/…`, 0x18002b950 | none |
| `pedestrian_population.rs` | `AgentPopulation` with `AddAgent`, `CreateAgent`, `IterateNeighbors` and the grid | Proven: 0x180003b00, 0x180003cf0, 0x180003930 | `pedestrian` |
| `pedestrian_step.rs` | Social-force step: forces, relaxation, speed clamp, walls | Helbing textbook model. Not from the binary (`shortcut:`). | `pedestrian`, `pedestrian_population` |
| `pedestrian_runtime.rs` | `PedestrianRuntime`: owns the population and its motion, `step(dt) -> PedestrianFrame`. It cannot add agents after construction. | Glue | `engine_api`, `pedestrian`, `pedestrian_population`, `pedestrian_step` |
| `pedestrian_scenario.rs` | Spawn schedule plus stepping, one frame per step | Glue | `engine_api`, `pedestrian*`, `pedestrian_runtime` |
| `pedestrian_validation.rs` | Invariant checks on frames, with seeded random scenarios (*not compiled*, see §4) | Glue | `engine_api`, `pedestrian*`, `pedestrian_runtime`, `rng` |

### 7. Engine API

`engine_api.rs` defines typed request and response structs plus pure handlers. It has no
transport and no serde.
- `handle_*_step` advances a runtime that the caller owns: `handle_vap_step`, `handle_rbc_step`, `handle_pedestrian_step`.
- `handle_*_run` builds the runtime from the request and runs it to the end: `handle_vap_run`, `handle_rbc_run`.
- Errors are reported as `ApiError`.

It depends on `vap`, `vap_runtime`, `rbc_runtime`, `pedestrian`, `pedestrian_population` and
`pedestrian_step`. There is a cycle: `pedestrian_runtime` uses `engine_api` for validation, and
`engine_api` names pedestrian types.

Transport is `tools/sumo_bridge/engine_routes.py`, which runs `$VISSIM_ENGINE_BIN <kind> -` with
JSON on stdin and stdout. No such binary exists in the repo yet, so every route returns
`503 engine_unavailable` (see `docs/engine-api.md`).

### 8. RNG

| Module | Role | Source | Depends on |
|---|---|---|---|
| `rng.rs` | `Xoshiro256pp`: `from_seed`, `from_state`, `next_u64`, `next_f64` with `(x>>11)·2⁻⁵³` | Transition and double mapping proven (inlined in `TEchtesFahrzeug::SetRandomNumberGenerator`). The seed mixer is UNPROVEN. | none |
| `z_sample.rs` | W74 `z`: normal(0.5, 0.15), clipped to [0, 1] | Manual. The normal-sampling wrapper (`UTILITIES.DLL`) is not decompiled. | `rng` |

All 15 W74 vtable slots are deterministic and draw no random numbers (`analysis/rng.md` §3).
Nothing in production calls `sample_z`; SUMO passes `z = 0.5` to the controller fallback. The
only module that uses `rng` is `pedestrian_validation`, which uses it for test seeds.

## Dependency diagram

Arrows point from the caller to the callee. `[inj]` marks a dependency that is injected rather
than ported.

```
sumo_core::mscf_model_wiedemann  (vType params vissimW74 / vissimW74Full / vissimW74FullModel)
 ├─► lib::approximate_gross_safety_distance          (secure gap)
 ├─► step::step ──► controller ──► desired_distance   (Full: 2 m check + fallback)
 └─► sumo_adapters::decide_sumo_step                  (FullModel)
       │  SumoEnv : Network  [inj: slot-13 codes 0-2, FUN_180173050, conflict/LC callbacks]
       ├─► full_model::decide
       │     ├─► step::step ─► slot13 ─┬─► state_fill
       │     │                         ├─► acceleration_candidates   (code 3)
       │     │                         └─► acceleration_builder      (code 4)
       │     │                         [codes 0,1,2 ─► Network::longitudinal_fallback]
       │     ├─► lane_change (wunsch_spw_richtung, rear_adjacent_reaches_front_earlier)
       │     ├─► priority_real::handle_priority_tree  [inj: eval]
       │     └─► signal_real::update_signal_groups
       ├─► lane_change_gap ─► lane_change
       ├─► conflict_gap / conflict_handlers
       └─► signal_controller ─► signal_real

Standalone W74 leaves (tested, not wired into step):
  state_real ─► state_extract, gap_real    mapping ─► gap_real, acceleration_builder
  cached_lookup  comfort_gap  comfort_gap_real  closing_threshold  thresholds  action
  platoon  insertion

tools/sumo_bridge/engine_routes.py ──(stdin/stdout JSON, binary missing)──► engine_api
engine_api ─┬─► vap_runtime ─► vap
            ├─► rbc_runtime ─► rbc_controller
            └─► pedestrian_step ─► pedestrian_population ─► pedestrian
pedestrian_runtime ─► engine_api, pedestrian_step, pedestrian_population
pedestrian_scenario ─► pedestrian_runtime, engine_api
signal_scenario ─► signal_engine ─┬─► vap_runtime ─► vap
                                  └─► rbc_runtime ─► rbc_controller
(not in lib.rs) sumo_signal_adapter ─► signal_engine
(not in lib.rs) pedestrian_validation ─► pedestrian_runtime, engine_api, rng
z_sample ─► rng
```

## Data flow

### Vehicle step (SUMO FullModel path)

1. SUMO calls `follow_speed` with `speed`, `gap2pred`, `predSpeed` and `ts()`.
   `vissim_sumo_input` builds the 7-double `state` (gap + length, Δv, secure gap, dt, …, net
   gap). This mapping is an approximate `shortcut:`, because the VISSIM state iterator is not
   ported.
2. `decide_sumo_step` turns the SUMO structs into `StepInputs` (`subject_vehicle`,
   `other_vehicle`, `step_inputs`) and calls `full_model::decide(Request::Longitudinal)`.
3. `step` → `slot13` fills the six-double state, picks a code, and builds the acceleration
   (code 3 or 4) or calls `Network::longitudinal_fallback` (codes 0–2: SUMO Wiedemann). The
   result is clamped to `[-emergency_decel, max_accel]`.
4. `gap_guard` caps the acceleration so that the one-step Euler net gap stays ≥ 0
   (`state[6]` > 0 only).
5. SUMO integrates `v + a·dt`.

### Signal step

1. `EngineInputs` (end-of-step time, detector readings, calls) goes to `SignalEngine::step`.
2. VAP: one controller tick per step (1 / VAP_Frequency s). RBC: the elapsed tenths of a second.
   A time off the grid → `EngineError`.
3. `EngineOutput` holds the signal-group displays (`Red`, `RedAmber`, `Green`, `Amber`, …).
   `sumo_signal_adapter` would map these to `LinkState` chars, but it is not compiled yet.

### Pedestrian step

The flow is `PedestrianStepRequest` or `PedestrianRuntime::step(dt)` →
`engine_api::handle_pedestrian_step` (validation) → `pedestrian_step` (neighbor query through
the `AgentPopulation` grid, within the social-force cutoff) → `PedestrianFrame` (position, speed
and goal per agent).

Over HTTP, nothing is kept between requests. The client sends `pos` and `vel` back in the next
request.

### Determinism

- Interpreter state is held in `BTreeMap`s.
- The scenario runners compute `time = k·step` instead of accumulating it.
- VAP time is integer ticks and RBC time is integer tenths of a second.
- `tests/engine_regression.rs` (untracked, 16 tests) checks that equal requests give equal
  replies.

## Proven vs unproven

| Area | Proven (decompile) | Unproven, injected or not from the binary |
|---|---|---|
| W74 safety distance | Factory, `ApproximateGrossSafetyDistance`, `GetW74axAddInternal`. The params reach `get_secure_gap` (unit tests: 53 → 56/57/63 m). | On Project1 the params change nothing, because SUMO uses the secure gap only in lane change and insertion (`project1_calibration3.md`). |
| W74 accel step | Slots 13 and 14, candidates, state fill | Codes 0/1/2 (network, comfort gap, cached speed) are unsupported and fall back to SUMO. The SUMO→7-double state mapping is approximate. `gap_guard` is not from the binary. FullModel still collides: 2/10 runs on lane `19_0`, gap −0.5 m, and 0 of 81 vType variants are collision-free. |
| W74 leaf helpers | Slots 1/2/6/7/10/11/12, the gap and comfort-gap formulas, platoon, insertion (offsets) | Field meanings are UNPROVEN. These helpers are not wired into `step`. The platoon `gap_count` (4N−1 vs N−1) is contested (`analysis/audit.md`). |
| Lane change | `WunschSpwRichtung` tail, rear-reach, Winner-ALC gap checks | The lane-info concretizer, speed estimates, route lookups and stochastic choice are inputs. SUMO does not use these yet. |
| Priority / conflict | `HandlePriorityTree`, conflict dispatch, 4 leaf handlers | `FUN_180173050` gap eval and the crossing-state classifier `FUN_18004db20` are injected. SUMO does not use these yet. |
| Internal signals | `SetCurrentState`, `UpdateSignalGroups`, `Start`, the stop-sign loop | Symbolic state names |
| VAP | none (manual-based) | The whole interpreter. Constructs that the manual documents but the port does not implement return `VapError::Unsupported`. |
| RBC | State tables, `SC_DLL_Calculate` color mapping, tenths-of-a-second time, 4 rings | The ring-barrier timing (min green, gap-out, max-out, clearance) is NEMA logic, not the RBC vtable `+0x48` step. |
| Pedestrians | A/B/λ getters, cutoff, population add/create/neighbor iteration | The step function (Helbing forces, relaxation, clamp) is not decompiled. Fields named by offset are UNPROVEN. |
| RNG | xoshiro256++ transition, 53-bit double mapping, per-vehicle inline streams | The seed mixer, the `MATHBASE`/`UTILITIES` bodies and the draw schedule. Bit-exact stream parity with VISSIM is not possible yet. |
| Engine API | Handlers and types are tested in-crate | No serde and no engine binary. The JSON field names are not final. |

## Gaps that block end-to-end use

1. Two modules exist on disk but are not built: `sumo_signal_adapter` and `pedestrian_validation`. They need `pub mod` lines in `lib.rs`.
2. There is no engine binary behind `$VISSIM_ENGINE_BIN`, so the HTTP engine routes always return 503.
3. Slot-13 codes 0–2, and the network objects they reach, are still unported. Every FullModel
   step that lands on these codes uses SUMO's own Wiedemann acceleration.
4. SUMO uses only the longitudinal part of the engine. Lane change, priority, conflict areas and
   the internal signal paths are reachable only from the `vissim_w74` API and its tests.
