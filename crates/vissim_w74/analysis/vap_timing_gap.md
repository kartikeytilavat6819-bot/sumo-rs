# VAP timing gap: VISSIM's extra 0.1 s

Date: 2026-12-02. Follows `vap_claim_audit.md`. That audit found that VISSIM sometimes takes 0.1 s longer than
the Rust VAP runtime, and Rust never does.

**Result:** one rule explains every affected tick, and the runs with no affected tick agree with it too. With the
rule in `vap_runtime.rs`, Rust matches VISSIM on 100 % of ticks in all five audit runs and in a new 3000 s idle run.

## 1. The rule

1. VISSIM's simulation clock (`SimSec`) is exact on every whole second. Between whole seconds it adds `0.1` each step:
   `S(n) = n/10` when `n % 10 == 0`, otherwise `S(n-1) + 0.1`.
   - Logged by COM every step over 1200 s: 12000 of 12000 values match this formula.
   - A plain accumulated clock matches only 19 of them.
2. The times VISSIM gives the VAP are **differences of `S`**, compared to the threshold as raw doubles:
   - `T_green(i)` and `T_red(i)` are measured from the start of the display.
   - In `Remaining_Intergreen(i)`, the part after the conflicting group's amber is measured from that group's
     **red start**: `IG − amber − (S(now) − S(red start))`, and green is allowed when this is ≤ 0.
   - When the difference lands 1 ulp short, for example 1.499999999999993 instead of 1.5, the transition happens
     one tick later.
3. Transitions that VISSIM runs itself are counted in whole ticks. This covers the 3.0 s and 3.5 s ambers, and VAP
   timers such as `LPI`.
   - If the amber used `S`, the 3.5 s ambers would run late in 19514 of 39000 start ticks.
   - The traces show every amber exact: 52 of 52 in the idle run, and all of them in the busy runs.

## 2. Evidence (step 1 of the task)

Sources:
- the audit's per-event re-anchored emulator (`vap_audit\gap\emu_g.csv`), for seeds 1–3;
- `ig3.txt`, covering every intergreen-end green in seeds 1–4 and 9;
- two new idle VISSIM runs made with the unchanged `det_sg_probe.py` on `net0`.

### Which transitions are late

Counts below are per signal group (a K2+K6 change counts twice), over seeds 1–4 and the 330 s idle run, from
`emu_g.csv`. The 3000 s idle run is added where stated.

| transition | late / total | detector state |
|---|---|---|
| green at intergreen end (`Remaining_Intergreen = 0`) | 34 / 130 | any. Also happens with no vehicles at all |
| min green (`T_green >= T_green_min`) | 2 / 50 (both idle, 66.2 s) | none |
| max-out (`T_green >= MAXGREEN`) | 0 / 36; 1 of 51 events in the 3000 s idle run | none |
| gap-out (`Headway10 > 30`) | 0 / 58 | n/a: not a timer, so the rule does not apply |
| `LPI` VAP timer | 2 / 48. Both are the idle 303.4 s intergreen 2→4 that the LPI waits for; the pure 4 s K4→K8 timer: 0 / 52 events in 3000 s | none |

- **By SG pair.** The pair matters only through the red-clearance length. K7→K2 and K7→K6 have a 3.0 s clearance
  and were never late (0/28). Pairs with a 1.5 s or 2.5 s clearance were late in 23–64 % of cases.
- **Drift before the fix.** Every late tick adds 1 tick to the offset. In idle the offset never re-locks:
  - −2 ticks by 66 s, −4 by 307.5 s (audit);
  - −9 by 1120 s in the 3000 s run, then flat. Above 1120 s no threshold lands 1 ulp short on this cycle.
- **Not random.**
  - Re-running idle seed 1 gave a byte-identical trace, and so did idle seed 7.
  - The two seed-1 busy traces (`sigon_seed1_sg.csv`, `_sg2.csv`) are identical.

### All 9 late ticks of the 3000 s idle run

| due tick | transition | anchor (display start) | `S(now) − S(anchor)` | threshold |
|---|---|---|---|---|
| 58.1 s | IG 4/8→2/6 | red 56.6 s | 1.499999999999993 | 1.5 |
| 66.2 s | min green 2/6 | green 58.2 s | 7.999999999999986 | 8 |
| 290.3 s | IG 4/8→2/6 | red 288.8 s | 1.4999999999998863 | 1.5 |
| 303.4 s | IG 2/6→4 (then 4 s LPI) | red 301.9 s | 1.4999999999998863 | 1.5 |
| 1039.5 s | max green 8 | green 1007.5 s | 31.99999999999943 | 32 |
| 1044.6 s | IG 4/8→2/6 | red 1043.1 s | 1.4999999999995453 | 1.5 |
| 1057.7 s | IG 2/6→4 | red 1056.2 s | 1.4999999999995453 | 1.5 |
| 1102.8 s | IG 4/8→2/6 | red 1101.3 s | 1.4999999999995453 | 1.5 |
| 1115.9 s | IG 2/6→4 | red 1114.4 s | 1.4999999999995453 | 1.5 |

## 3. Hypotheses tested (step 2)

