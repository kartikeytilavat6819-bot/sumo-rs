# Proj1 RBC.VAP executed through the Rust VAP runtime

Date: 2026-12-03. No VISSIM run involved: this loads a VAP program from disk and drives it through
`vissim_w74::vap_runtime` via `vissim-engine.exe vap -`. No licence, no COM, no simulation.

## What was run

| item | value |
|---|---|
| program | `C:\Users\karti\Downloads\Traffic Simulation\Proj1 RBC.VAP` (11,340 B) |
| PUA | the Project1 `8_phases_2_puafile` already embedded in the validated harness request |
| detector input | the recorded VISSIM signals-on detector log for seed 1 (open loop) |
| steps | 3,300 at 10 Hz |
| engine | `vissim-engine.exe` at HEAD, exit code 0 |

Baseline for comparison is the same request with `Proj1.VAP` as the source — the program that scores
100 % against the VISSIM signals-on traces (`vap_verdict_rerun.md`).

## Result

Both programs parse and run to completion. They are not the same controller:

| | Proj1.VAP | Proj1 RBC.VAP |
|---|---|---|
| steps produced | 3,300 | 3,300 |
| exit code | 0 | 0 |
| ticks differing from baseline | — | **842 / 3300 (25.5 %)** |
| first divergence | — | **t = 42.2 s** |
| green ticks | SG4 924, SG2 831, SG6 831, SG8 764 | SG4 898, SG2 842, SG6 842, SG8 738 |

At the first divergence the two disagree on SG3 and SG7: `Proj1.VAP` holds them Green, `Proj1 RBC.VAP`
has them Amber. The green-time totals move by tens of ticks per group, so this is a different signal
plan, not a formatting difference.

## What this establishes

- The Rust VAP runtime executes the project's ring-barrier program, not just the actuated one. Program
  text is a runtime input, so "which controller" is a file choice, not a code change.
- The RBC-style control for this intersection is therefore deliverable **through the validated VAP path**,
  and does not depend on `rbc_runtime.rs`, which still has no oracle.

## What this does not establish

- It is **not** evidence that `Proj1 RBC.VAP` is what VISSIM would produce. The Project1 `.inpx` files all
  configure `Proj1.VAP` (`rbc_reference.md`); `Proj1 RBC.VAP` is an alternative program that no network
  in this project loads. There is no VISSIM trace for it, so its correctness is unknown.
- No vehicle-level effect was measured. These are signal states only.

## Reproduce

```
python build_rbc_req.py            # swaps vap_source in the validated request
vissim-engine.exe vap - < s1_rbcvap_req.json > s1_rbcvap_out.json
python compare_vap_rbc.py          # the table above
```

Scripts live in `%TEMP%\opencode\vap_vs_rbc\`; the requests are 4.5 MB, so they are not in the repo.
