# VISSIM reference runs for Project1 (STATUS.md section 4)

Date: 2026-12-02. Nothing in this file is synthetic. Every CSV below came from PTV Vissim 2025 (SP 11),
driven over COM on this machine.

## 1. Environment check

- pywin32 311 is installed (`win32com` loads from Python 3.13 site-packages).
- `python tools/vissim/run_vissim_headless.py --probe-only`:

  ```
  progid Vissim.PTVissim          -> not registered
  progid VISSIM.PTVissim          -> not registered
  progid Vissim.Vissim            -> {B2CF1FFF-2A0F-46D1-A14D-386669B0661F}
  progid Vissim.Vissim.25         -> {B2CF1FFF-2A0F-46D1-A14D-386669B0661F}
  progid Vissim.Vissim-64.25      -> {B2CF1FFF-2A0F-46D1-A14D-386669B0661F}
  progid Vissim.Vissim.26         -> {C6B8A869-AC03-48F3-AE7F-AB637EEFCE49}
  using progid Vissim.Vissim
  ```

  The LocalServer32 entries point to `PTV Vissim 2025\exe\Vissim250.exe` and `PTV Vissim 2026\exe\Vissim260.exe`.
  `Vissim.Vissim` resolves to 2025, and all runs used 2025.
- **COM works.** VISSIM starts, loads Project1, runs `RunSingleStep` and exits cleanly. We did not need to
  try the command line.
- `tools/vissim/run_vissim_headless.py` has no changes against HEAD (`git status` is clean for it). The
  earlier run's edit was either reverted or never written. The trajectory export is a wrapper outside the
  repo, `%TEMP%\opencode\vissim_ref_scripts\run_ref.py`. It monkey-patches the headless script's `run()` and
  serves the script's own `GetMultipleAttributes` call from the same per-step sample, so the link CSV still
  comes from the unmodified script.

## 2. Produced data

Directory: `C:\Users\karti\AppData\Local\Temp\opencode\vissim_ref\`

All runs: Project1.inpx (staged copy), SimRes 10, warmup 30 s, then 300 s recorded (t = 30.1 … 330.0).
Seeds 1, 2 and 3.

| file | mode | rows | vehicles (veh_no, entry_time) | mean speed [mph] | share of samples < 0.5 mph | link traversals |
|---|---|---|---|---|---|---|
| nosig_seed1_traj.csv | signals off | 46 758 | 142 | 21.92 | 0.133 | 604 |
| nosig_seed2_traj.csv | signals off | 46 160 | 144 | 22.03 | 0.143 | 599 |
| nosig_seed3_traj.csv | signals off | 44 629 | 139 | 22.71 | 0.116 | 580 |
| sigon_seed1_traj.csv | signals on (VAP, debug off) | 86 426 | 142 | 11.16 | 0.455 | 559 |
| sigon_seed2_traj.csv | signals on (VAP, debug off) | 93 994 | 145 | 10.41 | 0.487 | 575 |
| sigon_seed3_traj.csv | signals on (VAP, debug off) | 82 559 | 140 | 11.72 | 0.418 | 551 |

Each `*_traj.csv` has a matching `*_links.csv`: the per-link aggregates from `run_vissim_headless.py`
(49 links, columns documented in its docstring).

`sigon_seed1_sg.csv` holds the signal-group state changes (t, sc, sg, state) for seed 1, 0–330 s, from
`vissim_ref_scripts\sg_probe.py`.

Trajectory columns: `seed,t,veh_no,entry_time,entry_link,entry_lane,veh_type,link,lane,pos,speed,accel,des_speed,x,y`.
Units follow the project (imperial): pos ft, speed and des_speed mph, accel ft/s², x/y = `CoordFront` in ft.

**Stable vehicle ID** = `(seed, veh_no, entry_time)`. `entry_time` is the first step the vehicle was seen,
including during warmup, so vehicles already present at t = 30 keep their real entry time. Checked on all six
files: no `veh_no` is reused with a second entry_time within a run, and there are no duplicate (t, veh_no)
rows. `veh_no` alone is unique within one run but means nothing across seeds.

**Determinism check.** We re-ran nosig seed 1 into a scratch dir. The trajectory CSV and the link CSV were
byte-identical to the stored files (`cmp`), so a seed reproduces exactly. We did not re-run the signals-on
seeds.

Commands:

```bash
cd %TEMP%/opencode
# signals off
python vissim_ref_scripts/run_ref.py <repo> vissim_ref/nosig_seed1_traj.csv -- \
  --out vissim_ref/nosig_seed1_links.csv --seed 1 --duration 300 --warmup 30 --disable-signal-controllers
# signals on: scratch copy of Project1.inpx, Proj1.VAP, the .pua and .layx in vissim_sigon_test/
python vissim_ref_scripts/run_ref.py <repo> vissim_ref/sigon_seed1_traj.csv --sc-debug-off -- \
  --inpx %TEMP%\opencode\vissim_sigon_test\Project1.inpx --in-place \
  --out vissim_ref/sigon_seed1_links.csv --seed 1 --duration 300 --warmup 30
