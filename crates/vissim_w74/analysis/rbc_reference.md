# RBC reference for Project1: there is none to be had

Date: 2026-12-02. **Result: RBC is never used in Project1. I stopped at step 2 of the task.** I ran no VISSIM
RBC simulation, changed no Rust, and made no commit. `rbc_runtime.rs` still has no oracle from this project.

## 1. What Project1 configures

Every Project1 network file on disk has exactly one signal controller, SC 1, and it is a VAP controller:

| file | `type` | `progFile` | `supplyFile1` | `supplyFile2` |
|---|---|---|---|---|
| `D:\PROJECT1VISSIM\Project1.inpx` (and `.inp0`) | VAP | `#exe#vap216.dll` | `#data#Proj1.VAP` | `#data#8_phases_2_puafile (1).pua` |
| `Downloads\Traffic Simulation\Project1.inpx` | VAP | `#exe#vap216.dll` | `#data#Proj1.VAP` | `#data#8_phases_2_puafile.pua` |
| `Downloads\Traffic Simulation\Project1.inp0` (backup) | VAP | `#exe#vap216.dll` | `#data#Proj1 RBC.VAP` | `#data#8_phases_2_puafile.pua` |
| `Downloads\Traffic Simulation\Project1 CURRENT.inpx` / `.inp0` | VAP | `#exe#vap216.dll` | `#data#Proj1CURRENT.VAP` | `#data#8_phases_2_puafile.pua` |
| `Downloads\Traffic Simulation\Prt1 (1).inpx` | VAP | `#exe#vap216.dll` | `#data#Proj1.VAP` | `#data#8_phases_2_puafile.pua` |

None of these files contains the strings `rbc`, `RingBarrier`, `rbc_controller` or `.rbc` (case-insensitive
grep, 0 hits), apart from the `Proj1 RBC.VAP` file name in the one `.inp0`.

## 2. Things named "RBC" in the project, and what they really are

- **`Proj1 RBC.VAP`** (Downloads, 2025-11-30) is a VAP program for `vap216.dll`, not a Ring Barrier
  Controller configuration. It starts with `PROGRAM actuated_8_3inc;` and differs from `Proj1.VAP` in three
  array lines only. Its comment says "RBC-style":
  - `MAXGREEN` goes from `[8,26,10,32,8,26,10,32]` to `[8,35,8,35,8,28,8,28]`.
  - `MINGAP10` goes from 30 to 20 for every phase.
  - `RECALL` goes from `[0,0,0,1,0,0,0,1]` to `[0,1,0,1,0,0,0,0]`.

  So the project's "RBC scenario" was a retuned VAP program running in vap216.dll.
- **`ALLSET.py`, controller `"RBC"`** is a Python queueing model that never calls VISSIM. Its
  `get_rbc_phase_timing()` holds the City of Boston timing sheet for Four Corners: min green
  `1:8 2:8 3:3 4:6 5:3 6:6 7:3 8:6`, max `32,32,8,26,8,26,8,26`, extension 3 s, yellow 3.5/3.0, red 1 s.
  Its "ring barrier" logic just steps the pairs (1,5) → (2,6) → (3,7) → (4,8).
- **`project1_scenarios.py`** comments the RBC scenario out:
  `# "RBC",      # only if you actually have RBC controller defined`.
  Its `setup_rbc()` sets `Type="RBC"` and `ProgNo=1` but never sets a supply file, so it could never have run
  a configured RBC. The result CSVs (`project1_results*.csv`) hold only a header row and no RBC row.
- **Result databases.** `Project1.results` holds 1084 `.db` files. None of them contains the byte string
  `rbc` or `VAP` (the only table is `SIMULATIONRUN`), so they record no controller type either way.
- **The `.err` logs** (2157 files) name only `vap216.dll` and the VAP program `<actuated_8_3inc>`.

## 3. What exists on disk for RBC

- Installed in `C:\Program Files\PTV Vision\PTV Vissim 2025\Exe`: `rbc_controller_ptv.dll`
  (+ `.wtt`), `RBC.dll`, `RBCGUI.dll` and the `PTVGroup.Vision.RBCEditor.*` assemblies.
  Decompiles: `D:\ptv-re\decomp\RBCController`, `D:\ptv-re\decomp\RBC2025`.
- `.rbc` files: none under `D:\`, `C:\Users\karti`, `C:\Program Files\PTV Vision` or
  `C:\Users\Public\Documents` (no PTV example either). I skipped the cargo target dir, the `D:\sumo-wt`
  worktrees, `D:\ptv-re\decomp`, `node_modules`, `.git` and `AppData\Local\Packages`.

So VISSIM *could* run RBC, but Project1 has never had an RBC phase configuration. Making one now (for
example, typing `ALLSET.py`'s Boston timings into the RBC editor) would produce a reference for a controller
I designed, not for anything the project ran. If `rbc_runtime.rs` were then fitted to that run, it would only
show that it agrees with RBCController.dll on an invented config. That may still be worth doing as a
port-correctness test of the DLL step, but it is not Project1 parity, and the task tells me to stop here.

## 4. Consequence

- Project1 is VAP throughout. `vap_runtime.rs` is the only signal engine that has a Project1 oracle
  (`sigon_seed{1,2,3}_sg.csv`), and it already scores 1.000 (see `rbc_parity.md`).
- `rbc_runtime.rs` stays a generic NEMA stand-in with no Project1 ground truth. If someone wants a
  port-correctness oracle for it, the routes are the ones in `rbc_parity.md` §3: build a synthetic `.rbc`
  in the RBC editor and run it over COM (clearly labelled as synthetic), or recover the vtable +0x48 step
  from `D:\ptv-re\decomp\RBCController`.
- Calling the Python `ALLSET.py` "RBC" results, or any `Proj1 RBC.VAP` VISSIM run, an RBC reference would be
  wrong. Both are VAP or a toy model.
