"""VAP closed loop: SUMO loop detectors -> vissim-engine /vap -> SUMO TLS (setRedYellowGreenState).

Runs the signals-on Project1 net (sig_stop.net.xml, replayed VISSIM departures, 0.1 s steps). Every tick the
induction-loop data are turned into VISSIM DetectorInput fields and sent to `vissim-engine vap`; the SG displays
that come back are written to TLS "1" as a state string. The result is compared with sigon_seed{n}_sg.csv.

The engine CLI keeps no state between calls (docs/engine-api.md), so tick n sends steps 1..n and uses the last
reply. That is quadratic but exact; ~3300 calls per seed.

Usage: vap_closed_loop.py [--seeds 1 2 3] [--engine py|EXE] [--self-test]
Build engine: CARGO_TARGET_DIR=/c/Users/karti/sumo-rs-target cargo build -p vissim_w74 --bin vissim-engine
Final stdout lines: `seed N: eq=XX.X% events=A/B`
Comparison note: SUMO applies the state set after tick n at tick n+1, so the loop has a built-in 1-tick delay
(VISSIM tick n is compared with the SUMO state seen at tick n; that state came from engine tick n-1).
"""
import argparse, csv, importlib.util, json, os, re, subprocess, sys

HERE = os.path.dirname(os.path.abspath(__file__))
T = os.environ.get("TEMP", ".")
SR = os.path.join(T, "opencode", "sig_replay")
REF = os.path.join(T, "opencode", "vissim_ref")
EXE = r"C:\Users\karti\sumo-rs-target\debug\vissim-engine.exe"
N, DT, FT, MPH = 3300, 0.1, 0.3048, 0.44704
# SignalDisplay (engine JSON) -> SUMO state char
STATE_CHAR = {"Green": "G", "GreenFlashing": "g", "GreenAmber": "y", "Amber": "y", "AmberFlashing": "y",
              "RedAmber": "u", "Red": "r", "RedFlashing": "r", "RedGreenFlashing": "r", "OffRed": "r", "Off": "r"}
CHAR_NAME = {"G": "GREEN", "g": "GREEN", "y": "AMBER", "r": "RED", "u": "REDAMBER"}  # as in replay.py
FIELDS = ["front_ends", "rear_ends", "occupancy", "headway", "occup_rate", "velocity", "veh_length"]


def state_string(link_groups, displays):
    """link_groups: SG number of each TLS link; displays: {sg: engine display name}."""
    return "".join(STATE_CHAR[displays[g]] for g in link_groups)


def vap_events(seq):
    """seq: list of {sg: NAME}; events = (tick, sg, NAME) at every change after the first tick."""
    return [(i + 1, g, seq[i][g]) for i in range(1, len(seq)) for g in seq[i] if seq[i][g] != seq[i - 1].get(g)]


def count_matched(vis_ev, sim_ev, win=10):
    """VISSIM events that have a SUMO event of the same (sg, state) within `win` ticks (greedy, one to one)."""
    pool, hit = {}, 0
    for n, g, s in sim_ev:
        pool.setdefault((g, s), []).append(n)
    for n, g, s in vis_ev:
        c = pool.get((g, s), [])
        j = min(range(len(c)), key=lambda k: abs(c[k] - n), default=None)
        if j is not None and abs(c[j] - n) <= win:
            c.pop(j); hit += 1
    return hit


def equality(sim, vis):
    """all-8-SG equality per second (ticks 10, 20, ... as in replay.py)."""
    secs = range(9, len(vis), 10)
    return sum(all(sim[n].get(g) == vis[n][g] for g in vis[n]) for n in secs) / len(secs)


def engine_call(exe, req_text):
    r = subprocess.run([exe, "vap", "-"], input=req_text, capture_output=True, text=True)
    if r.returncode:
        sys.exit(f"vissim-engine vap: {r.stderr.strip()[-500:]}")
    return json.loads(r.stdout)


class Loop:
    """Holds the serialized step history; `call(displays_fn)` stays injectable so --self-test needs no engine."""

    def __init__(self, head, call):
        self.head, self.call, self.steps = head, call, []

    def step(self, detectors):
        self.steps.append(json.dumps({"detectors": {str(p): d for p, d in detectors.items()}, "read_vars": []},
                                     separators=(",", ":")))
        body = self.head + ',"steps":[' + ",".join(self.steps) + "]}"
        return {int(k): v for k, v in self.call(body)["steps"][-1]["displays"].items()}


class Detector:
    """SUMO induction loop -> VISSIM DetectorInput (VISSIM units: ft, mph) for one 0.1 s tick."""

    def __init__(self):
        self.entry, self.last_occ = None, 0.0

    def read(self, traci, det_id, t):
        il = traci.inductionloop
        data = il.getVehicleData(det_id)
        fe = sum(1 for d in data if d[2] > t - DT - 1e-9)
        re_ = sum(1 for d in data if d[3] >= 0)
        occupied = il.getLastStepVehicleNumber(det_id) > 0
        if fe:
            self.entry = max(d[2] for d in data)
        if occupied:
            occ, hw = t - self.entry, 0.0
            self.last_occ = t
        else:
            if re_:
                self.last_occ = t
            occ, hw = 0.0, t - self.last_occ
        ln = il.getLastStepMeanLength(det_id)
        return {"front_ends": fe, "rear_ends": re_, "occupancy": occ, "headway": hw,
                "occup_rate": il.getLastStepOccupancy(det_id) / 100.0,
                "velocity": max(il.getLastStepMeanSpeed(det_id), 0.0) / MPH, "veh_length": max(ln, 0.0) / FT}


