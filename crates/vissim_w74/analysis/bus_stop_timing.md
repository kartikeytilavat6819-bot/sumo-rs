# Bus stop timing: VISSIM oracle vs SUMO (STATUS.md section 3, links 17/18)

Date: 2026-12-02. Changed: `tools/vissim/build_scenario.py` only (no Rust, nothing committed, STATUS.md untouched).
Oracle: `%TEMP%\opencode\vissim_ref\nosig_seed{1,2,3}_traj.csv` (signals off, as the SUMO replay has no TLS).
PT buses = `veh_type 300`: line 2 stops on link 7 (`ptStop 2`), line 1 on link 11 (`ptStop 1`). The sigon runs are not used:
their bus stands in a signal queue (links 16/17), so it says nothing about the stop.

## 1. What was wrong

| item | VISSIM `.inpx` / oracle | SUMO before | cause |
|---|---|---|---|
| bus entry time | `entryTmDistr` NORMAL (line 2: 20 s, sd 2; line 1: 30 s, sd 10); oracle entries 18.6/18.8/21.6 and 48.6/22.0/32.5 | fixed at the mean (20 / 30 s) | VISSIM samples it per seed |
| stop approach | `desDecelFunc 3` = -0.85 m/s^2 flat: the bus creeps to the stop over ~10 s (oracle decel 0.82 at 4 m/s) | SUMO default `decel` 4.5: stops ~5 s earlier | no `decel` on the bus vType |
| dwell | 48.6-52.7 s, mean 50.0 | 48.0 (clearTmPT 8 + 40 x 1) | `doorClosDur` 2 s ignored |
| queue room before the stop | connector 10020 (17 -> 7) is 35.8 m | `c17_7` lane 11.8 m (31.4 m shape, ~20 m trimmed by the d/m junction shapes) | `split_passive_nodes` connector edges lost 10-20 m each (12 connectors: 0.2-17 m instead of 12-41 m) |
| desired speed | oracle bus 7.23 m/s (26 km/h, sampled) | 7.64 (mean of 25-30 km/h) | existing `shortcut:`, kept |

The bus queue reached link 17 early because the 17 -> 7 connector, which holds the cars waiting behind the bus, was 20 m short.

## 2. Changes (`tools/vissim/build_scenario.py`)

1. Bus vType `decel` from the vehicle type's `desDecelerationFunction` (0.85).
2. Dwell += `doorClosDur` (50.0 s).
3. Connector edges `c<from>_<to>` get `length` = their shape length (VISSIM connector length), so junction trimming no longer
   shortens them.

Not changed: the entry time. VISSIM draws it per seed, SUMO has one `.rou.xml` for all seeds. The replay below feeds the
oracle's entry time per seed (`oracle-entry`); without it line 1 is 17.9 s off in seed 1 (the sd-10 draw).

## 3. Results (3 seeds, SUMO `--seed` = VISSIM seed, 0-330 s, step 0.1 s, standstill = speed < 0.1 m/s)

Seconds. "before" = scenario as found (base net + rou), "after" = fixed builder. Both with the oracle entry time per seed.
Arrival = first step of the longest standstill on the stop link, dep = its last step + 0.1.

| line | seed | VISSIM arr / dwell / dep | SUMO before | \|d\| before arr / dwell / dep | SUMO after | \|d\| after arr / dwell / dep |
|---|---|---|---|---|---|---|
| 2 | 1 | 49.0 / 48.6 / 97.6 | 45.5 / 48.0 / 93.5 | 3.5 / 0.6 / 4.1 | 52.3 / 50.0 / 102.3 | 3.3 / 1.4 / 4.7 |
| 2 | 2 | 50.5 / 48.8 / 99.3 | 43.5 / 48.0 / 91.5 | 7.0 / 0.8 / 7.8 | 48.4 / 50.0 / 98.4 | 2.1 / 1.2 / 0.9 |
| 2 | 3 | 51.4 / 52.6 / 104.0 | 45.1 / 48.0 / 93.1 | 6.3 / 4.6 / 10.9 | 51.2 / 50.0 / 101.2 | 0.2 / 2.6 / 2.8 |
| 1 | 1 | 86.0 / 52.7 / 138.7 | 81.4 / 48.0 / 129.4 | 4.6 / 4.7 / 9.3 | 86.7 / 50.0 / 136.7 | 0.7 / 2.7 / 2.0 |
| 1 | 2 | 61.1 / 48.7 / 109.8 | 54.8 / 48.0 / 102.8 | 6.3 / 0.7 / 7.0 | 60.1 / 50.0 / 110.1 | 1.0 / 1.3 / 0.3 |
| 1 | 3 | 73.6 / 48.7 / 122.3 | 65.3 / 48.0 / 113.3 | 8.3 / 0.7 / 9.0 | 70.6 / 50.0 / 120.6 | 3.0 / 1.3 / 1.7 |

