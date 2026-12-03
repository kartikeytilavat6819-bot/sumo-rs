"""Controlled moving-leader car-following test: VISSIM (COM) vs the Rust SUMO engine, W74 and FullModel.

One 2 km single-lane link, no signals, no other traffic (all Project1 vehicle inputs set to 0; the link and the vehicle
type "Car" 100 come from a temp copy of Project1.inpx). A scripted leader (cruise 50 km/h, brake to 20 km/h at -2 m/s^2,
hold 10 s, accelerate to 50 km/h at +1.5 m/s^2, hard stop at -5 m/s^2, rest 15 s) and one follower inserted 40 m
(front to front) behind it, both at 50 km/h. VISSIM: the leader's Speed/DesSpeed are overwritten every 0.1 s step.
SUMO: the same leader is replayed over TraCI with `setSpeed` (speed mode 0) chosen each step so that the leader's lane
position equals the VISSIM leader position (no drift); the follower is a Wiedemann vType with vissimW74=true
("w74"), or additionally vissimW74FullModel=true ("full"). "Rust engine step path" = the Rust `sumo.exe` stepping
at 0.1 s (the vissim-engine CLI has no car-following endpoint, docs/engine-api.md).

Per phase (cruise, brake, hold, accelerate, stop): RMSE of follower speed, bumper gap and acceleration (finite
difference of speed over 0.1 s, the same definition for every source) of each variant against VISSIM, pooled over the
seeds (seed n of SUMO is compared with seed n of VISSIM; the random streams are not shared). Also prints collisions
(gap < 0 or SUMO's own report; must be 0) and the minimum gap per source, and whether some variant has gap RMSE < 3 m in
every phase. Units: the COM interface of this project returns ft and mph; converted here and checked against the
leader's speed.

Usage: python tools/vissim/follow_leader_oracle.py --seeds 1 2 3 [--refresh] [--workdir DIR]
       python tools/vissim/follow_leader_oracle.py --self-test
VISSIM runs are cached as JSON in the workdir (delete or --refresh to redo). If VISSIM COM is unavailable and no cache
exists, only the self-test runs.
"""
import argparse, json, math, os, shutil, socket, subprocess, sys, tempfile, time

OC = os.path.join(os.environ.get("TEMP", "."), "opencode")
DEFAULTS = dict(
    sumo=r"C:\Users\karti\sumo-rs-target\debug\sumo.exe",
    netconvert=r"C:\Users\karti\sumo-rs-target\debug\netconvert.exe",
    inpx=r"D:\PROJECT1VISSIM\Project1.inpx",
    workdir=os.path.join(OC, "follow_leader_oracle"),
    progid="Vissim.Vissim.25",
)
FT, MPH, DT = 0.3048, 0.44704, 0.1
V0, V_LOW = 50 / 3.6, 20 / 3.6
LEAD_X, GAP0, LINK = 100.0, 40.0, 9001     # leader front position (m), front-to-front spacing (m), VISSIM link no
PHASES = ("cruise", "brake", "hold", "accelerate", "stop")
W74_PARAMS = {"vissimW74": "true", "w74ax": "2.0", "w74bxAdd": "2.0", "w74bxMult": "3.0"}   # as in build_scenario.py
VARIANTS = (("w74", {}), ("full", {"vissimW74FullModel": "true"}))
SPEC_GAP_RMSE = 3.0


# ------------------------------------------------------------------ leader profile and phase statistics (pure)

def leader_profile(cruise=30.0, a_brake=2.0, hold=10.0, a_acc=1.5, a_stop=5.0, tail=15.0):
    """-> (v(t) in m/s, [(phase, t0, t1)]); phases are contiguous, the last one is closed at t_end."""
    t1 = cruise
    t2 = t1 + (V0 - V_LOW) / a_brake
    t3 = t2 + hold
    t4 = t3 + (V0 - V_LOW) / a_acc
    t5 = t4 + V0 / a_stop
    t_end = t5 + tail

    def v(t):
        if t < t1: return V0
        if t < t2: return V0 - a_brake * (t - t1)
        if t < t3: return V_LOW
        if t < t4: return V_LOW + a_acc * (t - t3)
        if t < t5: return V0 - a_stop * (t - t4)
        return 0.0
    return v, list(zip(PHASES, (0.0, t1, t2, t3, t4), (t1, t2, t3, t4, t_end)))