```

`--sc-debug-off` rewrites `debug="true"` to `debug="false"` in the scratch copy and refuses to touch
`D:\PROJECT1VISSIM`. Because of that rewrite, the headless script prints "changed during the run" and exits
with code 6 on the first signals-on run. This is expected. The rewritten copy stays in `vissim_sigon_test\`
and later seeds load it without the flag.

Known wrapper bug: with `--warmup 0`, if the network is empty at step 1, `run_ref.py` crashes
(`self.p.attrs` is None in `GetMultipleAttributes`). The headless script samples on the first step, before the
wrapper has learned the attribute list. This does not affect the runs above (warmup 30).

## 3. The `VAPTOVVP.Init_VAPtoVVP ... DdeConnect` failure

Observed text (`Project1_vap216_*.err`; 1072 copies in `D:\PROJECT1VISSIM`, and every `Reason:` line there is
`DdeConnect`):

```
SC 1
General Error!
Function: VAPTOVVP.Init_VAPtoVVP
Reason:    DdeConnect

SC 1
Run time errors in the VAP program
<actuated_8_3inc>
prevent the continuation of the simulation!
```

VISSIM's own `.err` adds: `critical error  Error during the call of the controller DLL ...\vap216.dll for SC 1`
and `... has terminated execution because of an error.`

**What it is.** In `Project1.inpx`, signal controller 1 (type VAP, `progFile="#exe#vap216.dll"`,
`supplyFile1="#data#Proj1.VAP"`) has `debug="true"`. In VAP debug mode, `vap216.dll` opens a DDE
conversation with VisVAP (the "VVP" in `VAPTOVVP`), the VAP editor and debugger, so it can step through or
trace the program. A headless COM run has no VisVAP DDE server, so `DdeConnect` fails during the controller's
init. VAP treats that as a fatal runtime error, and the controller stops at its first call. The VAP program
logic itself is not at fault.

We reached this reading from the function name plus the A/B test below; `vap216.dll` was not decompiled.

**A/B test (seed 1, same scratch copy):**
- `debug="true"`: reproduced the exact error above. The controller DLL terminates.
- `debug="false"`: no DdeConnect error. The only VAP message is the harmless
  `constant <CALLDELAY> ... is assigned a value which is never used!` warning. The 330 s run completes,
  and so do seeds 2 and 3.
- `sigon_seed1_sg.csv` shows the controller actuating. All 8 signal groups cycle GREEN → AMBER → RED. Green
  onsets (s) are SG2/6 at 0.1, 49.5, 140.8, 225.8, 311.2; SG4 at 17.1, 87.0, 184.3, 268.8; SG8 at 21.1, 91.0,
  188.3, 272.8; SG3/7 at 34.2, 128.0, 210.3, 297.3; SG1/5 at 72.0, 167.3, 251.8. That gives a variable cycle
  of about 85–97 s. The share of stopped samples rises from about 13 % (signals off) to about 45 %.

**What it means for signal comparison.**
- The 1072 failed runs carry no signal information, because the controller died at init. The statement in
  `tools/vissim/README.md` and STATUS.md that "Project1's VAP controller crashes under headless COM" is wrong:
  only the debugger hookup fails.
- The debug flag only connects the debugger. With it off, VISSIM runs the real `actuated_8_3inc` logic, so
  debug-off runs are a valid reference for `vap.rs` / `vap_runtime.rs` and for deciding between the
  disagreeing Rust VAP and RBC engines (`signalized-comparison.md` §5). One caveat: we inferred, and did not
  prove, that debug mode changes no timing.
- `sigon_seed1_sg.csv` has a state-change trace at 0.1 s resolution. It is the first VISSIM signal
  trace for Project1. It covers one seed only, and it came from a separate run with the same seed, not
  from the trajectory run.

**Concrete workaround (already used above).** Load a copy of the project with `debug="false"` on the
signal controller, either with `run_ref.py --sc-debug-off` or with the same text replacement on any staged
copy. Never edit `D:\PROJECT1VISSIM\Project1.inpx`. Setting the SC attribute over COM before the run should
also work, but we did not test it: the attribute name is not confirmed, and the file rewrite is proven.

## 4. Next steps

1. Run `sg_probe.py` for seeds 2 and 3, or merge its SG logging into `run_ref.py` so the trajectory and the
   signal states come from the same run.
2. Compare `vap_runtime.rs` against `sigon_seed1_sg.csv` (green onsets and durations per SG).
3. Re-point `compare_scenario.py` from `vissim_ref_60_nosig.csv` to the nosig_seed{1,2,3} files, using the
   `(veh_no, entry_time)` ID. Then add signals-on comparisons.
4. Move `run_ref.py` and `sg_probe.py` into `tools/vissim/` and correct the README "crashes" note. Neither
   was done here: this task allowed only this one new file.