def load_rs():
    spec = importlib.util.spec_from_file_location("rs", os.path.join(HERE, "run_signalized.py"))
    rs = importlib.util.module_from_spec(spec); spec.loader.exec_module(rs)
    return rs


def vissim_states(seed):  # same as replay.py
    ev = sorted((round(float(r["t"]) * 10), int(r["sg"]), r["state"].upper())
                for r in csv.DictReader(open(os.path.join(REF, f"sigon_seed{seed}_sg.csv"))))
    cur, out, i = {}, [], 0
    for n in range(1, N + 1):
        while i < len(ev) and ev[i][0] <= n:
            cur[ev[i][1]] = ev[i][2]; i += 1
        out.append(dict(cur))
    return out


def run_seed(seed, rs, exe, sumo_exe):
    import traci
    net = os.path.join(SR, "sig_stop.net.xml")
    groups = [int(x) for x in re.search(r'key="vissim.linkGroups" value="([^"]*)"', open(net).read()).group(1).split()]
    timings, ports, pua_path, _ = rs.load_inpx(rs.DEFAULT_INPX)
    head = json.dumps({"vap_source": rs.read_text(rs.DEFAULT_VAP), "pua_source": rs.read_text(pua_path),
                       "config": {"timings": {str(k): {"amber": v.amber, "red_amber": v.red_amber, "min_green": v.min_green,
                                                       "min_red": v.min_red} for k, v in timings.items()},
                                  "detectors": ports}})[:-1]  # drop the closing brace, steps are appended
    if exe == "py":  # in-process mirror of vap_runtime.rs (run_signalized.VapRuntime): stateful, linear time
        program, pua = rs.parse_vap(rs.read_text(rs.DEFAULT_VAP)), rs.parse_pua(rs.read_text(pua_path))
        rt = rs.VapRuntime(program, pua, timings, ports)
        loop = type("PyLoop", (), {"step": lambda self, inp: rt.step({p: rs.DetectorInput(**d) for p, d in inp.items()})[1]})()
    else:
        loop = Loop(head, lambda body: engine_call(exe, body))
    add = os.path.join(SR, "add01.xml")
    # the stock add file also holds a SaveTLSStates event writing tls.xml; drop it, keep the loops
    clean = os.path.join(SR, f"add_cl_s{seed}.xml")
    open(clean, "w").write("".join(l for l in open(add) if "timedEvent" not in l))
    traci.start([sumo_exe, "-n", net, "-r", os.path.join(SR, f"replay_s{seed}_stop.rou.xml"), "-a", clean,
                 "--step-length", "0.1", "--seed", str(seed), "--no-step-log", "true", "--no-warnings", "true",
                 "--error-log", os.path.join(SR, f"cl_err_s{seed}.txt")],
                label=f"cl{seed}")
    dets = {p: Detector() for p in ports}
    sim, imp, cmd, full = [], [], [], []
    # tick 1 shows the state set before the first engine reply; start from VISSIM's initial displays (all-red at 0.1 s)
    v0 = vissim_states(seed)[0]
    traci.trafficlight.setRedYellowGreenState("1", "".join({"GREEN": "G", "AMBER": "y", "RED": "r", "REDAMBER": "u"}[v0[g]] for g in groups))
    try:
        for n in range(1, N + 1):
            traci.simulationStep()
            t = round(n * DT, 6)
            # state seen at tick n = state set after tick n-1 (see module docstring)
            st = traci.trafficlight.getRedYellowGreenState("1")
            sim.append({g: CHAR_NAME[st[i]] for i, g in enumerate(groups)})
            inputs = {p: dets[p].read(traci, f"det_{p}", t) for p in ports}
            imp.append({q: v['front_ends'] for q, v in inputs.items()}); full.append(inputs)
            disp = loop.step(inputs)
            traci.trafficlight.setRedYellowGreenState("1", state_string(groups, disp))
            cmd.append({g: CHAR_NAME[state_string(groups, disp)[i]] for i, g in enumerate(groups)})  # engine's tick-n answer
    except Exception:
        print(f"seed {seed}: SUMO connection lost at tick {n}", flush=True)
        raise
    finally:
        try:
            traci.close()
        except Exception:
            pass
    json.dump(full, open(os.path.join(SR, f"cl_inputs_s{seed}.json"), "w"))
    return sim, imp, cmd


