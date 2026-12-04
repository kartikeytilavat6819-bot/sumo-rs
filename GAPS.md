# Remaining gaps

Last updated 2026-12-03. This is the work list, ordered by measured value. Every item
points at evidence in `crates/vissim_w74/analysis/` or at the code it concerns. It is deliberately short:
things that are done are listed at the bottom so they are not re-opened.

## P0 — fixed

`vissim_secure_gap` now passes **z = 0.5** instead of speed into `approximate_gross_safety_distance`
(`mscf_model_wiedemann.rs:664-681`, commit `0f24b372a`). MAE 6.89 → 6.70; the pinning test
`vissim_secure_gap_value` covers it.

## P1 — attribute defaults: mostly recovered, per-category table blocked

`attr_defaults_values.md` now has: MaxAcceleration/MaxDeceleration point tables (PROVEN literals), LookAhead
min 0.0 (PROVEN) / max 250 m (LIKELY, ctor literal at `+0xa8`; the Max setter body is not in the decompile),
StandstillDistance 2.0 m (GUESS), `StandstillDistanceIsFix = false` (PROVEN), `LaneChangeRule = 1` (PROVEN,
enum member name undecoded), `LaneChangeDurationDistribution = null` (PROVEN).

**Blocked:** the per-category `CANMDefaults` numeric values are not in the decompile at all —
`CANMDefaultDrivingBehavior` stores only an enum (`+0x10`), and
`CANMDefaultsManagerBase::ReplaceANMDefaultDrivingBehavior` (`1806c1d90.c:22-36`) fills the container from an
external `std::vector` loaded outside these DLLs. Extracting per-category numbers needs that loader's data file,
which was not found. The generic ctor literals are what the port uses.

## P2 — acceleration and deceleration are functions of speed: tried, reverted

A speed-dependent `SpeedFunction` with the recovered table was implemented and measured
(`p2_accel_speed_functions.md`): pooled MAE 5.49 → 5.48 (no gain), accel bins still 3/5, and the stop-approach
brake-distance ratio regressed 1.73 → 2.14. Reverted by its own gate; only the doc remains.

Why it cannot move the numbers: at 15–20 m/s the SUMO accel p95 is capped by Wiedemann following, not by the max
accel limit (same finding as `accel_fit_applied.md`). Two follow-ups not tried: the per-category tables (blocked,
P1) and applying the table only on the `vissimW74FullModel` path instead of the native `v()` path.

## P3 — lane changing: closed, the default is deterministic

`SetLaneChangeRule` writes `+0xf8` and the ctor sets `1`; `SetLaneChangeDurationDistribution` writes `+0x3b0`
and the ctor sets null (`attr_defaults_values.md` wave 3). So a default VISSIM driving behaviour carries **no**
lane-change distribution — the port's deterministic behaviour matches the default, and
`LaneChangeDistanceDistribution` is a per-link map rather than a driving-behaviour default. Nothing to port
unless a scenario sets one.

## P4 — pedestrians: mechanism found, blocked on one host flag

`p4_fix_results.md` + `p4_integrator_potential.md` + `p4_density_forces.md` + `p4_density_d3_d4.md`. In: sink
removal, per-agent radius 0.264, the binary integrator (`x += v' dt + ½F dt²`, no speed clamp), a grid distance
potential replacing `route_aim`, body-contact floor, and two opt-in switches.

- **Default (plain) unchanged**: crossing density 1.25/1.55/1.07 vs Viswalk 0.55, stuck 0/15/0.
- **The mechanism that closes it is identified.** The port feeds the potential heading into the anisotropy weight
  `w`; the binary feeds `Agent+0xd0`, which is zero for a walker without a PT/waiting-area activity. With that
  direction zero (`MeanForce::zero_anisotropy_dir`, opt-in) the targets land on all three seeds: density
  0.573/0.577/0.535, FD max 0.849/0.887/0.800, stuck 0/0/0, NN p5 and the share of NN < 0.5 m match Viswalk.
- **Why it is not the default:** the walker's `AgentTemplate+0x10` bit 0 decides between straight heading and the
  potential, and that value is host-supplied — it is not in the decompile or the `.inpx`. Without it, shipping the
  zero-direction variant would be an assumption. Residual even then: NN median 0.91 vs 1.13 m and a small speed
  overshoot on seeds 1/42.
- Radius: `Agent+0x30` is host-supplied via `CreateAgentByPedestrianTypeNo` (no writer in the corpus); 0.528 m
  matches the NN median but jams the crowd (155–255 stuck), so 0.264 stays an assumption.

Next: trace `Agent+0x108` at runtime for one walker (or `AgentTemplate+0x10` bit 0 for the pedestrian types) —
that single bit decides whether plain mode should use straight heading or the potential, and it is the last
blocker on the density target.

## P5 — the arrival process and entry counts

