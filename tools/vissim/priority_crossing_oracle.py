"""Priority-rule oracle: critical gap of a minor road vehicle in VISSIM vs the Rust port.

Usage:
  python tools/vissim/priority_crossing_oracle.py --sweep [--vissim-min-gap 3.0] [--vissim-min-clear 5.0]
  python tools/vissim/priority_crossing_oracle.py --self-test

Gap: STATUS.md section 2 ("Conflict areas and priority rules"): Project1 has 63 PASSIVE conflict
areas and 0 priority rules, so `priority_real.rs` / `conflict_gap.rs` and the assumption in
`conflict_validation.rs` (marker thresholds act as the critical gap) were never compared with VISSIM.

Network (built through COM, nothing is loaded or saved):
  link 1 (major)  x = 0..400 m, one lane; link 2 (minor) y = -200..200 m through x = 200, one lane.
  The two links cross at (200, 0): link 1 pos 200, link 2 pos 200.
  priority rule on link 2 at pos 190 (stop line), one conflict marker on link 1 at pos 200
  (MinGapTime = --vissim-min-gap [s], MinClear = --vissim-min-clear [m] "min headway").
  No vehicle inputs. Major vehicles are inserted every `gap` seconds at link 1 pos 0 at
  --major-speed (desired speed = that speed). One run per gap; in it 20 minor vehicles are inserted
  on link 2 at --minor-speed, 130 m before the stop line, spaced so that minor i reaches the stop
  line at phase (i + 0.5) / 20 of the major comb (and >= 20 s after minor i - 1).

Per minor vehicle (CSV with --csv):
  gap_next = time from the minor passing the stop line (planned, free-flow) to the next major reaching
             the conflict point; gap_prev = time since the previous major passed it;
  went = the minor never dropped below 0.8 x its entry speed before the stop line.

Rust side: `vissim_w74::priority_real::handle_priority_tree` -> `conflict_gap::check_conflict_area_gap`
via a throw-away driver compiled with rustc from a temp dir (no Rust file is added to the repo; the
`vissim-engine` bin has no priority subcommand). One marker, one item per trial:
  GapEval.gap_a = gap_next, gap_b = gap_prev, threshold_f8 = MinGapTime, threshold_f0 = MinClear / major speed.
  Blocked -> CrossingState::S4 (may not proceed), else S1.
  ASSUMPTION (UNPROVEN in priority_real.rs): which marker field is compared with which gap.
The Rust 50 % point is also reported for min-gap-only and headway-only, to say which marker field
explains a VISSIM/Rust difference.
"""
import argparse
import csv
import math
import os
import shutil
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from run_vissim_headless import (PROGIDS, import_pywin32, kill_leftovers, log,  # noqa: E402
                                 probe_progids, vissim_pids)

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
CONFLICT_X = 200.0      # crossing point on both links [m]
STOP_POS = 190.0        # priority rule position on the minor link [m]
MARKER_POS = 200.0      # conflict marker position on the major link [m]
APPROACH = 130.0        # minor insertion distance before the stop line [m]
N_MINOR = 20
MIN_SPACING = 20.0      # s between two minor stop-line passes
POST_WINDOW = 12.0      # s a minor is observed after its planned stop-line pass
GO_FRACTION = 0.8       # went = never slower than this x entry speed before the stop line
START_T = 5.0           # first major insertion [s]

