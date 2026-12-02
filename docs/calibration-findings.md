# Project1 calibration findings: before and after the W74 fixes

Sources: `crates/vissim_w74/analysis/project1_calibration2.md` (pre-fix) and
`project1_calibration3.md` (post-fix, binary at `f512d6a56`, which includes `0ad4fdcce`).
Reference: one VISSIM run, `vissim_ref_60_nosig.csv` (60 s, signals off, 17 vehicles).
Metric: the absolute difference between SUMO and VISSIM link-mean speed (mph) at each 0.1 s step where
both have a vehicle on the link. MAE is computed per link, then averaged over links. Demand is `flow`,
over 10 seeds.

## What the fix commit changed

`0ad4fdcce` made two changes:

- **W74 dispatch:** It added only unit tests to `mscf_model_wiedemann.rs`. They show that `w74ax`,
  `w74bxAdd` and `w74bxMult` reach `get_secure_gap` through the vtable (53 → 56/57/63 m). The tests
  confirm that dispatch was already working. Simulation behaviour did not change.
- **FullModel `gap_guard`:** It is added in `full_model.rs`. It caps the acceleration so that the
  one-step predicted net gap stays ≥ 0. The guard is skipped when no gap is supplied (`state[6] ≤ 0`).

Net effect on Project1: the secure-gap results are bit-identical to calibration 2. In the FullModel
default case, mean link MAE stays at 8.90. Network mean speed drops from 22.23 to 22.04 mph, and
emergency brakes rise from 14 to 17.

## Collisions

| | cal 2 (pre) | cal 3 (post) |
|---|---|---|
| secure-gap, all runs | 0 | 0 (1170 runs) |
| FullModel default | 2 in 2/10 | 2 in 2/10 (same two events) |
| FullModel `security=1` | 4 in 2/10 | 11 in 3/10 |
| FullModel vType variants with no collisions | – | 0 of 81 |

The `gap_guard` did not remove the target collisions on lane `19_0`: gap −0.54 m at t=35.2 (seed 1)
and −0.46 m at t=46.0 (seed 4). Over all FullModel runs, collisions happened on these lanes:
`6_0` 209, `19_0` 201, `17_0` 48, `:5_0_0` 41.

The binding speed probably comes from a path the guard never sees: `pred = null`, `stop_speed`,
the junction approach, or a gap definition that differs from the colliding gap. None is traced yet.

## Per-link MAE, before → after (mph)

Before = the calibration-2 pick (secure, `security=1 accel=3.5`). After = the calibration-3 pick
(secure, `security=0 accel=3.5`). FullModel default barely moves (≤0.15 per link), so it is not
listed.

| Link | VISSIM | before | after | | Link | VISSIM | before | after |
|---:|---:|---:|---:|---|---:|---:|---:|---:|
| 4 | 23.2 | 10.53 | 10.45 | | 13 | 32.5 | 4.47 | 5.77 |
| 5 | 24.9 | 6.97 | 6.88 | | 14 | 29.0 | 3.30 | 3.33 |
| 6 | 33.2 | 12.18 | 10.43 | | 15 | 29.6 | 30.71 | 30.71 |
| 7 | 10.7 | 20.99 | 21.40 | | 16 | 24.7 | 21.88 | 21.96 |
| 8 | 32.6 | 7.26 | 6.44 | | 17 | 22.5 | 10.35 | 9.71 |
| 9 | 33.3 | 5.99 | 5.84 | | 18 | 31.3 | 4.46 | 2.99 |
| 10 | 33.1 | 9.28 | 8.64 | | 23 | 29.6 | 6.23 | 6.25 |
| 11 | 33.1 | 3.64 | 3.65 | | **mean** | | **9.06** | **8.91** |

The improvement comes from a different vType, not from the fix. Default secure-gap scores 9.50 both
before and after. Links 2, 3, 12, 21 and 22 never overlap.

## Which parameters matter

The table compares mean link MAE for secure-gap, from the default (9.50 ± 1.17) to each setting.

| Parameter | Effect |
|---|---|
| `accel=3.5` | Helps: 9.24 |
| `security=0` with `accel=3.5` | Best: 8.91, with 0 collisions and 0 emergency brakes |
| `security=1` | Hurts: 9.76 in secure-gap. It also multiplies FullModel collisions. |
| `speedFactor=0.9` | Hurts: 10.66 |
| `speedFactor=1.0` | No effect: same as the default |
| `estimation` | No effect at `accel=3.5` |
| `w74ax`, `w74bxAdd`, `w74bxMult` | Inert, including at extreme values. `get_secure_gap` only drives lane changing and insertion, which never binds on this sparse, mostly single-lane network. |
| FullModel vs secure | −0.34 mph. This is within the noise, and FullModel collides. |

All of these gains are smaller than the seed sd (about 1 mph).

## Still unproven versus VISSIM

- **The reference is tiny:** one 60 s VISSIM run, 17 vehicles, signals off. SUMO inserts about
  27. VISSIM's `No` column is not a stable vehicle ID, so vehicles cannot be matched.
- **The metric is coarse:** link-mean speeds only, with no headways, gaps or queue lengths.
- **The tuning gain is not proven:** the best gain (−0.59 mph) is within one seed sd.
- **The W74 gap params are untested in simulation.** Only unit tests cover them, so nothing shows
  their effect resembles VISSIM.
- **FullModel is not VISSIM-like** while it produces negative gaps.
- **The largest errors are structural, not car-following:** link 7 yielding (MAE about 21 mph),
  link 15/16 queueing, and missing routes on links 12/21/22.

## What to try next

1. Trace one `19_0` FullModel collision (seed 1, t≈35 s) step by step. Find which speed path skips
   `gap_guard`, then apply the cap at that path or in the final speed.
2. Build a dense, multi-lane test where `get_secure_gap` binds. Then sweep the W74 params there.
3. Fix the structural errors before any more vType tuning:
   - link 7 priority/yielding
   - link 15/16 queueing
   - route reconstruction for links 12/21/22
4. Get a longer VISSIM reference with stable vehicle IDs, a signals-on variant, and several VISSIM
   seeds. Add headway and trajectory metrics.
5. Until then, use secure-gap with `security=0 accel=3.5`. Treat it as "not worse" than the
   default, not as calibrated.