After the fix arrival and dwell are within 5 s in all 6 cases (max 3.3 s and 2.7 s). Before, 4 of 6 arrivals were off by more
than 5 s. Stop position: VISSIM front 10.8-11.0 m (line 2) and 12.4-12.7 m (line 1); SUMO 12.2 / 14.1 m (the stop `endPos`;
this 1.4 m offset is kept).

Link MAE (mph, mean of 3 seeds, per-step mean speed on common steps, `cal4` metric):

| | link 17 | link 18 | all links |
|---|---:|---:|---:|
| STATUS.md figure (old net) | 12.36 | 12.33 | 7.25 |
| as found, default entry times | 12.84 | 3.25 | 7.41 |
| as found, oracle entry times | 13.73 | 3.24 | 8.00 |
| **after, oracle entry times** | **7.96** | **3.25** | **6.13** |
| after, default entry times | 8.59 | 3.25 | 6.26 |

Link 18 was already 3.25 on the current true-scale net (12.33 was the old short net), so only link 17 needed work.
**Link 17 is 7.96 with the oracle entry times, a narrow pass. With the mean entry times (no oracle input) it is 8.59, which
misses the target of 8.** Per seed after (oracle entry): 6.66 / 9.28 / 7.95. Link 17 is 35 m long and holds 1-3 cars, so
three seeds are noisy. The `decel` change alone made link 17 worse (12.84 -> 13.41); the connector length is what fixed it
(-> 8.5), so the link 17 error was mostly the lost queue room, not the bus timing. All-links MAE improved 7.41 -> 6.13 (link 2:
20.2 -> 7.7, link 13: 6.7 -> 3.5); link 16 got worse (5.8 -> 6.8). Collisions were not counted here: run `cal4` before merging.

## 4. Repro

```
cd D:\sumo-wt\agent-w74
# S = %TEMP%\opencode\bus98 ; S\sumo.exe = copy of C:\Users\karti\sumo-rs-target\debug\sumo.exe (13:14 build)
# S\base.net.xml / base.rou.xml = copies of project1_sumo\Project1.{net,rou}.xml as found (19:21)
# build net + rou into S\fin without touching the shared project1_sumo dir:
python - <<'X'
import sys; sys.path.insert(0, r"tools\vissim"); import build_scenario as b
O = r"C:\Users\karti\AppData\Local\Temp\opencode\bus98\fin"; b.OUTDIR = O; b.NET = O + r"\Project1.net.xml"
sys.argv = ["x", "--netconvert", r"C:\Users\karti\sumo-rs-target\debug\netconvert.exe"]; b.main()
X
cd %TEMP%\opencode\bus98
python bus98.py fin fin\Project1.net.xml fin\Project1.rou.xml oracle-entry   # after
python bus98.py b0E base.net.xml base.rou.xml oracle-entry                   # before
python bus98.py finN fin\Project1.net.xml fin\Project1.rou.xml               # after, mean entry times
```

`bus98.py` (kept out of the repo because the task allows one new file):