DRIVER_RS = r'''
use std::io::BufRead;
use vissim_w74::conflict_gap::*;
use vissim_w74::priority_real::*;
fn main() {
    let rule = PriorityRuleInput { use_sc_condition: false, sc_condition: 0, sc_state: 0 };
    for line in std::io::stdin().lock().lines() {
        let line = line.unwrap();
        let v: Vec<f64> = line.split_whitespace().map(|s| s.parse().unwrap()).collect();
        let (gap_next, gap_prev, thr_gap, thr_hdw) = (v[0], v[1], v[2], v[3]);
        let mut markers = [ConflictMarker {
            threshold_f0: thr_hdw,
            threshold_f8: thr_gap,
            context: 0,
            items: vec![MarkerItem { key: 0, value_08: 0, value_10: 0 }],
        }];
        let blocked = handle_priority_tree(&rule, &mut markers, |_, _, _| GapEval {
            gap_a: gap_next,
            gap_b: gap_prev,
            ..Default::default()
        });
        let state = if blocked { CrossingState::S4 } else { CrossingState::S1 };
        let input = CheckGapInput {
            conflict_type: LaneConflictType::Crossing,
            conflict_vehicle_link: 1,
            links: [1, 2],
            link_keys: [1, 2],
            own_key: 1,
        };
        let res = check_conflict_area_gap(
            &input,
            || handle_crossing(
                &CrossingInput { state, own_vehicle_f64_0x40: 0.0, f64_0x18: 0.0 },
                || unreachable!(),
                || unreachable!(),
            ),
            || unreachable!(),
            || unreachable!(),
        )
        .unwrap();
        println!("{}", if res.may_proceed { 1 } else { 0 });
    }
}
'''


# ---------------------------------------------------------------- 50 % interpolation
def crossing50(xs, fracs):
    """x where fracs first rises through 0.5 (linear interpolation); None if it never does.
    A sample exactly at 0.5 is returned as is."""
    for i, f in enumerate(fracs):
        if f == 0.5:
            return xs[i]
        if i and fracs[i - 1] < 0.5 < f:
            x0, x1, f0, f1 = xs[i - 1], xs[i], fracs[i - 1], f
            return x0 + (x1 - x0) * (0.5 - f0) / (f1 - f0)
    return None


def self_test():
    assert abs(crossing50([1.0, 1.5, 2.0, 2.5], [0.0, 0.2, 0.8, 1.0]) - 1.75) < 1e-12
    assert crossing50([1.0, 2.0, 3.0], [0.0, 0.5, 1.0]) == 2.0
    assert crossing50([1.0, 2.0], [0.0, 0.3]) is None
    assert crossing50([1.0, 2.0], [0.6, 1.0]) is None  # already above: no rise observed
    # uniform phases, threshold T: go fraction (g - T) / g, so the 50 % point is 2 T
    gs = [1.0 + 0.5 * k for k in range(15)]
    for thr in (3.0, 3.36):
        fr = [max(0.0, (g - thr) / g) for g in gs]
        est = crossing50(gs, fr)
        assert abs(est - 2 * thr) < 0.15, (thr, est)
    # trial geometry: phases cover the comb evenly and gaps add up to the spacing
    for g in (2.0, 7.5):
        for gn, gp in schedule(g, 13.89)[1]:
            assert abs(gn + gp - g) < 1e-9 and 0 < gn <= g
    print("self-test ok")


def schedule(gap, major_speed):
    """(minor stop-line pass times, [(gap_next, gap_prev)]) for one gap step.
    Major k reaches the conflict point at START_T + k * gap + CONFLICT_X / v."""
    t_conf0 = START_T + CONFLICT_X / (major_speed / 3.6)   # k = 0 at the conflict point
    arrivals, pairs = [], []
    t_prev_pass = None
    for i in range(N_MINOR):
        phase = (i + 0.5) / N_MINOR * gap
        phase = min(max(round(phase * 10) / 10, 0.1), gap - 0.1)   # 0.1 s step grid, never on a major
        # smallest time >= previous pass + MIN_SPACING with this phase in the major comb, offset 30 s warm-up
        base = (t_conf0 + 30.0) if t_prev_pass is None else t_prev_pass + MIN_SPACING
        k = math.ceil((base - t_conf0 - phase) / gap)
        t_pass = t_conf0 + k * gap + phase
        arrivals.append(round(t_pass, 6))
        pairs.append((gap - phase, phase))
        t_prev_pass = t_pass
    return arrivals, pairs