def phase_of(t, phases):
    for name, t0, t1 in phases:
        if t0 - 1e-9 <= t < t1 - 1e-9:
            return name
    return phases[-1][0] if t <= phases[-1][2] + 1e-9 and t >= phases[-1][1] - 1e-9 else None


def phase_sse(times, sim, ref, phases):
    """{phase: [sum of squared error, n]}; samples where either series is NaN are skipped."""
    out = {p[0]: [0.0, 0] for p in phases}
    for t, s, r in zip(times, sim, ref):
        ph = phase_of(t, phases)
        if ph is None or math.isnan(s) or math.isnan(r):
            continue
        out[ph][0] += (s - r) ** 2
        out[ph][1] += 1
    return out


def merge_sse(a, b):
    for k, (s, n) in b.items():
        a.setdefault(k, [0.0, 0])
        a[k][0] += s
        a[k][1] += n
    return a


def rmse(sse_n):
    return math.sqrt(sse_n[0] / sse_n[1]) if sse_n[1] else float("nan")


def series(rows, lead_len, dt=DT):
    """rows [t, lead_pos, lead_v, fol_pos, fol_v] (m, m/s) -> (follower speed, bumper gap, acceleration)."""
    v = [r[4] for r in rows]
    gap = [r[1] - lead_len - r[3] for r in rows]
    acc = [float("nan")] + [(v[i] - v[i - 1]) / dt for i in range(1, len(v))]
    return v, gap, acc


def collision_events(flags):
    """number of maximal runs of True."""
    return sum(1 for i, f in enumerate(flags) if f and (i == 0 or not flags[i - 1]))


# ------------------------------------------------------------------ VISSIM (COM)

def run_vissim(seed, args):
    import win32com.client
    t_end = leader_profile()[1][-1][2]
    n_steps = int(round(t_end / DT))
    v_prof = leader_profile()[0]
    tmp = tempfile.mkdtemp(prefix="fl_oracle_")
    inpx = os.path.join(tmp, "p.inpx")
    shutil.copyfile(args.inpx, inpx)            # never load the project in place
    for attempt in range(12):                   # another agent may hold the single VISSIM licence/instance
        try:
            vis = win32com.client.DispatchEx(args.progid)
            break
        except Exception:
            if attempt == 11:
                raise
            time.sleep(30)
    try:
        vis.LoadNet(inpx, False)
        net = vis.Net
        for c in net.SignalControllers:
            c.SetAttValue("Active", False)
        for vi in net.VehicleInputs:
            vi.SetAttValue("Volume(1)", 0)      # no other traffic
        lk = net.Links.AddLink(LINK, "LINESTRING(0 0, 2000 0)", [3.5])
        try:
            lk.SetAttValue("BehaviorType", 1)   # Urban (motorized), the Project1 W74 behaviour
        except Exception as e:
            print("note: link BehaviorType not set (%s)" % str(e)[:60], file=sys.stderr)
        sim = vis.Simulation
        sim.SetAttValue("SimRes", int(round(1 / DT)))
        sim.SetAttValue("SimPeriod", int(t_end) + 60)
        sim.SetAttValue("RandSeed", seed)
        sim.SetAttValue("UseMaxSimSpeed", True)
        sim.RunSingleStep()                     # vehicles can only be added once the simulation has started
        vms = V0 / MPH
        lead = net.Vehicles.AddVehicleAtLinkPosition(100, LINK, 1, LEAD_X / FT, vms, True)
        fol = net.Vehicles.AddVehicleAtLinkPosition(100, LINK, 1, (LEAD_X - GAP0) / FT, vms, True)
        for ve in (lead, fol):
            ve.SetAttValue("Speed", vms)
        lead_len = float(lead.AttValue("Length")) * FT
        fol_len = float(fol.AttValue("Length")) * FT

        def read():
            return [float(lead.AttValue("Pos")) * FT, float(lead.AttValue("Speed")) * MPH,
                    float(fol.AttValue("Pos")) * FT, float(fol.AttValue("Speed")) * MPH]
        rows = [[0.0] + read()]
        warned = False
        for k in range(1, n_steps + 1):
            lead.SetAttValue("Speed", v_prof((k - 1) * DT) / MPH)
            lead.SetAttValue("DesSpeed", v_prof(k * DT) / MPH)
            sim.RunSingleStep()
            if net.Vehicles.Count != 2:
                extra = [(ve.AttValue("No"), str(ve.AttValue("Lane")), str(ve.AttValue("VehType")))
                         for ve in net.Vehicles if ve.AttValue("No") not in (lead.AttValue("No"), fol.AttValue("No"))]
                if any(l.startswith("%d-" % LINK) for _, l, _ in extra):
                    raise RuntimeError("VISSIM step %d: foreign vehicle on the test link %s" % (k, extra))
                if k == 1 or net.Vehicles.Count > 2 + 0 and not warned:
                    print("note: step %d: vehicles elsewhere in the net (other links, no interaction): %s" % (k, extra),
                          file=sys.stderr)
                    warned = True
            rows.append([round(k * DT, 3)] + read())
        # unit check: the leader's distance must match its speed integral (guards the ft/mph assumption)
        dist = rows[-1][1] - rows[0][1]
        integ = sum(r[2] for r in rows[1:]) * DT
        if abs(dist - integ) > 0.03 * integ:
            raise RuntimeError("VISSIM unit check failed: leader moved %.1f m, speed integral %.1f m" % (dist, integ))
        rows = [[r[0], r[1], r[2], r[3], r[4]] for r in rows]
        return dict(seed=seed, lead_len=lead_len, fol_len=fol_len, rows=rows)
    finally:
        try:
            vis.Simulation.Stop()
        except Exception:
            pass
        try:
            vis.Exit()
        except Exception:
            pass
        shutil.rmtree(tmp, ignore_errors=True)