def self_test():
    groups = [1, 4, 4, 7, 2, 2, 5, 8, 8, 3, 6, 6]  # vissim.linkGroups of sig_stop.net.xml
    for g in range(1, 9):  # one SG green, the others red: exactly its links turn 'G'
        disp = {k: ("Green" if k == g else "Red") for k in range(1, 9)}
        s = state_string(groups, disp)
        assert s == "".join("G" if x == g else "r" for x in groups), (g, s)
    disp = {1: "Amber", 2: "RedAmber", 3: "GreenFlashing", 4: "OffRed", 5: "Green", 6: "Red", 7: "Amber", 8: "Red"}
    assert state_string(groups, disp) == "yrryuuGrrgrr", state_string(groups, disp)
    # mock engine through Loop: replies with a growing steps list; Loop must return the last step
    def mock(body):
        n = body.count('"read_vars"')
        return {"steps": [{"displays": {str(g): "Green" if (n % 2) else "Red" for g in range(1, 9)}} for _ in range(n)]}
    lp = Loop('{"x":1', mock)
    assert set(lp.step({11: {}}).values()) == {"Green"} and set(lp.step({}).values()) == {"Red"}
    vis = [{1: "GREEN"}] * 5 + [{1: "RED"}] * 5
    assert equality(vis, vis) == 1.0 and equality([{1: "GREEN"}] * 10, vis) == 0.0
    ev = vap_events(vis)
    assert ev == [(6, 1, "RED")] and count_matched(ev, [(8, 1, "RED")]) == 1 and count_matched(ev, [(8, 1, "AMBER")]) == 0
    print("self-test ok")


def diagnose(seed, sim, cmd, imp, vis):
    """max event offset (s), first diverging tick of the engine answer (1-tick loop delay removed),
    and SUMO-vs-VISSIM detector impulse times (paired in order per port) up to that tick."""
    sev = vap_events(sim)
    offs = [min((abs(n2 - n) for n2, g2, s2 in sev if (g2, s2) == (g, s)), default=None) for n, g, s in vap_events(vis)]
    print(f"seed {seed}: max_offset={max(o for o in offs if o is not None) / 10:.1f}s unmatched_any={offs.count(None)}")
    first = next((n for n in range(len(vis)) if any(cmd[n].get(g) != vis[n][g] for g in vis[n])), None)
    if first is None:
        print(f"seed {seed}: no divergence of the engine answer")
    else:
        print(f"seed {seed}: first_diff tick={first + 1} t={(first + 1) / 10:.1f}s",
              {g: (cmd[first].get(g), vis[first][g]) for g in vis[first] if cmd[first].get(g) != vis[first][g]})
    vi = {}
    for r in csv.DictReader(open(os.path.join(REF, f"sigon_seed{seed}_det.csv"))):
        if int(r["Impulse"]):
            vi.setdefault(int(r["PortNo"]), []).append(round(float(r["t"]) * 10))
    si = {}
    for n, row in enumerate(imp):
        for q, v in row.items():
            if v:
                si.setdefault(q, []).append(n + 1)
    lim = first + 1 if first is not None else len(imp)
    print(f"seed {seed}: impulses up to tick {lim}: SUMO={ {q: [x for x in v if x <= lim] for q, v in sorted(si.items())} }"
          f" VISSIM={ {q: [x for x in v if x <= lim] for q, v in sorted(vi.items())} }")
    d = [a - b for q in vi for a, b in zip(si.get(q, []), vi[q])]
    print(f"seed {seed}: impulses SUMO={sum(map(len, si.values()))} VISSIM={sum(map(len, vi.values()))}; "
          f"in-order pair offset (SUMO-VISSIM, s) min={min(d) / 10:.1f} max={max(d) / 10:.1f} "
          f"mean|d|={sum(map(abs, d)) / len(d) / 10:.2f}")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--seeds", type=int, nargs="*", default=[1, 2, 3])
    ap.add_argument("--engine", default="py", help="'py' (default, in-process VapRuntime) or path to vissim-engine "
                    "(stateless CLI, replays all steps each tick: ~20+ min per seed)")
    ap.add_argument("--sumo", default=os.path.join(SR, "sumo.exe"))
    ap.add_argument("--self-test", action="store_true")
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    rs = load_rs()
    lines = []
    for seed in a.seeds:
        (sim, imp, cmd), vis = run_seed(seed, rs, a.engine, a.sumo), vissim_states(seed)
        json.dump({"imp": imp, "cmd": cmd, "sim": sim}, open(os.path.join(SR, f"cl_dump_s{seed}.json"), "w"))
        print(f"seed {seed}: engine-answer(tick n) vs VISSIM(tick n): eq={100 * equality(cmd, vis):.1f}%"
              f" | SUMO state shifted -1 tick: eq={100 * equality(sim[1:] + sim[-1:], vis):.1f}%", flush=True)
        ve = vap_events(vis)
        lines.append(f"seed {seed}: eq={100 * equality(sim, vis):.1f}% events={count_matched(ve, vap_events(sim))}/{len(ve)}")
        print(lines[-1], flush=True)
        diagnose(seed, sim, cmd, imp, vis)


if __name__ == "__main__":
    main()
