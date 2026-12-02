# Project1 signalised in SUMO (TLS program `vissimW74Vap`) vs VISSIM

Date: 2026-12-02. **It runs.** Project1 ran closed loop in the Rust SUMO port for 330 s on seeds 1–3,
with signals from the real `Proj1.VAP` and PUA. The engine never fell back to the loaded phases. The
SUMO signal states match VISSIM tick for tick until **29.1 s, 29.8 s and 34.1 s** (seeds 1/2/3). After
that, vehicle arrivals differ and the two runs drift apart: 19–29 % of seconds have all 8 SGs equal,
and the per-tick mean is 67–75 %. That divergence comes from the demand, not the controller. The same
VAP runtime driven open loop by VISSIM's own detector log matches VISSIM in 98–99 % of seconds
(`vap_vs_rbc_verdict.md`).

## 1. What Project1.net.xml holds

`%TEMP%\opencode\project1_sumo\Project1.net.xml` has **no `<tlLogic>`** and no `tl=` on any
connection. The intersection is junction `1`, and its type is `unregulated`: `build_scenario.py`
`passive_nodes` makes it unregulated because every VISSIM conflict area in Project1 is PASSIVE. All other
junctions are `priority` or `dead_end`. So before this run, SUMO's Project1 was unsignalised.

## 2. Integration used

`crates/sumo_core/src/microsim/traffic_lights/ms_vissim_w74_traffic_light_logic.rs` exists in this
worktree as uncommitted work from the parallel session, together with the `nl_junction_control_builder.rs`
hook and `crates/sumo/tests/vissim_w74_tls.rs`. I built `sumo` and `netconvert` from this worktree in the
shared target dir. I didn't change any source file.

Note: `debug\sumo.exe` was not refreshed by the build, because its timestamp is still 07:24. The fresh
binary is `debug\deps\sumo-f2e50da8363e6a38.exe` (11:26), and I copied it into the run dir. Anyone
re-running this should check that they are not running the stale `sumo.exe`.

## 3. How the signalised net was made (outside the repo)

`%TEMP%\opencode\sig_in_sumo\run.py` does the following. Its outputs are in the same directory.

1. `netconvert -s Project1.net.xml -n sig.nod.xml -o sig.net.xml`, where node `1` gets type
   `traffic_light_unregulated`. That type adds a TLS but keeps the "nobody yields" behaviour of the passive
   conflict areas. The result is 12 controlled links and a static program `0`.
2. It replaces that `<tlLogic>` with `programID="vissimW74Vap"`. It keeps the generated phases as the
   fallback and adds these params:
   - `vissim.vap` = `D:\PROJECT1VISSIM\Proj1.VAP`, `vissim.pua` = `8_phases_2_puafile (1).pua`
   - `vissim.timing.<sg>` = `.inpx` SC 1 `amber redAmber minGreen minRed`. That is 3 0 6 0 for the lefts
     1/3/5/7 and 3.5 0 8 0 for the throughs 2/4/6/8.
   - `vissim.detector.det_<port>` = port, for the 8 loops below.
   - `vissim.linkGroups` = `1 4 4 7 2 2 5 8 8 3 6 6`. Each link gets the SG of the VISSIM signal head
     on its from-edge. SUMO edge ids are the VISSIM link numbers.

| SG | name | head on edge | linkIndex (from→to) | detector port, pos (m) |
|---|---|---|---|---|
| 1 | WBL | 19 | 0 (19→11 l) | 11 @ 19.60 |
| 2 | EBT | 2 | 4 (2→11 r), 5 (2→4 s) | 21 @ 13.97 |
| 3 | SBL | 15 | 9 (15→4) | 31 @ 17.74 |
| 4 | NBT | 17 | 1 (17→4 r), 2 (17→7 s) | 41 @ 30.02 |
| 5 | EBL | 3 | 6 (3→7 l) | 51 @ 14.76 |
| 6 | WBT | 18 | 10 (18→7 r), 11 (18→14 s) | 61 @ 19.42 |
| 7 | NBL | 20 | 3 (20→14) | 71 @ 31.05 |
| 8 | SBT | 16 | 7 (16→14 r), 8 (16→11 s) | 81 @ 18.05 |

3. `add.xml` places one `inductionLoop` per VISSIM detector on `<link>_0`. Each loop is at the `.inpx`
   `pos`, the upstream end of the loop (the `.inpx` is in metres), with `length="1.8288"`. The file also
   has `SaveTLSStates` for TLS `1`.
4. The routes are `Project1.rou.xml` with the flow `end` raised from 60 to 330.
5. The run is `sumo --step-length 0.1 --end 330.1 --seed {1,2,3}`. The step length must be 0.1 s, because
   `SignalEngine::Vap` rejects any step that is not exactly one VAP tick (VAP_Frequency 10). With the
   default 1 s step it errors and falls back.