def load_vissim(seed, args):
    path = os.path.join(args.workdir, "vissim_seed%d.json" % seed)
    if os.path.exists(path) and not args.refresh:
        with open(path) as fh:
            return json.load(fh)
    data = run_vissim(seed, args)
    with open(path, "w") as fh:
        json.dump(data, fh)
    return data


# ------------------------------------------------------------------ SUMO (TraCI)

def make_net(args):
    net = os.path.join(args.workdir, "fl.net.xml")
    if not os.path.exists(net):
        with open(os.path.join(args.workdir, "fl.nod.xml"), "w") as fh:
            fh.write('<nodes><node id="A" x="0" y="0"/><node id="B" x="2000" y="0"/></nodes>')
        with open(os.path.join(args.workdir, "fl.edg.xml"), "w") as fh:
            fh.write('<edges><edge id="e" from="A" to="B" numLanes="1" speed="25"/></edges>')
        subprocess.run([args.netconvert, "-n", os.path.join(args.workdir, "fl.nod.xml"), "-e",
                        os.path.join(args.workdir, "fl.edg.xml"), "-o", net, "--no-turnarounds"],
                       check=True, capture_output=True)
    return net


def write_routes(path, vis, extra):
    r0 = vis["rows"][0]
    follower_params = "".join('<param key="%s" value="%s"/>' % kv for kv in {**W74_PARAMS, **extra}.items())
    with open(path, "w") as fh:
        fh.write(
            '<routes>\n'
            '<vType id="L" length="%.4f" accel="9" decel="9" emergencyDecel="9" speedFactor="1" maxSpeed="%.5f" '
            'carFollowModel="Wiedemann"/>\n'
            '<vType id="F" length="%.4f" accel="2.136" speedFactor="1" maxSpeed="%.5f" carFollowModel="Wiedemann">'
            '%s</vType>\n'
            '<route id="r" edges="e"/>\n'
            '<vehicle id="lead" type="L" route="r" depart="0" departPos="%.4f" departSpeed="%.5f"/>\n'
            '<vehicle id="fol" type="F" route="r" depart="0" departPos="%.4f" departSpeed="%.5f"/>\n'
            '</routes>\n' % (vis["lead_len"], V0, vis["fol_len"], V0, follower_params, r0[1], r0[2], r0[3], r0[4]))


