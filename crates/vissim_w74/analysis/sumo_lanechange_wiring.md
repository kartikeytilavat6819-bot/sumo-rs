# SUMO lane-change wiring (W74 -> MSLCM_LC2013::wantsChange)

Date: 2026-12-02. STATUS.md next step 3, first decision only.

## Interface

SUMO asks `MSLaneChanger::checkChange` -> `MSAbstractLaneChangeModel::wantsChange(laneOffset, ...)`,
which returns LCA_* flags (direction, reason, urgency, blocked). The C++ signature and meaning are unchanged:

1. `MSLCM_LC2013::wants_change` (`crates/sumo_core/src/microsim/lcmodels/mslcm_lc2013.rs`) runs the normal
   LC2013 `_wantsChange` first, so LC2013 keeps updating its internal state. If the vehicle's car-following model is
   Wiedemann with `vissimW74LaneChange=true`, it then returns the W74 answer instead.
2. `vissim_w74_wants_change` maps `preb` (`MSVehicle::LaneQ`) to `SumoLane` (allowed / change-left / change-right,
   `best_length = leave_by = LaneQ::length`) and `neighFollow` to `(speed, gap)`.
3. `MSCFModel_Wiedemann::vissim_lane_change_state` builds `SumoLaneChange` and a Winner-ALC `GapAcceptInput`
   (rear vehicle = `neighFollow`), puts the input into `WiedemannNetwork.gap`, and calls
   `sumo_adapters::decide_sumo_lane_change`. That function was split out of `decide_sumo_step` with no
   behaviour change. It runs `full_model::decide(Request::LaneChange)` -> `wunsch_spw_richtung`, then
   `SumoEnv::gap_accept_input` -> `winner_alc_gap_accept`.
4. W74 result -> flags:
   - no wish: `None`, so LC2013's own answer is used;
   - wish on the other side: `LCA_STAY | LCA_STRATEGIC`;
   - wish on this side: `LCA_LEFT/RIGHT | LCA_STRATEGIC | LCA_URGENT`, plus
     `LCA_BLOCKED_BY_LEFT/RIGHT_FOLLOWER` when the gap is rejected.

   `MSLaneChanger` still ORs in SUMO's own `blocked` flags, so W74 can only make a change stricter, never unsafe.

Opt-in vType params: `vissimW74=true` + `vissimW74LaneChange=true`. With these off, behaviour is unchanged.

## Tests

- `mscf_model_wiedemann::vissim_w74_tests::vissim_lane_change_is_opt_in`
- `mscf_model_wiedemann::vissim_w74_tests::vissim_lane_change_answer_comes_from_w74`: W74's threshold
  (`pos > 300 - speed*10`) flips `None` -> urgent-left between 199 and 201 m. A 14 m / +5 m/s rear gap is rejected by
  `decel_ok` (follower-blocked bit), 30 m is accepted, and dwelling gives no wish.
- `sumo_adapters` tests unchanged (7/7). `cargo test -p vissim_w74`: all pass.

Dense scenario (`opencode/dense_sweep/net`, seed 1, 900 s, step 0.1, debug `sumo.exe`), base vs `vissimW74LaneChange`:
both runs finish with 989 lane changes, 0 collisions, 0 teleports and identical statistics. The lanechange output is
identical apart from its header. An instrumented 300 s run showed the hook answering 3484 times. In 0 of those did
the direction differ from LC2013's, and in 37 W74 rejected the follower gap, but SUMO's `blocked` already blocked
those same changes. **So the decision is wired and runs, but on this scenario it does not change the outcome.** Both
models derive the direction from the same `bestLanes`, and SUMO's secure gap is stricter than W74's rear check.

## Still stubbed (`shortcut:` in `mscf_model_wiedemann.rs`)

- `reserve` (`FUN_180387760`) = speed * 10 s (LC2013 LOOK_FORWARD). It is 0 at standstill, so queued vehicles never get a W74 wish.
- `GapParams` other than `+0x320` are the test fixture. The front checks (`DoesFrontVehicleAllowLaneChange`, `FUN_1801ab1c0`,
  adjacent-front bound) pass, `link_220 = 0`, and the rear-reach check is skipped (`has_param3 = false`).
- Only LC2013 is hooked: SL2015 (sublane) and DK2008 are not. There is no `ongoing_target`, and no cooperative informing of the blocking follower.
- Priority (`evaluate_gap`): returns an infinite gap (never blocks).
- Conflict callbacks (`merging_*`, `crossing_state5_*`): return proceed / don't yield. No priority or conflict
  input is sent yet, so these are not reached. MSLink still decides junctions.