| hypothesis | result |
|---|---|
| Timers on the accumulated float clock (the clock `GapTm` reports), measured from amber start; `>=`, `>`, ×10 truncation, remaining ≤ 0; anchor ±1 tick | best fit explains 3 of 19 late events. Identical clock errors give late in one case and on time in another (seed 1 tick 291 vs seed 4 tick 299) |
| float32 time stamps or a float32-accumulated clock | ≥ 16 of 64 cases wrong |
| The controller skips a pass when a quantised clock repeats | fails. Late ticks are specific to the transition type: max-outs at the same ticks are on time |
| A per-tick clock predicate on `S(n)` alone | 1 of 9 late ticks |
| Detector state | refuted: late ticks happen in idle with no detector ever occupied |
| **`S` difference, intergreen measured from red start** | **every case: 9/9 late and 197/197 on time in the 3000 s idle run; 86/86 intergreen ends in busy seeds 1–4 (30 late, 56 on time)** |

## 4. Fix (step 3)

Changes in `vap_runtime.rs`:
- `Controller::clock` builds `S` and `Controller::elapsed` takes differences of it.
- `t_green`, `t_red`, `t_free` and `t_stop` now return `elapsed(...)`.
- `remaining_intergreen` now works in f64 seconds. For a closed group it subtracts the time before the current
  display (the amber) in whole ticks, then the SimSec time since the red start.
- Amber, red-amber, min-red/min-green enforcement, VAP timers and interstages are unchanged and still count ticks.
  There is no evidence that any of them uses `S`.
- `shortcut:` `clock` assumes simulation resolution = `VAP_Frequency`, which holds for Project1 (10).
  Pass the sim resolution in if they ever differ.

Tests:
- New unit test `idle_proj1_matches_vissim_trace`. It replays Proj1 with empty detectors for 3300 ticks and asserts
  all 49 K2/K4/K8 display changes of VISSIM's idle trace. Before the fix the first one fails at 58.1 s.
- `tests/signalized_project1.rs` uses synthetic timings (amber 3 s, min green 5 s), not a VISSIM trace. Its second
  2→4 clearance reads 65.1 − 63.1 = 1.999999999999993 s, so K4, K8 and the next 2/6 now start 1 tick later
  (692, 732 and 1102 instead of 691, 731 and 1101).
  - An independent Python model of the rule gives the same ticks.
  - The expectations were updated with that derivation in the comments. No assertion was removed.
- `cargo test -p vissim_w74`: all pass.

The worktree also keeps an earlier, separate change from this task (not part of the rule): `Headway`/`Headway10`
round the gap to 1/100 s.
- Seed 2 has gaps of 3.001 s and 3.002 s that do not gap out in VISSIM; 3.013 s does.
- Truncation fits these 3 ticks equally well.
- Without that change, seed 2 scores 99.48 % (first miss at tick 672, a gap-out).

## 5. Before/after (step 4)

Method: `vap_audit\gap\audit_new.py`, the audit's `audit.py` pointed at this build. Per tick, all 8 SGs, 3300 ticks per
run. "Busy" and "idle" are the audit's split of ticks with and without detector activity.

| run | before (HEAD), all ticks | busy | idle | rule only | after (rule + headway) | events off |
|---|---|---|---|---|---|---|
| seed 1 | 99.55 % | 99.52 % | 100 % | 100 % | **100 %** | 26 → 0 |
| seed 2 | 99.36 % | 99.34 % | 100 % | 99.48 % | **100 %** | 38 → 0 |
| seed 3 | 99.18 % | 99.15 % | 100 % | 100 % | **100 %** | 40 → 0 |
| seed 4 (held out) | 99.18 % | 99.14 % | 100 % | 100 % | **100 %** | 42 → 0 |
| idle 330 s (seed 9) | 97.82 % | – | 97.82 % | 100 % | **100 %** | 56 → 0 |
| idle 3000 s (new, never used for fitting the rule) | 91.59 % | – | 91.59 % | 100 % | **100 %** (626/626 changes) | 9 late ticks → 0 |

After the fix, every event in every run is paired, in order, at offset 0.

## 6. Limits

- One controller (Project1 SC 1) and one VAP program. The rule is shown for `T_green` and for intergreens that end
  after a conflicting group's amber. `T_red`, `T_free` and `T_stop` use the same code path, but no trace tests them.
- Stage and interstage durations (`Stage_duration`, interstage seconds) still count ticks. Project1 does not use them.
- The audit is still open loop: vehicles never react to Rust's displays (see `vap_claim_audit.md` §4).

## Reproduce

All scripts are in `%TEMP%\opencode\`.
- `vap_gap2\clockprobe.py`: logs `SimSec` each step.
- `vap_gap2\sgprobe.py`: idle SG trace, 3000 s.
- `vap_gap2\brute.py`, `brute_s.py`, `ig.py`, `busy.py`: the hypothesis tests.
- `vap_gap2\long_idle.py <exe>`: runs the engine on the 3000 s idle trace.
- `vap_audit\gap\audit_new.py <ref> <out> <seeds…>`: the audit comparison. Logs are `gap\before*.log`,
  `gap\clk*.log` (rule only) and `gap\after*.log`.