# ---------------------------------------------------------------- VISSIM side
def build_net(vissim, min_gap, min_clear):
    net = vissim.Net
    net.Links.AddLink(1, "LINESTRING(0 0, 400 0)", [3.5])
    net.Links.AddLink(2, "LINESTRING(200 -200, 200 200)", [3.5])
    l1 = net.Links.ItemByKey(1).Lanes.ItemByKey(1)
    l2 = net.Links.ItemByKey(2).Lanes.ItemByKey(1)
    # a flat (lane, pos) tuple is one conflict marker; a list of tuples silently adds no rule
    net.PriorityRules.AddPriorityRule(1, l2, STOP_POS, (l1, MARKER_POS))
    rule = net.PriorityRules.ItemByKey(1)
    marker = rule.ConflictMarkers.GetAll()[0]
    marker.SetAttValue("MinGapTime", min_gap)
    marker.SetAttValue("MinClear", min_clear)
    return rule


def run_gap(vissim, args, gap):
    """One VISSIM run for one major gap; returns [dict] per minor vehicle."""
    sim = vissim.Simulation
    net = vissim.Net
    arrivals, pairs = schedule(gap, args.major_speed)
    v_major = args.major_speed
    v_minor = args.minor_speed
    t_ins_minor = [t - APPROACH / (v_minor / 3.6) for t in arrivals]
    end = arrivals[-1] + POST_WINDOW + 1
    sim.SetAttValue("SimPeriod", int(math.ceil(end)) + 5)
    sim.SetAttValue("SimRes", 10)
    sim.SetAttValue("UseMaxSimSpeed", True)
    sim.SetAttValue("RandSeed", args.seed)
    dt = 0.1
    # step -> action lists (insertion at step s happens before stepping to (s+1)*dt)
    major_steps = set()
    k = 0
    while START_T + k * gap < end:
        major_steps.add(int(round((START_T + k * gap) / dt)))
        k += 1
    minor_steps = {int(round(t / dt)): i for i, t in enumerate(t_ins_minor)}
    veh = {}        # minor index -> vehicle number
    min_speed = {}
    went_pass = {}
    removed = set()
    nsteps = int(round(end / dt))
    for step in range(nsteps):
        if step in major_steps:
            net.Vehicles.AddVehicleAtLinkPosition(100, 1, 1, 0.0, v_major, 0)
        if step in minor_steps:
            i = minor_steps[step]
            v = net.Vehicles.AddVehicleAtLinkPosition(100, 2, 1, STOP_POS - APPROACH, v_minor, 0)
            veh[i] = int(v.AttValue("No"))
            min_speed[i] = math.inf
        sim.RunSingleStep()
        t = (step + 1) * dt
        for i, no in list(veh.items()):
            if i in removed:
                continue
            try:
                pos = float(net.Vehicles.ItemByKey(no).AttValue("Pos"))
                spd = float(net.Vehicles.ItemByKey(no).AttValue("Speed"))
            except Exception:
                removed.add(i)
                continue
            if pos < STOP_POS:
                min_speed[i] = min(min_speed[i], spd)
            elif i not in went_pass:
                went_pass[i] = t
            if t > arrivals[i] + POST_WINDOW:
                try:
                    net.Vehicles.RemoveVehicle(no)
                except Exception:
                    pass
                removed.add(i)
    sim.Stop()
    rows = []
    for i in range(N_MINOR):
        ms = min_speed.get(i, math.inf)
        went = ms >= GO_FRACTION * v_minor
        gn, gp = pairs[i]
        rows.append({"gap": gap, "minor": i, "t_pass": arrivals[i], "gap_next": gn, "gap_prev": gp,
                     "min_speed": ms, "went": int(went)})
    return rows


