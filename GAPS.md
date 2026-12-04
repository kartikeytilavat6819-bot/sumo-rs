# Remaining gaps

Last updated 2026-12-03 at `ed8e2f5f8`. This is the work list, ordered by measured value. Every item
points at evidence in `crates/vissim_w74/analysis/` or at the code it concerns. It is deliberately short:
things that are done are listed at the bottom so they are not re-opened.

## P0 — the largest known error is still in the code

`vissim_secure_gap` passes **speed** where VISSIM passes **z** into `approximate_gross_safety_distance`.

`crates/sumo_core/src/microsim/cfmodels/mscf_model_wiedemann.rs`:

```rust
fn vissim_secure_gap(&self, speed: f64) -> f64 {
    let sd = vissim_w74::approximate_gross_safety_distance(
        speed, 1.0, self.myType.get_length(), behavior, None, 1.0,
    );
    sd.max - self.myType.get_length()
}
```

Evidence: `simulation_build_mismatch.md` §4.5 and `version_diff_scope.md` §5 — the diff of the 2025 and
2027 builds found the W74 longitudinal maths identical, and named this caller as the largest longitudinal
error. It is a few lines, but it shifts every calibration number, so it needs its own before/after.

## P1 — read the attribute defaults

`NetworkAttrIF.dll` (2025) is decompiled: 17,153 functions in `D:\ptv-re\decomp\from_vm\NetworkAttrIF\`.
The attribute *names* are known — `SafetyDistanceGross`, `SafetyDistanceNet`, `StandstillDistance`,
`StandstillDistanceIsFix`, `StandstillSafetyDistance`, `LookAheadDistMin/Max`, `LookAheadDistanceOvertaking`,
`MaxAccelerationFunction` with its data points, `LaneChangeDistanceDistribution`,
`LaneChangeDurationDistribution`, `LaneChangeDistancePerLane`, `LaneChangeRule` — but **nobody has read a
single default value**. That is the cheapest way to turn four `UNPROVEN` guesses into measured facts.

## P2 — acceleration and deceleration are functions of speed

`MaxAccelerationFunction` / `MaxDecelerationFunction` carry data points in the attribute model. If the port
uses scalars, the error is systematic at every speed rather than a tuning difference. See `accel_fit_applied.md`
and `accel_stop_profile.md` for what has been measured so far.

## P3 — lane changing uses distributions, not fixed distances

The attribute model has `LaneChangeDistanceDistribution`, `LaneChangeDurationDistribution`,
`LaneChangeDistancePerLane`. The port is deterministic. This is consistent with
`lanechange_wiring_effect.md` (no measurable effect) and `lanechange_wiring_trace.md`.

## P4 — pedestrians are not at Viswalk parity

`p4_fix_results.md` (after the §4 steps 1–5 fix): sink removal and per-agent radius (0.264 m) are in, and
mean mode now uses the binary's iso/ear/contact-spring terms. Crossing density is 0.72–1.16 ped/m² vs
Viswalk 0.54–0.56 and FD max 1.28–2.55 vs ≤0.93; stuck went to 8/0/2 in plain mode but mean mode with the
2025 defaults jams (8–63 stuck, mean speed 0.60–0.71 vs 0.90–0.94 m/s). The elliptical fellow term does not
explain the density gap — the formula matches `ComputeForcesWithFellow`, so the remaining cause is upstream:
integrator (`0x18002bb90`), the `route_aim` driving-force shortcut, or ReactToN selection. Those are the
next steps; the 2025 decompile is `PedestrianModel2025` (800 functions).

## P5 — the arrival process

`trajectory_comparison.md`: SUMO entry headways sd **0.88 s** (mean 9.61) against VISSIM's **8.32 s** (mean
8.94). This caps trajectory matching at **63.5 %** regardless of car-following quality. See
`entry_headway_sd.md`.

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
Un-ignore it once the code-0 network/comfort-gap path is ported (or the test's state mapping changes).
