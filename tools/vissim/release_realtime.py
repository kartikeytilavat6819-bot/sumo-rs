#!/usr/bin/env python3
"""Release-build real-time check of the W74 hook on the dense weaving scenario.

Measured table (release, 300 s, dt 0.1 s, 2026-12-02; Unsupported fraction is the synthetic mix):

| vehicles | wall s | sim s | real-time factor | slot-13 Unsupported |
|---|---|---|---|---|
| 500 | 4.78 | 300 | 62.7x | 94.7 % |
| 1000 | 3.83 | 300 | 78.4x | 94.7 % |
| 2000 | 4.19 | 300 | 71.6x | 94.7 % |

Background: crates/vissim_w74/analysis/engine_performance.md only measured a debug build
(18-23x real time at 2000 vehicles) with an out-of-repo harness (engine core only, no SUMO
lane/leader work). This script times the full Rust `sumo` binary instead.

Steps:
 1. build `vissim-engine` and the `sumo` binary in release in their own target dir
    (%TEMP%\\opencode\\rel_target, never the shared one);
 2. for 500, 1000 and 2000 vehicles generate tools/vissim/build_dense_scenario.py (flows run
    for 300 s, demand-scale = vehicles / 800 since scale 1.0 inserts 9600 veh/h) and run
    `sumo -c dense.sumocfg --end 300` (dt 0.1 s, 3000 steps), timing the process;
 3. print the markdown table and a PASS/FAIL line (PASS = real-time factor >= 1.0 at 2000).

The "vehicles" column is the number of vehicles the flows insert within 300 s (a lower bound
on the peak load for the first 300 s, since the 2 km network holds most of them).

shortcut: the Unsupported fraction is not counted inside the sumo run (that needs a counter in
mscf_model_wiedemann.rs, outside this file's scope). It is taken from the synthetic call mix of
tests/slot13_fallback.rs (`calls=.. fallback=.. ratio=..`), run in release; replace it with a
real counter when one exists.

`--self-test` checks the table formatter and the factor arithmetic on fixed numbers.
"""

import argparse
import os
import re
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
TARGET = os.path.join(tempfile.gettempdir(), "opencode", "rel_target")
SIM_END = 300
FLOW_PER_SCALE = 800.0  # vehicles inserted in 300 s at --demand-scale 1.0 (9600 veh/h)
COUNTS = (500, 1000, 2000)


def factor(sim_s, wall_s):
    return sim_s / wall_s


def format_table(rows):
    """rows: (vehicles, wall_s, sim_s, unsupported_fraction)."""
    out = ["| vehicles | wall s | sim s | real-time factor | slot-13 Unsupported |",
           "|---|---|---|---|---|"]
    for n, wall, sim, frac in rows:
        out.append("| %d | %.2f | %.0f | %.1fx | %.1f %% |" % (n, wall, sim, factor(sim, wall), 100 * frac))
    return "\n".join(out)


def verdict(rows):
    last = [r for r in rows if r[0] == 2000][0]
    ok = factor(last[2], last[1]) >= 1.0
    return ("PASS" if ok else "FAIL") + ": real-time factor %.1fx at 2000 vehicles" % factor(last[2], last[1])


def self_test():
    assert factor(300.0, 3.0) == 100.0
    rows = [(500, 1.5, 300.0, 0.25), (2000, 600.0, 300.0, 0.75)]
    t = format_table(rows).splitlines()
    assert len(t) == 4, t
    assert t[2] == "| 500 | 1.50 | 300 | 200.0x | 25.0 % |", t[2]
    assert t[3] == "| 2000 | 600.00 | 300 | 0.5x | 75.0 % |", t[3]
    assert verdict(rows).startswith("FAIL")
    assert verdict([(2000, 300.0, 300.0, 0.0)]).startswith("PASS")  # exactly 1.0x passes
    print("self-test ok")


def run(cmd, check=True, **kw):
    return subprocess.run(cmd, check=check, cwd=ROOT, **kw)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--self-test", action="store_true")
    ap.add_argument("--sumo", help="skip the build and use this sumo binary")
    args = ap.parse_args()
    if args.self_test:
        return self_test()

    env = dict(os.environ, CARGO_TARGET_DIR=TARGET)
    ext = ".exe" if os.name == "nt" else ""
    sumo = args.sumo
    if not sumo:
        run(["cargo", "build", "--release", "-p", "vissim_w74", "--bin", "vissim-engine"], env=env)
        run(["cargo", "build", "--release", "-p", "sumo"], env=env)
        sumo = os.path.join(TARGET, "release", "sumo" + ext)

    # slot-13 Unsupported fraction (synthetic mix, see docstring)
    t = run(["cargo", "test", "--release", "-p", "vissim_w74", "--test", "slot13_fallback",
             "fallback_ratio_dense_mix", "--", "--nocapture"], env=env, capture_output=True, text=True,
             check=False)  # its own ratio assert may fail; we only read the printed counts
    m = re.search(r"calls=(\d+) fallback=(\d+)", t.stdout)
    frac = int(m.group(2)) / int(m.group(1)) if m else float("nan")

    rows = []
    for n in COUNTS:
        d = os.path.join(tempfile.gettempdir(), "opencode", "rel_dense_%d" % n)
        run([sys.executable, os.path.join(HERE, "build_dense_scenario.py"), "--out", d,
             "--demand-scale", "%.4f" % (n / FLOW_PER_SCALE), "--end", str(SIM_END)],
            stdout=subprocess.DEVNULL)
        t0 = time.perf_counter()
        subprocess.run([sumo, "-c", "dense.sumocfg", "--end", str(SIM_END), "--no-step-log", "true",
                        "--fcd-output", os.devnull], cwd=d, check=True, stdout=subprocess.DEVNULL)
        rows.append((n, time.perf_counter() - t0, float(SIM_END), frac))

    print(format_table(rows))
    print(verdict(rows))


if __name__ == "__main__":
    main()
