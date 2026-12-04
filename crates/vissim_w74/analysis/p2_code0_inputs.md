# P2 code-0/1 inputs: table producer, field sources, measurement

Result: **the distribution tables and the trailing-init writer are identified and real. The vehicle fields are
only partly real. `Code01Inputs` is not wired, so codes 0/1 still return `Unsupported` and the dense-mix ratio
stays 0.619.** The test stays `#[ignore]`d. Reason in §4.

Binaries: `C:\Program Files\PTV Vision\PTV Vissim 2025\Exe\Simulation.dll` (Simulation2025 decompile,
`D:\ptv-re\decomp\Simulation2025\functions`) and `Network.dll` (`D:\ptv-re\decomp\Network\functions`).
Disassembly scratch: `C:\Users\karti\AppData\Local\Temp\opencode\p2f\`.

## 1. Who writes the distribution table `{x, f1, f2, f3}`

### 1a. Which vehicle-type slot holds which table (Simulation2025, getters)

| Vehicle-type slot | Getter (override in vehicle) | Class | Used by |
|---|---|---|---|
| `vtype+0x58` | `GetMaxAccelerationFunc` `0x1800eadd0` (`+0x9d0`) | `CMaxAccelerationFunction` | `dist2` (builder `0x1801947f0`) |
| `vtype+0x60` | `GetDesAccelerationFunc` `0x1800ead90` (`+0x9c0`) | `CDesAccelerationFunction` | `dist1` (builder) |
| `vtype+0x68` | `GetMaxDecelerationFunc` `0x1800eadf0` (`+0x9d8`) | `CMaxDecelerationFunction` | trailing init `0x180194c60` |
| `vtype+0x70` | `GetDesDecelerationFunc` `0x1800eadb0` (`+0x9c8`) | `CDesDecelerationFunction` | trailing init `0x180194c60` |

Each class derives from `CachedFunctionWithYRangeImpl` (the `CDesAccelerationFunction` constructor at
Network `0x180075950` sets its vtable and the embedded `CachedFunctionWithYRangeImpl` at `+0x60`).

### 1b. Data in the `.inpx` (verified on `tools/oracle/cases/.../vissim.inpx`)

- `<desAccelerationFunctions>/<desAccelerationFunction no="N">/<accelFuncDataPts>/<accelerationFunctionDataPoint x y yMin yMax>`.
  Same shape for `maxAccelerationFunction`, `desDecelerationFunction`, `maxDecelerationFunction`.
- `x` is km/h: the evaluator compares `3.6 * x_mps` against the table x.
- Vehicle types name their function with `desAccelFunc`, `maxAccelFunc`, `desDecelFunc`, `maxDecelFunc`
  (`<vehicleType ... desAccelFunc="6" maxAccelFunc="6" ...>`).

The port's `tools/vissim/build_scenario.py` already reads these elements (`func_mean`, lines ~139-141), but
keeps only the mean. It has the same data.

### 1c. The data-point layout (Network.dll)

- `CAccelerationFunctionDataPoint` ctor `0x18001f530`: four doubles at `+0x08, +0x10, +0x18, +0x20`.
- Validation `FUN_18001fd90`: requires `+0x18 <= +0x10 <= +0x20`, with `+0x18` the lower bound and `+0x20` the
  upper bound. So the layout is `{x @+0x08, y @+0x10, yMin @+0x18, yMax @+0x20}`.
- Cache copy: `CBoardingDelayFunction::InitializeCache` `0x18003bcd0` copies those same four doubles, in the
  same order, into a 0x20-byte element `{x, f1, f2, f3}` of the `CachedFunctionWithYRangeImpl` (the same cache
  template). That gives **`x = x`, `f1 = y` (nominal), `f2 = yMin`, `f3 = yMax`**.
- Consistency with the evaluator (`GetYFromDistributionAtX_in_mps`, port `y_from_distribution`): `p = 0` gives
  `f2 = yMin`, `p = 1` gives `f3 = yMax`, and `p = 0.5` gives the nominal `f1`. That is the quantile reading
  the port already uses.

**Confidence.** High for the `{x, y, yMin, yMax}` layout (the validator fixes it) and for the slot assignment.
Medium-high for the cache copy: I traced it on the boarding-delay analogue. The `CDesAccelerationFunction` /
`CMaxAccelerationFunction` cache fill itself was not decompiled (a 67k-file scan for the fill function did not
finish). The vehicle-type setter that copies `desAccelFunc` into `+0x58..+0x70` was not traced either; the
mapping rests on the getter offsets and the attribute names.

### 1d. Conversion, stated exactly

For a vehicle type `vt`, and `N` rows of `accelFuncDataPts` in the function `no = vt.desAccelFunc`:

```
dist1 = [ { x_kmh: r.x, f: [r.y, r.yMin, r.yMax] } for r in desAccelerationFunction[no].rows ]   // vt+0x60
dist2 = [ { x_kmh: r.x, f: [r.y, r.yMin, r.yMax] } for r in maxAccelerationFunction[vt.maxAccelFunc].rows ]  // vt+0x58
```

Same for `+0x68` (max decel) and `+0x70` (des decel), used only by the trailing init in §2. Rows are not
re-sorted. The producer relies on the `.inpx` order, as the C++ does.

## 2. Writer of the trailing init `+0x1e0` (new, Simulation2025)

`FUN_180194c60` (`0x180194c60`, 418 bytes) writes `+0x1e0` and `+0x1d0`. From the disassembly and decompile:

```
p   = 1.0 - (subject+0x2b8)
g   = (subject+0x240 != 0) ? subject+0x238 : CLink::GetNetParaGradientAtX(link, subject+0x10)
M   = Dist(vt+0x68 or +0x9d8, x = subject+0x128, p)           // max decel
D   = Dist(vt+0x70 or +0x9c8, x = subject+0x128, p)           // des decel
d5  = M - 10 * g            -> subject+0x1d0
d6  = min(D, -0.001)  ; trailing init = max(d6, d5)          -> subject+0x1e0
```

So `+0x1e0` is **computed from the tables, the speed, the gradient and `+0x2b8`**. It is not an external input. The port's
`Subject2025.trailing_init` (documented as an input in `p2_code0_port2.md` §5) should become a derived value
once the tables exist. Confidence: high for the formula and the offsets. Caveat: when this function runs
(insertion or each step) is not traced. The builder reads `+0x1e0` as an initial value, so the order matters.

## 3. Field to source table

Status key: **REAL** = source identified and the port can feed it; **PARTIAL** = source identified, but a piece
is missing; **NOT REAL** = no source traced, so it stays unpopulated.

| Field (2025) | Meaning / evidence | Source | Status |
|---|---|---|---|
| `vt+0x60` table (`dist1`) | `.inpx` desAccelerationFunction (§1) | `.inpx` (`build_scenario.py` reads means only) | **REAL**. Not plumbed to the engine. |
| `vt+0x58` table (`dist2`) | `.inpx` maxAccelerationFunction (§1) | same | **REAL**. Not plumbed. |
| `vt+0x68` / `+0x70` tables | `.inpx` max/desDecelerationFunction (§2) | same | **REAL**. Not plumbed. |
| `subject+0x128` `x` | speed (m/s). Insertion sets it to `param_7` (`FUN_180159d10`). Each step `FUN_180061680` writes `x = v`, `+0x130 = (v - v_prev)/ZS` | `SumoVehicle.speed` | **REAL** (speed). |
| `subject+0x130` | `(v - v_prev)/ZS` (acceleration-like). Insertion sets 0 | derived from the speed history | **REAL** if the previous speed is kept. Not kept by the port's `SumoVehicle`. |
| `subject+0x10` link position | Insertion sets it to `param_6`; `FUN_180061680` updates it | route coordinate? | **PARTIAL**. The port's `route_coord` may be a route position, not a link position. Not checked. |
| `subject+0x1e0` trailing init | computed, see §2 | tables + `x` + `g` + `+0x2b8` | **REAL once the tables exist**. Not an input. |
| `subject+0x2b8` | `N(0.5, 0.15)` truncated to [0, 1], drawn at insertion (`InitVehicleData`, `+0xc8` distribution) | constant distribution + vehicle RNG | **REAL** but needs the exact RNG chain (`FUN_180143ee0`, `InitVehicleData`). Not wired. |
| `subject+0x2a8` | same kind, `+0x88` distribution, [0, 1] | same | **REAL**, same caveat. Port's `field_2a8`. |
| `subject+0x2b0` (p-value, types 1, 3-6) | same kind, `+0xa8` distribution, **[0.1, 1]** | same | **REAL**, same caveat. Port's `p_2b0`. |
| `subject+0x238` / `+0x240` gradient override | `+0x240` written from `param+0x78`; `+0x238` from `*(this+0xf0)+0x44` | not traced | **NOT REAL** (semantics unresolved). |
| gradient (`GetNetParaGradientAtX`) | `.inpx` has `link@gradient` and `netPara@useGradFromZCoord` (and `point3D@zOffset`). Which branch (`N`) applies is not traced past the port's N == 1 | `.inpx` | **PARTIAL**. Port uses 0.0 (shortcut kept). |
| `subject+0x530` | cumulative value, `+= local_88[0]` in `FUN_18017b1e0` | not traced | **NOT REAL**. |
| `subject+0x6a0` | `= obj+0x270 + subject+0x530` (or a constant) in `FUN_18017b1e0` | `obj+0x270` not traced | **NOT REAL**. |
| `subject+0x5d5` flag | toggled by several writers (`= (c == 0)`) | not traced | **NOT REAL**. |
| `subject+0x8` type | vehicle class | not traced | **NOT REAL** (not traced, so unverified). |
| other vehicle `+0x8`, `+0x130`, `+0x250`, `+0x5d5` | map gate / key | not traced | **NOT REAL**. |
| behaviour `+0x250`, `+0x260`, `+0x298`, `IsRecoverySlowActive` | flag, recovery scale, map default | `.inpx` `drivingBehavior` (not traced) | **NOT REAL** (not traced). |
| `p0`, `p5`, `p6` | slot state `[0]`, `[5]`, `[6]` | `StepInputs.state` | **REAL** (already in the port). |
| `ZS` | time step (`pos - v*ZS`, `+0x130 = dv/ZS`) | `Slot13Inputs.zs` | **REAL** (dt). The port's `zs` input has this meaning. |

Earlier port notes that need correcting: `+0x1e0` is computed (§2), not an input. `+0x2b0` is a per-vehicle random
draw, not a fixed value.

## 4. Why nothing is wired

The task gate: populate `Code01Inputs` only from real fields. Required non-optional fields with no source:
`+0x530`, `+0x6a0`, `+0x5d5`, the gradient override (`+0x238/+0x240`), `subject+0x8`, the other-vehicle fields,
and the behaviour fields. Populating them would mean inventing or defaulting values. Defaults for these would
still count as invented, so codes 0/1 would stay `Unsupported` on almost every call. A partial wire would change
nothing measurable.

The real pieces (the tables, `x`, `p`, `ZS`, and the trailing init) are what the builder needs, but each needs
plumbing that is not in the port yet:
1. `.inpx` function triples through `build_scenario.py` into the engine (today it writes means only).
2. The per-vehicle `N(0.5, 0.15)` draws with the exact `CSimulationRNG` chain, for `+0x2a8`, `+0x2b0`, `+0x2b8`.
3. Making `Subject2025` / `Code01Inputs` fields `Option`, so a missing field is `None`, not `0.0`.

## 5. Measurement (no engine change this session)

- `cargo test -p vissim_w74 --test slot13_fallback -- --ignored --nocapture`:
  `calls=33640 fallback=20830 ratio=0.619`; per code `0=20830 1=0 2=0 3=12380 4=430`. The test then fails its
  `< 0.40` assertion, as expected while it is ignored.
- `python tools/vissim/fidelity_scoreboard.py`: pooled link MAE **5.49** (<= 5.8, PASS); collisions **0** (PASS);
  SCOREBOARD **5/8** (free-speed KS, accel p95 bins, entry-headway sd FAIL, as before). The script exits 1 because
  of those three failing checks, the same as the baseline.
- `cargo test -p vissim_w74`: all green (266 lib tests, 1 ignored).
- `cargo test -p sumo_core --lib`: 160 passed, 0 failed, 2 ignored.

No Rust code changed, so these match the baseline. **Un-ignored?** No. The ratio is 0.619, above the 0.40 gate,
and the inputs are not all real (§4).

## 6. Honest remaining list

- The `CDesAccelerationFunction` / `CMaxAccelerationFunction` cache fill is inferred from the boarding-delay
  analogue (§1c). Trace the real fill function before relying on it.
- The vehicle-type setter that maps `desAccelFunc` etc. into `+0x58..+0x70` is not traced.
- The RNG chain for `+0x2a8`, `+0x2b0`, `+0x2b8` (`FUN_180143ee0`, `InitVehicleData`, `CreateFromRNG` nesting) is
  not checked against the port's `rng.rs`. The constants are verified: mean 0.5, sd 0.15, bounds [0, 1] (and
  [0.1, 1] for `+0xa8`), from `Simulation.dll` `.rdata` at `0x180469d58`, `0x180469d18`, `0x180469d08`.
- `+0x530`, `+0x6a0`, `+0x5d5`, `+0x238/+0x240`, `subject+0x8`, and the other-vehicle and behaviour fields: not traced.
- The gradient branch (`N`) for this network, and whether `useGradFromZCoord="false"` makes the link `gradient`
  attribute the source.
- `subject+0x10` (link position) versus the port's `route_coord`: not checked.
- The writer order of `+0x1e0` (insertion or each step).
