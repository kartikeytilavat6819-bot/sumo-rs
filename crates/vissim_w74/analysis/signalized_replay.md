# Project1 signalised in SUMO with VISSIM's departures replayed

Date: 2026-12-02. This is a measurement only: no Rust edits, no edits to `build_scenario.py`.
It follows up `signalized_in_sumo.md` §5.

**Verdict: the target is missed.** With VISSIM's own departures replayed, all 8 SGs are equal in only
17–32 % of seconds (baseline 19–29 %). The VAP closed loop is still unproven tick for tick. Each
divergence follows a difference in detector input and none of them comes from the controller, but the
detector streams still differ. The demand differences are gone; the remaining causes are listed in §3.

## 1. Setup

- Scratch dir `%TEMP%\opencode\sig_replay\`. `sig.net.xml`, `add.xml`, `tls.xml`, `sumo.exe` and
  `run.py` are copied from `sig_in_sumo\`, and the original is untouched. No converter from brief 83
  existed (`replay_nosig\` is absent and there is none in `tools/vissim/`), so `replay.py` was written
  there instead.
- `replay.py` builds `replay_s{N}.rou.xml` from `vissim_ref\sigon_seed{N}_traj.csv` with one
  `<vehicle>` per (veh_no, entry_time), VISSIM type 300 skipped:
  - `depart` = entry_time, `departLane` = entry_lane − 1, all of type `vissimCar`.
  - Route: the `Project1.rou.xml` route of the entry link that contains the visited non-connector
    links as a subsequence. All 421 cars matched. Cars still upstream of their turn at 330 s take the
    first candidate.
  - `departSpeed`: the first-sample speed (traj speeds are mph). Cars that entered before 30.1 s have
    no entry sample (the traj starts at 30.1), so they get `des_speed` instead.
  - `speedFactor` = des_speed / 16.11 m/s, capped so that departSpeed ≤ desired speed.
  - `departPos` = the first-sample pos (traj pos is ft) for late entries, 0 for early ones. Without
    this, SUMO puts the front at 5.1 m.
  - PT buses `pt_1_0` and `pt_2_0` are kept as in the original routes, departing at 30.0 and 20.0 s.
- The run uses run.py's settings: `--step-length 0.1 --end 330.1 --seed N`. The loops are the same, but
  with `period="0.1"` (`add01.xml`) so that impulse times are visible. The SG comparison is run.py's
  code verbatim. Impulse matching is greedy nearest one-to-one within 10 s, using the SUMO interval end
  against the VISSIM `Impulse` tick.

## 2. Results (spec run: buses as original, loops at the `.inpx` pos)

| seed | first divergence (baseline) | all 8 equal (baseline) | per-tick mean (baseline) |
|---|---|---|---|
| 1 | 34.1 s, sg2/6 V RED / S GREEN (29.1) | **.167** (.194) | .663 (.673) |
| 2 | 31.3 s, sg4/8 V AMBER / S GREEN (29.8) | **.212** (.252) | .694 (.710) |
| 3 | 34.1 s, sg3/7 V RED / S GREEN, a 0.1 s lead, then in step until 68.6 s (34.1) | **.315** (.291) | .752 (.746) |

Median |SUMO − VISSIM| of matched impulses, in s (matched / VISSIM count / SUMO count):

| port | seed 1 | seed 2 | seed 3 |
|---|---|---|---|
| 11 | 5.90 (1/9/4) | 7.55 (4/12/7) | 1.40 (1/5/4) |
| 21 | 6.60 (8/27/18) | 5.30 (9/27/17) | 6.15 (12/25/25) |
| 31 | 2.30 (4/9/7) | 1.50 (1/5/4) | – (0/6/1) |
| 41 | 4.20 (10/24/19) | 6.60 (15/29/28) | 8.85 (12/35/20) |
| 51 | 1.75 (2/3/2) | 2.70 (1/4/2) | 0.55 (2/4/4) |
| 61 | 4.15 (6/23/15) | 4.45 (6/21/13) | 1.55 (10/27/19) |
| 71 | 1.55 (2/6/5) | 2.45 (2/3/3) | 2.60 (1/3/2) |
| 81 | 4.35 (6/27/16) | 5.95 (6/29/16) | 2.60 (8/21/12) |

In the first 30 s, each VISSIM hit has a SUMO twin, but the SUMO twin comes 0.3–2.3 s early. For
example, seed 1 ports 41/31/21/61: V 20.0/20.4/24.0/26.1 against S 19.0/18.8/22.1/23.8. These are
the cars that entered before 30.1 s, whose real entry speed is unknown. SUMO counts 20–45 % fewer
impulses on the busy through ports.

Diagnostic variants (same seeds; all 8 equal / per-tick mean):

| variant | seed 1 | seed 2 | seed 3 |
|---|---|---|---|
| loops moved by (lane length − signal-head pos) (`--shift`) | .324 / .738 | .218 / .691 | .539 / .858 |
| `--shift` + buses at VISSIM's type-300 entry times (link 5 / link 23: 18.6/48.6, 18.8/22.0, 21.6/32.5 s) | .339 / .759 | .218 / .691 | .452 / .816 |
| `insertionChecks="none"` (seed 1 only) | .124 / .631 | | |

## 3. First divergent decisions and their detector cause

1. **Seed 1, 34.1 s. VISSIM serves 3+7 and SUMO skips them to 2+6.** The cause is port 31 (SBL)
   presence. The VISSIM head on link 15 is at 22.0 m, so the first SBL car stops with its front at
   20.9 m and covers loop 31 (17.74–19.57 m). VISSIM shows `Presence`=1 from 21 to 35 s. SUMO's stop
   line is the lane end (29.95 m), so the same car (`v1_5.5`) stops at 28.95 m. Loop 31 is then empty
   from 20.0 s on, and the call is gone at the decision. The VISSIM heads sit 2.3–8.0 m upstream of
   SUMO's lane ends on all 8 approaches (15: 7.95 m, 16: 7.69 m). With the loops moved by that offset
   (`--shift`), SUMO also serves 3+7, and seed 1 is then only 0.1 s off until 65.9 s.
2. **Seed 2, 31.3 s. VISSIM gaps out 4+8 and SUMO extends them by 0.7 s.** The cause is a port 41
   (NBT) hit at VISSIM 27.9 s against SUMO 28.4 s. The earlier hits are 20.3/22.8 against
   20.9/24.8. These are early-entry cars with an approximated entry state.
3. **Seeds 1 (shift) and 3, 34.1 s.** SUMO starts 3+7 green one tick before VISSIM: VISSIM's all-red
   lasts 1.6 s and SUMO's 1.5 s. This is the same sub-tick jitter that the open-loop replay showed. It
   doesn't cascade.
4. **Then queue discharge dominates (seed 3 at 68.6 s, seed 1 shift at 65.9 s).** SUMO holds 2+6 green
   for 7.0 s or 1.2 s longer. During a green, the median headway between impulses on 21/41/61/81 is
   1.9–3.0 s in VISSIM and 3.8–5.1 s in SUMO (seeds 1–2). The queue clears slowly, so the green keeps
   extending. FCD, seed 1, 49.5 s: the leader `v5_12.5` accelerates at about 2.6 m/s². The second car
   in the queue, `v10_24.9`, starts at about 0.5 m/s² (0.4 → 2.2 m/s in 4 s). This is the W74
   follower start-up in the port.

## 4. What it means / next steps

- A demand-independent closed-loop match needs two more things: (a) the stop line at the VISSIM head
  position, either a lane end there or loops placed relative to it, and (b) SUMO queue discharge at
  VISSIM's ~2 s headway. (b) is a vehicle-model question for the W74 port, not a VAP question.
- The traj export starts at 30.1 s. Exporting from 0 s would also give the entry state of the first
  ~12 cars.
- The scratch outputs are in `sig_replay\`: `results_all.txt`, `s{N}{_sh,_vb_sh}_sg_compare.csv`,
  `det01_s{N}*.xml`, `diag\fcd_*.xml`.
