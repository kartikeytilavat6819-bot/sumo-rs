# Project1 signalized comparison

Date: 2026-12-01. Controller: `D:\PROJECT1VISSIM\Proj1.VAP` (`actuated_8_3inc`, VAP_Frequency 10),
`8_phases_2_puafile (1).pua`, signal controller 1 of `Project1.inpx` (type VAP, `vap216.dll`).

## Headline

**There is no VISSIM signalized reference.** I didn't compare signal states between VISSIM and the
Rust engine, because there's nothing on the VISSIM side to compare with. What this report checks
is the controller logic. It runs `tools/vissim/run_signalized.py`, which ports the Rust `vap.rs`,
`vap_runtime.rs`, `rbc_runtime.rs` and `signal_engine.rs` to Python. The run uses the real
Project1 VAP, PUA and `.inpx` files. Its self-test replays the Rust unit tests and passes
27/27. With approaches empty, the VAP engine runs a fixed **58.0 s cycle**. The 2+6 throughs get
8 s and the 4+8 throughs get 36/32 s. The VAP left turns 1/3/5/7 only get green when a vehicle is
on the detector at the exact tick a barrier ends. The RBC engine on the same data rests 4+8 in
green for the whole hour. Under demand it serves leading lefts on a 71–73 s cycle. So the two Rust
engines give different results for the same intersection.

## 1. Inputs found

| Item | Location | State |
|---|---|---|
| VAP logic | `D:\PROJECT1VISSIM\Proj1.VAP` (identical copy `Proj1.txt`) | parsed OK |
| PUA (signal groups, intergreen, stages) | `D:\PROJECT1VISSIM\8_phases_2_puafile (1).pua` | parsed OK |
| SG timings (amber, min green) | `Project1.inpx`, `<signalController no="1">` | read by the runner |
| VISSIM signal-state output | `Project1.results\*.db` (1084 files) | **only a `SIMULATIONRUN` table, no signal-change or SC-detail records** |
| VISSIM VAP runs | `Project1_vap216_*.err` | **1072 of ~1075 runs stopped with `General Error! Function: VAPTOVVP.Init_VAPtoVVP Reason: DdeConnect` → "Run time errors in the VAP program prevent the continuation of the simulation!"** |
| SUMO network | `%TEMP%\opencode\project1_sumo\Project1.net.xml` | **0 `<tlLogic>`; junctions are `priority`/`dead_end`.** The SUMO side is unsignalized |
| Existing oracle | `vissim_ref_60_nosig.csv` | signals off by design (`tools/vissim/README.md`: the VAP controller crashes under headless COM) |

Every VAP log also has the compile warning `constant <CALLDELAY> ... is never used`. `CALLDELAY`
has no effect: neither call subroutine delays calls.

**Conclusion: the VISSIM side is unavailable.** No VISSIM signal timeline exists, and the SUMO
network has no signals to compare. Everything below comes from the Rust logic (through its Python
port) running against the Project1 files.

## 2. Runs

