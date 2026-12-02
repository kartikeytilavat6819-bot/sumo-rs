# Rust RBC vs the VISSIM signals-on traces: parity attempt

Date: 2026-12-02. **Result: stopped at step 3. I changed no code.** The traces cannot settle RBC parity:
they record a different controller. Making `rbc_runtime.rs` match them would mean rewriting Proj1.VAP
inside the RBCController.dll port, not recovering an RBC rule.

## 1. Reproduction

I re-ran `%TEMP%\opencode\vap_vs_rbc\drive.py` unchanged against the 10:38 `vissim-engine.exe`, for seeds 1–3
and 3300 ticks. The RBC rows match `vap_vs_rbc_verdict.md` §3 exactly:

| seed | RBC all-8 per second | RBC tick mean | first divergence (tick, SG, VISSIM, RBC) |
|---|---|---|---|
| 1 | 0.206 | 0.751 | (1, 2, GREEN, RED) |
| 2 | 0.030 | 0.597 | (1, 2, GREEN, RED) |
| 3 | 0.236 | 0.764 | (1, 2, GREEN, RED) |

At t = 0.1 s, all three seeds show the same thing: VISSIM has 2+6 GREEN and every other SG RED. RBC has 4+8
GREEN, which is its "first called barrier" (4 and 8 have recall). The VAP now scores 1.000 all-8 per
second at lag 0. The staged `vap_runtime.rs` edit mentioned in the verdict §5 has landed.

## 2. Why no RBC rule can be read from these traces

`D:\PROJECT1VISSIM\Project1.inpx` has one controller, SC 1 `type="VAP"`, `progFile="#exe#vap216.dll"`,
`supplyFile1="#data#Proj1.VAP"`. The project has no `.rbc` file. So `sigon_seed{1,2,3}_sg.csv` show
Proj1.VAP running in `vap216.dll`. RBCController.dll never ran in them.

"The rule VISSIM applies that the Rust RBC does not" is therefore Proj1.VAP itself. The trace shows these
VAP-specific rules in every seed (scratch script `/tmp/rbcp/facts.py`, Git Bash):

| rule (Proj1.VAP source) | evidence in traces, seeds 1/2/3 |
|---|---|
| Initial stage from PUA, `Initialize_early_green` | 2+6 green at t = 0.1 s in all seeds |
| Paired termination: `IF (ext/max 2) AND (ext/max 6) THEN Sg_red(2); Sg_red(6)` | 2/6, 1/5, 3/7, 4/8 AMBER on the same tick: every occurrence (e.g. 5/5, 3/3, 4/4, 4/4 in seed 1) |
| Lagging lefts: after 2/6 → 1/5 if called, else 4/8; after 4/8 → 3/7 if called, else 2/6 | green order `4 8 3 2 1 4 8 3 2 1 …` |
| Shared `LPI` timer: 4 starts after `LPI = 4`, then 8 restarts the same timer | SG8 green exactly 40 ticks after SG4 green, 4/4 occurrences per seed |
| Max-out as `T_green(i) >= MAXGREEN[i]` (VAP array), gap as `Headway10 > MINGAP10`, 1/5 reads `MINGAP10[2]` | not separable without per-tick headways |

`rbc_runtime.rs` cannot express rows 2 and 4 with any `PhaseConfig`. Its rings terminate independently on
their own gap. `start_called_phases` starts every ring's phase on the same tick and has no per-phase start
delay. So retuning `project1_rbc_phases` would not reach parity either. That alone does not show that
RBCController.dll behaves differently from `rbc_runtime.rs`. These traces say nothing about
RBCController.dll.

Copying these rules into `rbc_runtime.rs` would reach parity only by turning it into a second copy of
`vap_runtime.rs`, which already matches. It would also contradict the file's purpose (a port of the
RBCController.dll step). For that reason I made no change and added no test. A test "derived from the
VISSIM trace" would test VAP behaviour under an RBC name.

## 3. Data that would settle RBC parity

Either of these is enough:

1. **A VISSIM RBC reference run.** In a scratch copy of Project1, switch SC 1 to the Ring Barrier
   Controller (RBCController.dll) with an `.rbc` file holding the Project1 phases: rings 1–4 / 5–8,
   barriers {1,2,5,6} / {3,4,7,8}, sequence, min green, passage, max green, yellow, red clearance,
   recall, and starting phases. Run seeds 1–3 for 0–330 s, `debug="false"`. Export the SG state changes
   and the detector log in the same `t,sc,sg,state` / `_det.csv` formats as `vissim_reference_runs.md`.
   Then feed `drive.py` with that `.rbc`'s values, not with `project1_rbc_phases`. This gives the
   ground truth the step rule must match, and the `.rbc` itself fixes the phase mapping. It also shows
   whether RBC locks paired phases, rests or cycles without calls, and which phase it starts on.
2. **The controller step from the decompile.** That means the function behind vtable +0x48 of the RBC
   controller object (called from `FUN_180014e30`), plus the `.rbc` reader that fills
   `FUN_1800164b0` / `FUN_180017680`'s fields. This is the `shortcut:` already noted at
   `rbc_runtime.rs:10`.

Until one of these exists, `vap_runtime.rs` stays the Project1 reference engine (verdict §5). RBC stays a
generic NEMA stand-in.
