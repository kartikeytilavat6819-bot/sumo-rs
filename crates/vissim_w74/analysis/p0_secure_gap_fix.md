# P0 fix: `vissim_secure_gap` passes z = 0.5 instead of speed

## What changed
`MSCFModel_Wiedemann::vissim_secure_gap` (`crates/sumo_core/src/microsim/cfmodels/mscf_model_wiedemann.rs:663`)
called `vissim_w74::approximate_gross_safety_distance(speed, 1.0, len, behavior)`. VISSIM's signature is
`(z, v, len, type)`, so the speed went into the safety-factor slot. `simulation_build_mismatch.md` §4.5 has
the argument-order analysis and the example (72.5 m from the old call vs 15.1 m from the correct one, at
v = 13.9 m/s). The fix passes `0.5` as z and `speed` as v. The unit tests that pinned the old values
were updated to the z = 0.5 formula.

## Protocol
Same as calibration 4 (`project1_calibration4.md`): 10 SUMO seeds x {secure, fullmodel}, t = 30.1–330 s,
corrected frozen net and demand, compared against VISSIM nosig seeds 1–3. The only variable is the binary:
- OLD: `opencode\cal4\sumo.exe` (frozen), results `cal4\cal4_corr.json`
- NEW: `sumo-rs-target\debug\sumo.exe` (P0 fix built in, not rebuilt here), results `cal5_p0\cal4_corr.json`

The script copy (`cal5_p0\cal5_p0.py`) changes only `SUMO` and `OUT`. All 20 runs exited 0; no seed errored.

## Before / after
| Metric | OLD | NEW | Change |
|---|---|---|---|
| Mean link MAE, secure (mph) | 6.89 | 6.70 | -0.19 |
| Mean link MAE, FullModel (mph) | 6.70 | 6.71 | +0.01 |
| Pooled link MAE, secure / FullModel | 6.77 / 6.53 | 6.59 / 6.54 | -0.18 / +0.01 |
| Paired per-seed change, secure | | | mean -0.19, sd 0.20, 9 of 10 seeds improved (one 0.00), range -0.72 to 0.00 |
| Paired per-seed change, FullModel | | | mean +0.01, sd 0.02 |
| Network mean speed, secure (VISSIM 25.01) | 26.85 | 27.68 | +0.83 |
| Network mean speed, FullModel | 27.79 | 27.81 | +0.02 |
| Travel time mean / median, secure (VISSIM 34.1 / 28.6 s) | 31.2 / 23.4 | 30.3 / 23.2 | |
| Collisions, secure / FullModel | 57 / 62 | 61 / 62 | |
| Emergency braking, secure / FullModel | 132 / 143 | 122 / 149 | |
| Stop fraction, link 16, secure | 0.137 | 0.169 | |

## Per-link movers (MAE, mph)
Links that moved >= 1 mph:
- Secure, link 6: 9.35 -> 8.25 (-1.10). This is the only link in either model that moved by 1 mph or more.

Next largest, below the threshold:
- Secure, link 3: 8.73 -> 7.76 (-0.97). Only 2 of 30 pairs, so weak evidence.
- Secure, link 5: 5.64 -> 4.76 (-0.88).
- Secure, link 16: 8.98 -> 8.54 (-0.44).
- FullModel, link 16: 9.19 -> 9.39 (+0.20).

## Conclusion vs the 4.12 mph floor
- The VISSIM seed-vs-seed floor is 4.12 mph. The secure excess over it goes from 2.77 to 2.58 mph, which closes about 7% of the excess. The P0 fix does not close the gap.
- The gain is confined to the secure model. FullModel is unchanged. I did not check why FullModel is unaffected.
- The MAE gain is not a speed-calibration gain. Secure network mean speed moved further from VISSIM (bias +1.84 -> +2.67 mph). Collisions and the link-16 stop fraction also rose.
- Ten seeds, paired: the secure improvement is consistent (9 of 10 seeds) with a paired t of roughly -3.