def run_vissim(args, gaps):
    pythoncom, pywintypes, dynamic = import_pywin32()
    probed = probe_progids(pywintypes, PROGIDS)
    progid = args.progid or next((p for p, c in probed if c), None)
    if progid is None:
        log("error: no VISSIM COM ProgID is registered")
        sys.exit(3)
    pythoncom.CoInitialize()
    vissim = None
    started = set()
    try:
        for attempt in range(args.retries):
            before = vissim_pids()
            try:
                vissim = dynamic.Dispatch(pythoncom.CoCreateInstanceEx(
                    pywintypes.IID(progid), None, pythoncom.CLSCTX_SERVER, None,
                    (pythoncom.IID_IDispatch,))[0])
                started = vissim_pids() - before
                break
            except pywintypes.com_error as exc:
                # VISSIM is shared with other agents; a start can fail while another one is busy
                log(f"VISSIM start failed ({exc.args[0]}), retry {attempt + 1}/{args.retries}")
                time.sleep(10)
        if vissim is None:
            log("error: could not start VISSIM")
            sys.exit(4)
        if len(started) != 1:
            started = set()  # cannot tell our process from other agents' ones: never kill
        build_net(vissim, args.vissim_min_gap, args.vissim_min_clear)
        rows = []
        for gap in gaps:
            t0 = time.time()
            r = run_gap(vissim, args, gap)
            rows += r
            log(f"gap {gap:.1f}s: go {sum(x['went'] for x in r)}/{len(r)} ({time.time() - t0:.0f}s wall)")
        return rows
    finally:
        if vissim is not None:
            for call in (lambda: vissim.Simulation.Stop(), lambda: vissim.Exit()):
                try:
                    call()
                except Exception:
                    pass
        kill_leftovers(started)
        pythoncom.CoUninitialize()


# ---------------------------------------------------------------- Rust side
def cargo_env(target_dir):
    env = dict(os.environ)
    env["PATH"] = os.path.join(os.path.expanduser("~"), ".cargo", "bin") + os.pathsep + env["PATH"]
    env["CARGO_TARGET_DIR"] = target_dir
    env.setdefault("CARGO_BUILD_JOBS", "8")
    return env


def build_driver(tmp, target_dir):
    env = cargo_env(target_dir)
    subprocess.run(["cargo", "build", "-q", "-p", "vissim_w74", "--lib"], cwd=REPO, env=env, check=True)
    debug = os.path.join(target_dir, "debug")
    rlib = os.path.join(debug, "libvissim_w74.rlib")
    src = os.path.join(tmp, "priority_driver.rs")
    exe = os.path.join(tmp, "priority_driver.exe" if os.name == "nt" else "priority_driver")
    with open(src, "w") as fh:
        fh.write(DRIVER_RS)
    subprocess.run(["rustc", "--edition", "2024", src, "--extern", f"vissim_w74={rlib}",
                    "-L", f"dependency={os.path.join(debug, 'deps')}", "-o", exe],
                   cwd=tmp, env=env, check=True)
    return exe


def rust_go(exe, trials, thr_gap, thr_hdw):
    """[0/1 go flags] for [(gap_next, gap_prev)] under the given marker thresholds."""
    text = "".join(f"{gn!r} {gp!r} {thr_gap!r} {thr_hdw!r}\n" for gn, gp in trials)
    out = subprocess.run([exe], input=text, capture_output=True, text=True, check=True).stdout.split()
    return [int(x) for x in out]