All runs: 3600 s, 0.1 s ticks, `--changes-only`. CSVs are in `%TEMP%\sig26\` and are not part of
the repo.

```
python tools/vissim/run_signalized.py --self-test                     # 27/27 match Rust unit tests
python tools/vissim/run_signalized.py --engine vap --out vap_empty.csv
python tools/vissim/run_signalized.py --engine vap --demand periodic:11=20,21=3,31=20,41=4,51=20,61=3,71=20,81=4 --out vap_all.csv
python tools/vissim/run_signalized.py --engine vap --occupancy 2.5  --demand periodic:11=6,21=3,31=6,41=4,51=6,61=3,71=6,81=4 --out vap_heavyleft.csv
python tools/vissim/run_signalized.py --engine vap --occupancy 5.95 --demand (same as heavyleft) --out vap_queuedleft.csv
python tools/vissim/run_signalized.py --engine rbc --out rbc_empty.csv
python tools/vissim/run_signalized.py --engine rbc --demand (same as vap_all) --out rbc_all.csv
```

`periodic:P=h` means one vehicle every `h` s on detector port `P`. Each vehicle sits on the
detector for `--occupancy` s (default 0.5). Empty ports report a 10 s headway. This demand is
synthetic. It isn't the Project1 volumes, and it doesn't model queues.

| Run | Cycle (2+6 onset to onset) | Green (s) per SG: 1 / 2 / 3 / 4 / 5 / 6 / 7 / 8 | Left phases served |
|---|---|---|---|
| VAP empty | **58.0** (all 61 cycles) | – / 8 / – / 36 / – / 8 / – / 32 | never |
| VAP all approaches | **56.0** (all) | – / 26 / – / 16 / – / 26 / – / 12 | never (0 of 64 cycles) |
| VAP heavy left (2.5 s occ.) | 76 / 92 | 8 / 26 / 10 / 36 / 8 / 26 / 10 / 32 | 1+5: 1 of 43, 3+7: 21 of 43 |
| VAP queued left (~continuous occ.) | 92 / 106 | 8 / 26 / 10 / 36 / 8 / 26 / 10 / 32 | 1+5: 18 of 37, 3+7: 36 of 36 |
| RBC empty | none (4+8 green 0–3600 s) | – / – / – / 3600 / – / – / – / 3600 | never |
| RBC all approaches | 71–73 (median 72) | 6 / 26 / 6 / 11 / 6 / 26 / 6 / 11 | every cycle |

Check of the 58 s empty cycle against the trace:
8 (2+6 min green, gaps out) + 3.5 amber + 5.5 all-red (1.5 intergreen remainder + 4 s `LPI` timer)
+ 36 (sg4; sg8 starts 4 s later and maxes out at 32) + 3.5 amber + 1.5 all-red = 58.0 s.

## 3. Timing parameters used

| Parameter | Value | Source |
|---|---|---|
| Amber, lefts 1/3/5/7 | 3.0 s | `.inpx` `amber` |
| Amber, throughs 2/4/6/8 | 3.5 s | `.inpx` `amber` |
| Min green, lefts / throughs | 6 s / 8 s | `.inpx` `minGreen` |
| Max green 1..8 | 8, 26, 10, 32, 8, 26, 10, 32 s | VAP `MAXGREEN[]` (counted from green start, `T_green`) |
| Passage / gap | 3.0 s all phases | VAP `MINGAP10[]` = 30 (tenths) |
| Recall | 4 and 8 only (locking call) | VAP `RECALL[]`; 2 and 6 have **no** recall, despite the comment that "even phases must have recall" |
| Intergreen (amber + red clearance) | 5–6 s for conflicting pairs, as integers | PUA `$IGM` |
| Red clearance (intergreen − amber) | throughs: 1.5 s (IG 5) or 2.5 s (IG 6); lefts: 2.0 s (IG 5) or 3.0 s (IG 6) | derived; all-red gaps seen: 1.5, 2.5, 3.0 s |
| Extra all-red before 4 (and stagger of 8) | 4.0 s | VAP `Imminent_to_extLPI`, `Start(LPI)` … `IF LPI=4` |
| Starting stages | 2 + 6 | PUA `$STARTING_STAGE` |
| Red-amber, min red | 0 | `.inpx` |

Approach speed: SUMO through lanes have `speed="16.11"` m/s (about 36 mph, a 35 mph posting is
assumed). Turn connectors are 6–11 m/s.

### Stage sequence (VAP)

`2+6 → [1+5 if has_call[1] or has_call[5]] → 4 (+8 four seconds later) → [3+7 if has_call[3] or has_call[7]] → 2+6`

- The lefts **lag** within each barrier, and each pair is switched as one stage (1 with 5, 3 with 7).
  The rings never run independently.
- A pair ends only when **both** of its phases have gapped out or maxed out. Partners therefore end
  together, and sg4 always gets the 4 s that sg8 started late (36 vs 32 s).
- Both phases of a barrier pair max out even when no other phase is calling. In
  `T_green(i) >= MAXGREEN[i]`, a max-out doesn't require a conflicting call, so the VAP cycles
  at 58 s on an empty network.

### Stage sequence (RBC mapping of the same data)

`1+5 → 2+6 → || → 3+7 → 4+8 → ||` is standard NEMA dual ring with **leading** lefts. Each ring
advances on its own inside a barrier. With no conflicting call, the active phases rest in green.

## 4. Comparison with MUTCD / ITE / FHWA defaults

The reference values below are quoted from memory of the published documents (MUTCD 2009 §4D.26,
the ITE kinematic change-interval equation, and the FHWA Signal Timing Manual 2nd ed. / NCHRP 812).
I didn't re-check them against the documents for this report.

| Item | Reference | Project1 | Assessment |
|---|---|---|---|
| Yellow change | MUTCD: 3–6 s. ITE: Y = t + v/(2a + 2Gg), t = 1 s, a = 10 ft/s² | Throughs 3.5 s. Lefts 3.0 s | At 35 mph (51.3 ft/s, level) ITE gives 1 + 51.3/20 = **3.57 s**, so through amber is about 0.1 s short. At 36 mph (16.11 m/s) it's 3.64 s. For lefts at about 20 mph ITE gives 2.5 s, so the 3.0 s MUTCD floor applies and is met. |
| Red clearance | MUTCD: ≤ 6 s. ITE: R = (W + L)/v | 1.5–3.0 s | Within the MUTCD limit. Whether 1.5 s clears the intersection depends on its width, which is **unknown**. At 16.11 m/s, 1.5 s covers W + L ≈ 24 m (79 ft). |
| Min green, through | STM: about 7–15 s on an arterial, longer when pedestrians are timed with the phase | 8 s | At the bottom of the range. No pedestrian signal groups exist. If pedestrians cross with 2/4/6/8, 8 s can't hold a 7 s walk plus flashing don't-walk. |
| Min green, protected left | STM: about 2–5 s, often 4–7 s in practice | 6 s (`.inpx`). VAP serves lefts for 8–10 s | Fine. In every run where they got green, the lefts ran to max green (8 or 10 s). I didn't check the reason (headway input vs. gap test). |
| Passage time | STM: about 2–4 s for stop-bar presence detection | 3.0 s | Typical. |
| Max green | STM: about 30–60 s for an arterial through, 15–30 s for a left | 26 s (2/6), 32 s (4/8), 8–10 s (lefts) | Short side, which keeps cycles at 56–106 s. Left max greens of 8/10 s are low for a heavy left. |
| Recall | Usually on the major through | 4/8 recalled, 2/6 not | 4/8 (NBT/SBT, the Washington St throughs) are recalled. 2/6 (EBT/WBT) are not. This works because the switching logic always goes back to 2+6. |
| Leading pedestrian interval | 3–7 s LPI shown on a pedestrian head | 4 s `LPI` timer | Without a pedestrian signal group, this 4 s is just extra all-red before 4 and a late start for 8. |

## 5. Where the Rust VAP/RBC implementation diverges

### Rust VAP runtime vs real VISSIM (`vap216.dll`)

**Unverified.** No VISSIM trace exists. These are the known spots where the Rust code makes an
assumption that a trace would test (each is marked `shortcut:` in the source):

1. **Timer accumulation** (`vap.rs:1281`). Timers count ticks. VISSIM's internal behaviour isn't
   documented. This matters here because `IF LPI = 4` is an exact equality test.
2. **Initial state** (`vap_runtime.rs:560`). All displays start their timers at t = 0, so the first
   intergreen or min-red counts from 0. Only the first cycle is affected: the first 2+6 green runs
   0.1–8 s.
3. **`Occupancy()` on the tick where one vehicle leaves and the next arrives.** The Rust code reads
   the detector input exactly as given. In VAP, `NONLocking_call` samples presence once per tick,
   and the barrier-end branch reads `has_call` once. A single unoccupied tick at that moment
   therefore skips the left pair for the whole cycle. That's why 1+5 is served in only 18 of 37
   cycles even with near-continuous presence. Whether VISSIM shows this edge effect is
   **unverified**. The skipping itself is in the VAP logic, not in the Rust code.
4. **Unsupported VAP functions** (`vap_runtime.rs:541`), such as PT telegrams, cycle time and
   frames, return an error. Proj1.VAP doesn't use any of them.
5. **Flashing/off displays** switch directly (`vap_runtime.rs:219`). They aren't used in Project1.

### Rust RBC runtime vs the same intersection

The RBC step logic itself is **not decompiled**. `rbc_runtime.rs:10` says its timing rules are
"standard NEMA actuated ring-barrier logic … not decompiled". The colour-code mapping is marked
UNPROVEN (`rbc_runtime.rs:45`). The `project1_rbc_phases` mapping in the runner adds these
differences from the VAP behaviour:

| Aspect | VAP (Proj1.VAP) | RBC mapping |
|---|---|---|
| Left phase position | lagging (2→1, 4→3) | leading (1→2, 3→4) |
| Ring independence | pairs switch together | rings independent within a barrier |
| No conflicting call | max-out and keep cycling (58 s) | rest in green (4+8 for 3600 s) |
| Red clearance | per pair, from the PUA matrix (1.5–3.0 s) | worst case of the row for every successor (2.5 s after 2/6, not 1.5 s) |
| 4 s `LPI` delay / stagger | yes | no |
| Starting stage | 2+6 (PUA) | first called barrier (4+8 at t = 0.1 s) |
| Left min green | lefts always run to `MAXGREEN` (8/10 s) | `.inpx` min green 6 s, then passage gap-out |
| Cycle under demand | 56 s (lefts skipped) to 92–106 s (lefts served) | 71–73 s |

Treat the RBC engine as a generic NEMA controller fed with Project1's numbers. It isn't a
replacement for Proj1.VAP.

### Defects in Proj1.VAP itself

These show up in both Rust and VISSIM.

- `CALLDELAY` is never used. VISSIM warns about it, and calls have no delay.
- The 1/5 gap test reads `MINGAP10[2]` instead of `MINGAP10[1]`. It has no effect, because every
  value is 30.
- The comment says the even phases need recall, but only 4 and 8 have it.
- One `LPI` timer is shared by sg4 and sg8, which causes the 4 s stagger.

## 6. Verified vs assumed

**Verified, in this session:**
- No VISSIM signal timeline: the result databases contain only `SIMULATIONRUN`, and 1072 VAP logs
  end in the `DdeConnect` runtime error.
- No `tlLogic` in the SUMO Project1 network.
- The runner's self-test passes 27/27 against the Rust unit-test expectations.
- Parameter values, read directly from the VAP, PUA and `.inpx` files.
- Cycle lengths, green times, all-red gaps and the stage sequence, from the runner's state CSVs.
  Section 2 checks the 58 s cycle term by term.
- Shortcut locations in the Rust sources.

**Assumed or not verified:**
- That the Python runner matches the Rust crate beyond its 27 unit-test checks. I didn't run any
  cargo build or Rust binary.
- That the Rust VAP behaviour matches `vap216.dll` (no trace).
- That the synthetic periodic demand is representative. It isn't the Project1 volumes, and
  detector placement and length are taken as given.
- The 35 mph posted speed, inferred from the 16.11 m/s lane speed.
- The intersection width.
- The MUTCD/ITE/STM reference values, quoted from memory.

**To close the gap:** get a VISSIM run with the VAP controller working (the `DdeConnect` failure
under COM has to be fixed first, for example by running VISSIM interactively). Export the
signal-changes record (`.lsa`) and the detector record (`.ldp`). Then replay the detector record
through `run_signalized.py --detectors` and diff the displays tick by tick.