```python
"""Bus stop timing (VISSIM oracle vs SUMO) + link MAE. usage: python bus98.py <tag> <net> <rou>   (seeds 1-3, 0-330 s)"""
import collections, csv, os, subprocess, sys, statistics as st, xml.etree.ElementTree as ET
from concurrent.futures import ThreadPoolExecutor
MPH, FT = 2.2369362920544, 0.3048
OC = r"C:\Users\karti\AppData\Local\Temp\opencode"
HERE = os.path.dirname(os.path.abspath(__file__))
tag, NET, ROU = sys.argv[1], sys.argv[2], sys.argv[3]
T0, T1 = 30.1, 330.0
STOPLINK = {"2": "7", "1": "11"}           # PT line -> link carrying its stop
BASE = open(ROU, encoding="utf-8").read().replace('end="60"', 'end="330"')
ORACLE_ENTRY = len(sys.argv) > 4 and sys.argv[4] == "oracle-entry"   # replay each seed's sampled bus entry time (VISSIM: N(20,2) / N(30,10))
import re

def standstill(rows):
    """rows [(t, link, pos_m, speed_mps)] of one bus -> (arrival, dwell, departure, pos) of the longest standstill (<0.1 m/s) on its stop link"""
    best, cur = None, None
    for t, l, p, v in rows:
        if v < 0.1 and l in STOPLINK.values():
            if cur and cur[1] == l and abs(t - cur[3] - 0.1) < 1e-6: cur[3] = t
            else: cur = [t, l, p, t]
            if best is None or cur[3] - cur[0] > best[3] - best[0]: best = list(cur)
        else: cur = None
    return (best[0], best[3] - best[0] + 0.1, best[3] + 0.1, best[2]) if best else None

def oracle(seed):
    by = collections.defaultdict(list)
    for r in csv.DictReader(open(OC + rf"\vissim_ref\nosig_seed{seed}_traj.csv", encoding="utf-8")):
        if r["veh_type"] == "300":
            by[r["veh_no"]].append((round(float(r["t"]), 1), r["link"], float(r["pos"]) * FT, float(r["speed"]) / MPH))
    out = {}
    for rows in by.values():
        s = standstill(rows)
        if s: out["2" if next(l for _, l, _, _ in rows if l in STOPLINK.values()) == "7" else "1"] = s
    return out

def oracle_entry(seed):
    out = {}
    for r in csv.DictReader(open(OC + rf"\vissim_ref\nosig_seed{seed}_traj.csv", encoding="utf-8")):
        if r["veh_type"] == "300": out.setdefault(r["veh_no"], (r["entry_time"], r["entry_link"]))
    return {("2" if l in ("5", "10018") else "1"): float(t) for t, l in out.values()}

def run(seed):
    rp = os.path.join(HERE, f"rou_{tag}_s{seed}.xml"); fp = os.path.join(HERE, f"fcd_{tag}_s{seed}.xml")
    rou = BASE
    if ORACLE_ENTRY:
        for line, e in oracle_entry(seed).items():
            rou = re.sub(r'(id="pt_%s_0"[^>]*depart=")[0-9.]+' % line, r"\g<1>%.1f" % e, rou)
    open(rp, "w", encoding="utf-8").write(rou)
    p = subprocess.run([os.path.join(HERE, "sumo.exe"), "-n", NET, "-r", rp, "-b", "0", "-e", "330", "--step-length", "0.1",
                        "--seed", str(seed), "--fcd-output", fp, "--no-step-log", "--collision.action", "warn"], capture_output=True, text=True)
    bus, links = collections.defaultdict(list), collections.defaultdict(lambda: collections.defaultdict(list))
    for ts in ET.parse(fp).getroot().iter("timestep"):
        t = round(float(ts.get("time")), 1)
        for v in ts.iter("vehicle"):
            lane = v.get("lane"); l = "int" if lane.startswith(":") else lane.rsplit("_", 1)[0]
            if v.get("id").startswith("pt_"): bus[v.get("id").split("_")[1]].append((t, l, float(v.get("pos")), float(v.get("speed"))))
            if T0 - 1e-6 <= t <= T1 + 1e-6: links[l][t].append(float(v.get("speed")) * MPH)
    os.remove(fp)
    return seed, {k: standstill(v) for k, v in bus.items()}, {l: {t: sum(x) / len(x) for t, x in d.items()} for l, d in links.items()}, p.returncode

def vissim_links(seed):
    d = collections.defaultdict(lambda: collections.defaultdict(list))
    for r in csv.DictReader(open(OC + rf"\vissim_ref\nosig_seed{seed}_traj.csv", encoding="utf-8")):
        l = r["link"]; t = round(float(r["t"]), 1)
        if int(l) < 10000 and T0 - 1e-6 <= t <= T1 + 1e-6: d[l][t].append(float(r["speed"]))
    return {l: {t: sum(x) / len(x) for t, x in v.items()} for l, v in d.items()}

if __name__ == "__main__":
    with ThreadPoolExecutor(3) as ex: runs = list(ex.map(run, (1, 2, 3)))
    print("line seed | VISSIM arr dwell dep pos | SUMO arr dwell dep pos | |d| arr dwell dep")
    for line in ("2", "1"):
        for seed, bus, _, _ in runs:
            o, s = oracle(seed).get(line), bus.get(line)
            f = lambda x: " ".join("%7.1f" % y for y in x) if x else "   none"
            d = " ".join("%6.1f" % abs(a - b) for a, b in zip(o[:3], s[:3])) if o and s else "n/a"
            print(f"{line} {seed} | {f(o)} | {f(s)} | {d}")
    V = {s: vissim_links(s) for s in (1, 2, 3)}
    res = collections.defaultdict(list)
    for seed, _, links, rc in runs:
        for l in ("17", "18"):
            c = [t for t in V[seed].get(l, {}) if t in links.get(l, {})]
            if c: res[l].append(st.mean(abs(links[l][t] - V[seed][l][t]) for t in c))
    al = collections.defaultdict(list)
    for seed, _, links, rc in runs:
        for l in V[seed]:
            c = [t for t in V[seed][l] if t in links.get(l, {})]
            if c: al[l].append(st.mean(abs(links[l][t] - V[seed][l][t]) for t in c))
    print("all links mean MAE %.2f" % st.mean(st.mean(v) for v in al.values()), {l: round(st.mean(v), 1) for l, v in sorted(al.items(), key=lambda x: int(x[0]))})
    for l, m in res.items(): print("link", l, "MAE per seed", [round(x, 2) for x in m], "mean %.2f" % st.mean(m))
```

## 5. Shortcuts left

- Entry time and bus desired speed are the distribution means in `build_scenario.py` (VISSIM samples per seed); the replay
  patches the entry time only.
- Boarding time is ignored in the dwell (50 pax/h); it explains the remaining 1-3 s dwell spread.
- The stop `endPos` puts the bus front 1.4 m past the VISSIM position.