def run_sumo(vis, tag, extra, seed, args, net):
    import traci
    rou = os.path.join(args.workdir, "fl_%s_s%d.rou.xml" % (tag, seed))
    write_routes(rou, vis, extra)
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        port = s.getsockname()[1]
    log = open(os.path.join(args.workdir, "sumo_%s_s%d.log" % (tag, seed)), "w")
    p = subprocess.Popen([args.sumo, "-n", net, "-r", rou, "--remote-port", str(port), "--step-length", str(DT),
                          "--seed", str(seed), "--no-step-log", "--collision.action", "warn"],
                         stdout=log, stderr=log)
    rows, flags, lead_err = [], [], 0.0
    conn = None
    try:
        conn = traci.connect(port, numRetries=200, proc=p)
        conn.simulationStep()                           # inserts both vehicles: state at t = 0
        conn.vehicle.setSpeedMode("lead", 0)
        for k, ref in enumerate(vis["rows"]):
            if k:
                lp = conn.vehicle.getLanePosition("lead")
                conn.vehicle.setSpeed("lead", (ref[1] - lp) / DT)   # SUMO moves x += v*dt: lands on the VISSIM position
                conn.simulationStep()
            lead_pos = conn.vehicle.getLanePosition("lead")
            lead_err = max(lead_err, abs(lead_pos - ref[1]))
            fp, fv = conn.vehicle.getLanePosition("fol"), conn.vehicle.getSpeed("fol")
            try:
                hit = conn.simulation.getCollidingVehiclesNumber() > 0
            except Exception:
                hit = False
            flags.append(hit or lead_pos - vis["lead_len"] - fp < 0)
            rows.append([ref[0], lead_pos, conn.vehicle.getSpeed("lead"), fp, fv])
    finally:
        if conn is not None:
            try:
                conn.close()
            except Exception:
                pass
        try:
            p.wait(timeout=20)
        except Exception:
            p.kill()
        log.close()
    return rows, collision_events(flags), lead_err


# ------------------------------------------------------------------ report