`entry_headway_sd.md`: Poisson arrivals are in (pooled sd 0.88 → 9.71 s vs VISSIM 8.46). `p5_link10_insertion.md`
found the last entry-count issue: `build_scenario.py:438` truncated every input flow at 60 s (`end="60"`), which
the harnesses patched to 330 and so hid. Fixed to `end="330"`; link 10 now delivers 28.7 entries in the
30.1–330 s window against a 28.0 nominal, and insertion delay is negligible (mean 0.2 s). The residual is on the
VISSIM side: its link 10 carries 36.3, about 8 above its own input, which the .inpx does not explain.

## P6 — vehicle-type mix

VISSIM runs types 100/190/200/300 at 84/6/5/4 %. The scenario now emits the vClass mix; `demand_poisson_mix.md`
records the effect (MAE 6.89 → 5.40 s).

## Not solvable as posed

**`rbc_runtime.rs` parity.** Every Project1 network file configures the **VAP** controller
(`rbc_reference.md`); `rbc_controller_ptv.dll` is never loaded, so no VISSIM trace of it exists and there is
nothing to match. `Proj1 RBC.VAP` is a VAP *script* implementing ring-barrier logic — it runs correctly
through the VAP runtime (`rbc_vap_execution.md`: 3,300 steps, exit 0, 25.5 % of ticks different from
`Proj1.VAP`), and that is the validated way to offer RBC-style control. Validating the RBC port itself would
require authoring a new RBC configuration in VISSIM — a new experiment, not a recovery.

## Done — do not re-open

- **VAP control at 100 % parity** with VISSIM (`vap_verdict_rerun.md`): every seed, all 8 SGs, per tick, zero
  offset.
- Network geometry: the 3.28× scale error was a feet/metres bug and is fixed (`network_length_fix.md`).
- Lane movements: model, compiler to real `<connection>` entries, and proof that traffic obeys them
  (`lane_movements`, `lane_movement_validation.md`, `web/src/lib/laneMovements.ts`).
- Engine binary `vissim-engine` and the `/vap`, `/rbc`, `/pedestrians` HTTP routes, verified end to end.
- VAP and RBC selectable inside SUMO as `<tlLogic programID="vissimW74Vap">`.
- Project1 routing for links 12/21/22, PT buses, unregulated node 1 (`link7_yielding.md`: 19.65 → 6.74 mph).
- Platoon `gap_count` corrected to N−1 from the decompile (`platoon_gap_count.md`).

## Decompile status

Usable, from the **2025** binaries that actually run: `Network` 63,998 · `Simulation` 14,736 ·
`NetworkAttrIF` 17,153 · `VAnm` 4,718 · `vap216` 778 · `PedestrianModel` 800 (plus the older
`AttributeDataSource` 25,557, `COMSrv` 20,050, `NetXml` 10,298, `Utilities` 6,441, `Anm` 3,197,
`RBC2025` 2,639, `MathBase` 906).

**`SimulationEncrypted.dll` is a dead end.** It decompiled to 31,942 functions of ciphertext decoded as
instructions — `halt_baddata()`, `out(0xb6, in_AL)`, "bad instruction data". Not usable and not worth
retrying without runtime decryption.

## Known red test

`crates/vissim_w74/tests/slot13_fallback.rs` — `fallback_ratio_dense_mix`. It is committed but `#[ignore]`d,
because it measures a real gap. On a dense mix, slot-13 longitudinal calls take the fallback path:
**94.7 % before, 61.9 % now** (33,640 calls). The drop came from setting `speed_limit` to 250 m (`+0xa8`,
see `analysis/p2_slot13_fix.md`). Now `0(speed_limit<=p0 or p1<s5)=20830`, candidate `3=12380`, accel `4=430`.
The remaining 61.9 % is the floor for this fix: the code-0 network/comfort-gap path (`slot13.rs:129`) is not
ported, and it is taken whenever the follower is not faster than its leader (`p1 < s5`).

The test asserts the ratio should be below 0.40. It is not a broken expectation — it is the target for P2.
`p2_code0_port.md`, `p2_code0_port2.md` and `p2_code0_inputs.md` now establish the path on disassembly: codes 0/1
run the 2025 comfort-gap builder (`src/comfort_gap_2025.rs`), whose trailing value is the acceleration, fed by
`GetYFromDistributionAtX_in_mps` over the `.inpx` acceleration-function rows `{x, y, yMin, yMax}` and by
`CLink::GetNetParaGradientAtX`. Nothing is wired yet: the port lacks the per-vehicle state the builder reads
(type code, `+0x530`/`+0x6a0`/`+0x5d5`, the gradient-override pair, the other-vehicle and behaviour fields) and the
`N(0.5, 0.15)` draws for `+0x2a8`/`+0x2b0`/`+0x2b8`. Wiring the real tables and state is the remaining work;
the test stays `#[ignore]`d until then.