Right turners stop with their through SG, because VISSIM's head on the link holds every vehicle on it.
There is no right turn on red.

## 4. Results (VISSIM `sigon_seed{n}_sg.csv` expanded to 0.1 s; SUMO `tlsState` per step)

Per-second means sampling at t = 1 … 330 s. A link state of `G`/`g` counts as GREEN, `y` as AMBER and `r` as RED.

| seed | sg1 | sg2 | sg3 | sg4 | sg5 | sg6 | sg7 | sg8 | all 8 equal | per-tick mean | SG events V / S | first divergence |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | .794 | .606 | .815 | .442 | .794 | .606 | .815 | .503 | **.194** | .673 | 100 / 104 | t=29.1: sg4/8 VISSIM AMBER, SUMO GREEN |
| 2 | .809 | .658 | .864 | .479 | .809 | .658 | .864 | .527 | **.252** | .710 | 98 / 108 | t=29.8: sg4/8 VISSIM GREEN, SUMO AMBER |
| 3 | .767 | .658 | .879 | .679 | .767 | .658 | .879 | .691 | **.291** | .746 | 102 / 110 | t=34.1: sg3/7 VISSIM RED, SUMO GREEN |

Before the first divergence every tick is identical, including the start in stage 2+6 and the 2/6 →
AMBER at 8.1 s. The open-loop replay had a 0.1 s jitter at that point; SUMO doesn't show it.

Cycle lengths (2+6 green onset to onset) and served greens (count / mean s):

| seed | VISSIM cycles | SUMO cycles | VISSIM 2/6 · 4 · 8 | SUMO 2/6 · 4 · 8 |
|---|---|---|---|---|
| 1 | 49.4, 91.3, 85.0, 85.4 | 46.2, 52.8, 86.3, 82.4 | 5/16.6 · 4/23.1 · 4/19.1 | 5/11.9 · 4/21.3 · 4/17.3 |
| 2 | 48.3, 94.9, 99.4, 83.0 | 46.7, 42.1, 54.9, 56.2, 84.4 | 4/17.6 · 4/26.9 · 4/22.9 | 6/10.8 · 6/19.7 · 6/15.7 |
| 3 | 46.1, 72.7, 80.2, 93.1 | 46.0, 63.2, 57.9, 61.8, 73.6 | 5/14.6 · 4/25.5 · 4/21.5 | 6/14.2 · 5/16.9 · 5/12.9 |

SUMO gaps out sooner: its through greens are 1–7 s shorter, it runs more and shorter cycles, and it serves
the 3+7 left pair less often (2–3 times against 4).

### Why it diverges (seed 1)

The first loop hits by port in 0–40 s:

| port | VISSIM (Impulse) | SUMO (nVehEntered, 1 s bins) |
|---|---|---|
| 41 (NBT) | 20.0, 22.1, 39.2 | 17, 25, 35 |
| 81 (SBT) | none | 14, 25, 32 |
| 31 (SBL) | 20.4, 37.3, 39.7 | none |
| 11 / 21 / 71 | – / 24.0 / – | 9 / 9 / 9 |

In VISSIM, sg4/8 gap out at 29.1 s. In SUMO, the hits at 25 s and 32 s on 41/81 extend them. SUMO
generates its arrivals from its own flows and seed, and its routes and lane choice also differ, so the
detector streams differ from the first vehicle on. A per-tick match can't survive the first decision
that depends on demand. The VAP logic itself is already verified open loop.

## 5. Caveats and gaps

- The vehicle-side effect is real: closed loop, the vehicles stop at red. Seeds 1/2/3 complete 68/74/78
  trips by 330 s. One emergency brake happens in seed 1 (`flow_5.15` on lane 5_0 at 126.9 s). I didn't
  compare travel times or delays with VISSIM here.
- SUMO warns `Unsafe green phase 0 ... Lane '11_0' is targeted by 3 'G'-links`. This comes from the
  fallback phase and from `traffic_light_unregulated` (no yielding). netconvert also warns about
  intersecting left turns at junction 1. Neither affects the signal states.
- The integration's shortcut is still there: there are no push-button calls. Project1 doesn't use them.
- The signalised net exists only in `%TEMP%`. To make it part of the scenario, `build_scenario.py` would
  have to write steps 1–4 above: node 1 as `traffic_light_unregulated`, the `vissimW74Vap` tlLogic params,
  the loop additional and `--step-length 0.1`. That was out of scope here, because the task allowed one
  new file.
- For a demand-independent closed-loop check, SUMO would have to reproduce VISSIM's arrivals vehicle by
  vehicle, for example by replaying VISSIM's `sigon_seed*_traj.csv` departures as SUMO `<vehicle>`s.