# ---------------------------------------------------------------- main
def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--sweep", action="store_true", help="run the VISSIM + Rust sweep and print the table")
    ap.add_argument("--self-test", action="store_true")
    ap.add_argument("--vissim-min-gap", type=float, default=3.0, help="marker MinGapTime [s] (VISSIM default 3)")
    ap.add_argument("--vissim-min-clear", type=float, default=5.0, help="marker MinClear / min headway [m] (default 5)")
    ap.add_argument("--major-speed", type=float, default=50.0, help="km/h")
    ap.add_argument("--minor-speed", type=float, default=30.0, help="km/h")
    ap.add_argument("--gap-min", type=float, default=1.0)
    ap.add_argument("--gap-max", type=float, default=8.0)
    ap.add_argument("--gap-step", type=float, default=0.5)
    ap.add_argument("--seed", type=int, default=42)
    ap.add_argument("--progid", default=None)
    ap.add_argument("--retries", type=int, default=30, help="VISSIM start attempts (10 s apart)")
    ap.add_argument("--csv", default=None, help="write per-minor-vehicle rows here")
    ap.add_argument("--target-dir", default=os.environ.get("CARGO_TARGET_DIR", r"C:\Users\karti\sumo-rs-target"))
    args = ap.parse_args()
    if args.self_test:
        self_test()
        return 0
    if not args.sweep:
        ap.error("give --sweep or --self-test")

    n = int(round((args.gap_max - args.gap_min) / args.gap_step)) + 1
    gaps = [round(args.gap_min + k * args.gap_step, 6) for k in range(n)]
    rows = run_vissim(args, gaps)
    if args.csv:
        with open(args.csv, "w", newline="") as fh:
            w = csv.DictWriter(fh, fieldnames=list(rows[0]))
            w.writeheader()
            w.writerows(rows)

    by_gap = {g: [r for r in rows if r["gap"] == g] for g in gaps}
    v_frac = [sum(r["went"] for r in by_gap[g]) / len(by_gap[g]) for g in gaps]

    hdw_s = args.vissim_min_clear / (args.major_speed / 3.6)
    tmp = tempfile.mkdtemp(prefix="priority_oracle_")
    try:
        exe = build_driver(tmp, args.target_dir)
        variants = {"both": (args.vissim_min_gap, hdw_s),
                    "min gap only": (args.vissim_min_gap, 0.0),
                    "min headway only": (0.0, hdw_s)}
        r_frac = {}
        for name, (tg, th) in variants.items():
            r_frac[name] = []
            for g in gaps:
                trials = [(r["gap_next"], r["gap_prev"]) for r in by_gap[g]]
                flags = rust_go(exe, trials, tg, th)
                r_frac[name].append(sum(flags) / len(flags))
    finally:
        shutil.rmtree(tmp, ignore_errors=True)

    print(f"marker: MinGapTime={args.vissim_min_gap} s, MinClear={args.vissim_min_clear} m "
          f"(= {hdw_s:.3f} s at {args.major_speed} km/h); minor {args.minor_speed} km/h")
    print(f"{'gap_s':>6} | {'VISSIM go fraction':>18} | {'Rust go fraction':>16}")
    for k, g in enumerate(gaps):
        print(f"{g:6.1f} | {v_frac[k]:18.2f} | {r_frac['both'][k]:16.2f}")
    p_v = crossing50(gaps, v_frac)
    p_r = crossing50(gaps, r_frac["both"])
    fmt = lambda x: "none (no 50 % crossing in sweep)" if x is None else f"{x:.2f} s"  # noqa: E731
    print(f"50 % point: VISSIM {fmt(p_v)} | Rust {fmt(p_r)}")
    if p_v is None or p_r is None:
        print("difference: n/a")
        return 1
    diff = p_r - p_v
    print(f"difference (Rust - VISSIM): {diff:+.2f} s  [{'OK' if abs(diff) < 0.5 else 'ABOVE 0.5 s TARGET'}]")
    if abs(diff) >= 0.5:
        print(f"effective VISSIM threshold (50 % point / 2): {p_v / 2:.2f} s vs marker "
              f"MinGapTime {args.vissim_min_gap} s + headway {hdw_s:.2f} s = {args.vissim_min_gap + hdw_s:.2f} s")
        best = None
        for name, fr in r_frac.items():
            p = crossing50(gaps, fr)
            print(f"  Rust {name}: 50 % at {fmt(p)}")
            if p is not None and (best is None or abs(p - p_v) < abs(best[1] - p_v)):
                best = (name, p)
        if best:
            print(f"closest to VISSIM: marker field '{best[0]}' ({best[1] - p_v:+.2f} s)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