def self_test():
    v, ph = leader_profile()
    t = [i * DT for i in range(int(round(ph[-1][2] / DT)) + 1)]
    assert [p[0] for p in ph] == list(PHASES)
    assert all(abs(a[2] - b[1]) < 1e-12 for a, b in zip(ph, ph[1:])), "phases not contiguous"
    assert abs(v(ph[1][2]) - V_LOW) < 1e-9 and abs(v(ph[3][2]) - V0) < 1e-9 and v(ph[-1][2]) == 0.0
    assert abs(ph[1][2] - ph[1][1] - (V0 - V_LOW) / 2.0) < 1e-12           # brake at -2 m/s^2
    assert abs(ph[3][2] - ph[3][1] - (V0 - V_LOW) / 1.5) < 1e-12           # accelerate at +1.5 m/s^2
    assert [phase_of(x, ph) for x in (0.0, 29.95, 30.0, ph[-1][2])] == ["cruise", "cruise", "brake", "stop"]
    ref = [10.0] * len(t)
    # constant offset 2 -> RMSE 2 in every phase
    o = phase_sse(t, [x + 2 for x in ref], ref, ph)
    assert all(abs(rmse(o[p]) - 2) < 1e-12 for p in PHASES) and sum(o[p][1] for p in PHASES) == len(t)
    # error only inside "hold": other phases 0, hold exactly 3
    sim = [13.0 if phase_of(x, ph) == "hold" else 10.0 for x in t]
    o = phase_sse(t, sim, ref, ph)
    assert [rmse(o[p]) for p in PHASES] == [0.0, 0.0, 3.0, 0.0, 0.0]
    # NaN samples skipped; pooling two runs = RMSE of the concatenation
    nan = float("nan")
    a = phase_sse([0.0, 0.1], [1.0, nan], [0.0, 0.0], ph)
    b = phase_sse([0.0, 0.1], [3.0, 3.0], [0.0, 0.0], ph)
    assert a["cruise"] == [1.0, 1] and abs(rmse(merge_sse(a, b)["cruise"]) - math.sqrt((1 + 9 + 9) / 3)) < 1e-12
    assert math.isnan(rmse(phase_sse([], [], [], ph)["hold"]))
    # series(): gap = lead rear - follower front, acceleration = speed difference
    v_, g_, a_ = series([[0, 50, 10, 30, 10], [0.1, 51, 10, 31, 11]], 4.5)
    assert g_ == [15.5, 15.5] and math.isnan(a_[0]) and abs(a_[1] - 10.0) < 1e-9 and v_ == [10, 11]
    assert collision_events([False, True, True, False, True]) == 2
    print("self-test ok")


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--seeds", type=int, nargs="+", default=[1, 2, 3])
    ap.add_argument("--self-test", action="store_true")
    ap.add_argument("--refresh", action="store_true", help="rerun VISSIM even if cached")
    for k, v in DEFAULTS.items():
        ap.add_argument("--" + k, default=v)
    args = ap.parse_args()
    self_test()
    if args.self_test:
        return 0
    os.makedirs(args.workdir, exist_ok=True)
    phases = leader_profile()[1]
    vis = {}
    try:
        for s in args.seeds:
            vis[s] = load_vissim(s, args)
    except Exception as e:                       # COM missing, VISSIM not licensed/installed, unit check, ...
        print("VISSIM COM unavailable or failed (%s: %s); only the self-test was run." % (type(e).__name__, str(e)[:200]))
        return 2
    net = make_net(args)
    srcs = [("vissim", None)] + [(t, x) for t, x in VARIANTS]
    data = {t: {} for t, _ in srcs}              # tag -> seed -> (series tuple, collisions, min gap, lead err)
    for s in args.seeds:
        d = vis[s]
        sr = series(d["rows"], d["lead_len"])
        flags = [g < 0 for g in sr[1]]
        data["vissim"][s] = (sr, collision_events(flags), min(sr[1]), 0.0)
        for tag, extra in VARIANTS:
            rows, col, lerr = run_sumo(d, tag, extra, s, args, net)
            sr = series(rows, d["lead_len"])
            data[tag][s] = (sr, col, min(sr[1]), lerr)
    times = [r[0] for r in vis[args.seeds[0]]["rows"]]
    print("lengths (m): " + ", ".join("seed %d lead %.2f follower %.2f" % (s, vis[s]["lead_len"], vis[s]["fol_len"])
                                      for s in args.seeds))
    print("\n| variant | phase | n | speed RMSE m/s | gap RMSE m | accel RMSE m/s^2 |\n|---|---|---|---|---|---|")
    worst, passing = {}, []
    for tag, _ in VARIANTS:
        acc = [{}, {}, {}]
        for s in args.seeds:
            for i in range(3):
                merge_sse(acc[i], phase_sse(times, data[tag][s][0][i], data["vissim"][s][0][i], phases))
        for p in PHASES:
            print("| %s | %s | %d | %.3f | %.2f | %.3f |" % (tag, p, acc[1][p][1], rmse(acc[0][p]), rmse(acc[1][p]),
                                                           rmse(acc[2][p])))
        gap_by_phase = {p: rmse(acc[1][p]) for p in PHASES}
        worst[tag] = max(gap_by_phase.items(), key=lambda kv: kv[1])
        if all(x < SPEC_GAP_RMSE for x in gap_by_phase.values()):
            passing.append(tag)
    print("\n| source | collisions | min gap m | max leader position error m |\n|---|---|---|---|")
    for tag, _ in srcs:
        print("| %s | %d | %.2f | %.3f |" % (tag, sum(data[tag][s][1] for s in args.seeds),
                                             min(data[tag][s][2] for s in args.seeds),
                                             max(data[tag][s][3] for s in args.seeds)))
    if passing:
        print("\nTARGET MET: gap RMSE < %.0f m in every phase for: %s" % (SPEC_GAP_RMSE, ", ".join(passing)))
    else:
        tag, (ph, val) = min(worst.items(), key=lambda kv: kv[1][1])
        print("\nTARGET NOT MET: no variant has gap RMSE < %.0f m in every phase; best variant %s, largest error in "
              "phase '%s' (%.2f m)" % (SPEC_GAP_RMSE, tag, ph, val))
    return 0


if __name__ == "__main__":
    sys.exit(main())
