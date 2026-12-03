# Link-5 entry-headway sd: why SUMO reads 6.67 s against VISSIM 9.22 s

Date: 2026-12-02. Measurement only. Nothing was committed, and nothing in `tools/vissim/` or the Rust was edited. Scripts are in
`%TEMP%\opencode\entry_hw\` (`hw.py`, `var.py`, `full.py`, `more.py`, `big.py`). They import the scoreboard's own helpers and reuse
its protocol (frozen `cal6w` net, exe and `after.rou.xml` with `end=330`, `-b 0 -e 330`, step 0.1, window 30.1-330 s, `poisson_seed`
and `pooled_mae`). Headway = gap between successive actual depart times (tripinfo `depart`) of `flow_5.*`. VISSIM = `entry_time` of
non-bus vehicles with `entry_link == 5`.

## 1. Poisson check, link 5, pooled gaps

| | seeds | gaps | mean [s] | sd [s] | CV | exp KS D (crit 5 %) | lag-1 | min [s] | entries/seed |
|---|---:|---:|---:|---:|---:|---|---:|---:|---:|
| VISSIM nosig | 3 | 94 | 9.12 | **9.22** | 1.01 | 0.123 (0.140), consistent with exponential | 0.011 | 1.20 | 32.3 |
| SUMO cal6 baseline | 10 | 372 | 7.49 | **6.67** | 0.89 | 0.137 (0.071), rejected | -0.028 | 1.10 | 38.2 |
| SUMO cal6 baseline | 40 | 1438 | 7.80 | 7.47 | 0.96 | 0.134 (0.036), rejected | -0.004 | 0.90 | 37.0 |

The configured rate is `period="exp(0.118333)"`, which is 426 veh/h with mean headway 8.45 s and 35.5 entries per 300 s.

## 2. Why the sd is low

Two separate causes, from the numbers above:

1. **The mean is short, and sd follows the mean.** SUMO's mean headway is 7.49 s against VISSIM's 9.12 s. Entries per seed are 38.2
   against 32.3. VISSIM's own 3-seed rate (388 veh/h) is below the configured 426 veh/h. The CV is near 1 in both sims, so
   sd ≈ mean. 6.67/9.22 = 0.72 is mostly 7.49/9.12 = 0.82, times CV 0.89/1.01 = 0.88.
2. **The baseline CV is below 1 (0.89, and 0.96 at 40 seeds).** The cause is `flow` insertion, not the `exp()` draw. With the same
   rate, explicitly timed `<vehicle>`s rounded to 0.1 s give CV 1.00 over 40 seeds (mean 8.63, sd 8.59; 10 seeds: 1.07). The
   `flow` version has depart delays on 52-56 % of vehicles (mean 0.21 s over 10 seeds, 0.47 s over 40, max 37 s) against 13-17 %
   for explicit departs (mean 0.15-0.20 s, max 3.6 s). Delayed vehicles are inserted late and bunch up behind each other. That
   removes long gaps and gives short ones, and it also lifts the entry count (37.0 against the nominal 35.5).
   The speed of the car in front is not the cause: `departSpeed=max` (v2) removed part of the delay (mean 0.12 s) and the sd did not move.

The 10-seed figure is also a low draw. The same protocol over 40 seeds gives sd 7.47 (ratio 0.81 to VISSIM, which would pass).
Seeds 1-10 land about 0.8 s under that.

## 3. Changes tested, one at a time (link-5 flow only; the other flows, vTypes and routes are unchanged)

Mean and sd are over link-5 headways. MAE and collisions are from the full scoreboard protocol (`poisson_seed`, `pooled_mae`).
"10 seeds" unless stated.

| # | change | entries/seed | mean [s] | sd [s] | sd/9.22 | MAE | collisions |
|---|---|---:|---:|---:|---:|---:|---:|
| 0 | baseline `flow` `exp(0.118333)`, `departSpeed=desired`, `departLane=best` | 38.2 | 7.49 | 6.67 | 0.72 | 5.49 | 0 |
| 1 | one `<vehicle>` per arrival, exp draws (Python RNG), depart rounded to 0.1 s, same rate | 35.1 | 8.46 | 9.02 | 0.98 | 6.11 | 0 |
| 2 | `departSpeed="max"` | 38.2 | 7.49 | 6.77 | 0.73 | - | - |
| 3 | `departPos="free"` | 38.2 | 7.53 | 5.97 | 0.65 | - | - (depart delay mean 2.2 s, max 24 s: worse) |
| 4 | `departLane="free"` | 38.2 | 7.49 | 6.67 | 0.72 | - | - (identical: link 5 has one lane) |
| 5 | `--sloppy-insert` | 38.2 | 7.49 | 6.67 | 0.72 | - | - (identical: no insertion is blocked by safety) |
| 6 | flow rate 426 → 388 veh/h (`exp(0.107778)`, VISSIM's own link-5 rate) | 33.8 | 8.52 | **7.59** | **0.82** | **5.43** | **0** |
| 7 | change 1 at 388 veh/h | 31.6 | 9.16 | 9.57 | 1.04 | 6.12 | 0 |

Checks on the same changes:

- Change 6 at 40 seeds: 33.5 entries/seed, mean 8.66, sd 8.08 (ratio 0.88).
- Change 1 with three other random draws: sd 7.21 / 7.42 / 8.19, MAE 5.97 / 6.11 / 6.15 (the first draw gave 9.02 and MAE 6.11).
  The explicit-depart sd therefore ranges from 7.2 to 9.0 with the stream. Only the MAE is stable: 5.97-6.15, always above 5.60.

## 4. Against the success rules

- **Entries per seed within 32.3 ± 6.7 (25.6-39.0):** the baseline's 38.2 is near the edge. Changes 1, 6 and 7 are well inside it.
- **Collisions 0:** all tested full runs have 0.
- **Pooled MAE ≤ 5.60:** change 6 passes (5.43). Changes 1 and 7 do not (6.1). A new random link-5 stream moves MAE by about 0.5, which is
  the arrival-noise effect `project1_demand.md` already describes. The baseline's 5.49 is therefore a favourable stream.
- **Headway sd within 25 % of 9.22 (6.92-11.53):** only change 6 passes together with the MAE rule (7.59). Changes 1 and 7 pass the sd rule but
  break the MAE rule.

**Result.** Change 6 is the only one that meets all three rules (sd 7.59, ratio 0.82, entries 33.8, collisions 0, MAE 5.43). It does so by
lowering the mean headway error, not by fixing the CV. It also moves the link-5 volume to VISSIM's observed 388 veh/h, which is a demand
choice and not a model fix. It is not applied here (the brief said not to commit; the builder was not edited either).

## 5. Blocking mechanism (what stays unfixed)

SUMO's `flow` insertion lowers the CV of link-5 arrivals from about 1.0 to 0.89-0.96, because vehicles delayed at insertion bunch together.
The only change that restores CV ≈ 1.0 is explicit per-vehicle departs, and it raises MAE to 6.0-6.2 (above 5.60) however it is drawn.
The sd target and the MAE target therefore conflict through the realised arrival stream. A 10-seed estimate of the sd also carries about 0.8 s of
seed noise (10 seeds: 6.67; 40 seeds: 7.47).

## Not done

- No builder or scoreboard edit, so the scoreboard row still reads FAIL at 0.72.
- The cause of the long insertion delays (up to 37 s) in `flow` mode on link 5 was not traced to a specific blocking vehicle.
- Links 10, 13 and 23 were not measured.
