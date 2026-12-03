"""VAP closed loop with interpolated vehicle-position detectors (variant of vap_closed_loop.py).

Same loop as vap_closed_loop.py (VAP mirror, TLS "1", seeds, 3300 ticks, scoring against sigon_seed{N}_sg.csv), but the
VAP DetectorInput is not taken from SUMO induction loops. Every 0.1 s tick the front/rear position of each vehicle that
travelled on the detector's lane is read via TraCI (odometer + offset, so it stays valid past the lane end), the
crossing times of the detector's pos / pos+length (from Project1.inpx) are interpolated linearly inside the tick and the
fields are built the way VISSIM logs them in sigon_seed{N}_det.csv:
  occupancy = t - entry while occupied, 0 in the rear-end tick; headway = t - rear crossing when free;
  occup_rate = exp. smoothed (0.25, smthFactIncr/Decr) fraction of the tick occupied; velocity/veh_length (mph/ft) of the
  vehicle(s) on the detector during the tick, 0 when empty.
Usage: vap_closed_loop_interp.py [--seeds 1 2 3] [--engine py|EXE] [--self-test]
"""
import argparse, csv, os, sys
import xml.etree.ElementTree as ET

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import vap_closed_loop as vcl
from vap_closed_loop import DT, FT, MPH, N, REF, SR

OLD = {1: 36.4, 2: 22.4, 3: 56.1}  # vap_closed_loop_verdict.md
SMOOTH = 0.25  # detector smthFactIncr = smthFactDecr in Project1.inpx
_GEO = {}  # port -> (lane id, pos, length); filled from the .inpx
_TRACK = {}  # port -> Tracker


def load_geo(inpx, sc="1"):
    out = {}
    for d in ET.parse(inpx).getroot().iter("detector"):
        if d.get("sc") == sc and d.get("portNo") not in (None, "0"):
            link, lane = d.get("lane").split()
            out[int(d.get("portNo"))] = (f"{link}_{int(lane) - 1}", float(d.get("pos")), float(d.get("length")))
    return out


class Tracker:
    """One detector: vehicle id -> [offset(front = odometer + offset), prev front, entry time or None]."""

    def __init__(self, lane, pos, length):
        self.lane, self.pos, self.end = lane, pos, pos + length
        self.veh, self.done, self.entry, self.last_occ, self.rate = {}, set(), None, 0.0, 0.0

    def read(self, tc, t):
        t0 = t - DT
        for vid in tc.lane.getLastStepVehicleIDs(self.lane):
            if vid not in self.veh and vid not in self.done:
                self.veh[vid] = [tc.vehicle.getLanePosition(vid) - tc.vehicle.getDistance(vid), None, None, None]
        fe, re_, busy, spd, ln, occ_t = 0, 0, False, [], [], 0.0
        for vid in list(self.veh):
            v = self.veh[vid]
            try:
                front, vl, sp = tc.vehicle.getDistance(vid) + v[0], tc.vehicle.getLength(vid), tc.vehicle.getSpeed(vid)
            except Exception:  # left the simulation: treat as rear end now
                front, vl, sp = None, 0.0, 0.0
            gone = front is None
            if gone:
                front = v[1] if v[1] is not None else 0.0
            rear = front - vl
            prev, rprev = v[1], (v[1] - vl if v[1] is not None else None)
            if v[2] is None and front >= self.pos:  # front crossing, linear inside the tick
                v[2] = t0 + (self.pos - prev) / (front - prev) * DT if prev is not None and front > prev and prev < self.pos else t0
                fe += 1
                self.entry = max(self.entry or v[2], v[2])
            if v[2] is None:
                v[1] = front
                if gone:
                    self.done.add(vid); del self.veh[vid]
                continue
            if gone or rear >= self.end:  # rear crossing
                tr = t if gone else (t0 + (self.end - rprev) / (rear - rprev) * DT if rprev is not None and rear > rprev and rprev < self.end else t0)
                re_ += 1
                self.last_occ = tr
                occ_t += max(0.0, tr - max(v[2], t0))
                spd.append(sp); ln.append(vl)
                self.done.add(vid); del self.veh[vid]
                continue
            busy = True
            occ_t += t - max(v[2], t0)
            spd.append(sp); ln.append(vl)
            v[1] = front
        frac = min(occ_t / DT, 1.0)
        self.rate += SMOOTH * (frac - self.rate)
        if busy:
            occ, hw = t - self.entry, 0.0
            self.last_occ = t
        else:
            occ, hw = 0.0, t - self.last_occ
        n = len(spd)
        return {"front_ends": fe, "rear_ends": re_, "occupancy": occ, "headway": hw, "occup_rate": self.rate,
                "velocity": (sum(spd) / n) / MPH if n else 0.0, "veh_length": (sum(ln) / n) / FT if n else 0.0}


class InterpDetector:
    """Drop-in for vap_closed_loop.Detector: read(traci, 'det_<port>', t)."""

    def read(self, traci, det_id, t):
        p = int(det_id.split("_")[1])
        if p not in _TRACK:
            _TRACK[p] = Tracker(*_GEO[p])
        return _TRACK[p].read(traci, t)


def vissim_impulses(seed):
    c = 0
    for r in csv.DictReader(open(os.path.join(REF, f"sigon_seed{seed}_det.csv"))):
        c += int(r["Impulse"])
    return c


def first_diff(cmd, vis):
    return next((n + 1 for n in range(len(vis)) if any(cmd[n].get(g) != vis[n][g] for g in vis[n])), None)


def self_test():
    vcl.self_test()

    class FakeTC:  # one vehicle, 5 m long, 10 m/s on lane L; detector pos 10 len 2 => front at 10 at t=1.0+, rear at 12 at 1.7
        class _L:
            ids = ["a"]
            def getLastStepVehicleIDs(self, l): return list(self.ids)
        class _V:
            t = 0.0
            def getLanePosition(self, v): return 10 * self.t
            def getDistance(self, v): return 10 * self.t
            def getLength(self, v): return 5.0
            def getSpeed(self, v): return 10.0
        lane, vehicle = _L(), _V()
    tc, tr, out = FakeTC(), Tracker("L", 10.5, 2.0), []
    for n in range(1, 25):
        tc.vehicle.t = round(n * DT, 6)
        out.append(tr.read(tc, round(n * DT, 6)))
    # front reaches 10.5 at t=1.05 (tick 11, entry interpolated), rear (front-5) reaches 12.5 at t=1.75 (tick 18)
    assert [i + 1 for i, o in enumerate(out) if o["front_ends"]] == [11], out[10]
    assert abs(out[10]["occupancy"] - 0.05) < 1e-9 and out[10]["velocity"] == 10.0 / MPH
    assert [i + 1 for i, o in enumerate(out) if o["rear_ends"]] == [18]
    assert out[17]["occupancy"] == 0.0 and abs(out[17]["headway"] - 0.05) < 1e-9
    assert out[16]["occupancy"] > 0.0 and out[19]["velocity"] == 0.0 and abs(out[19]["headway"] - 0.25) < 1e-9
    assert abs(out[10]["occup_rate"] - SMOOTH * 0.5) < 1e-9
    print("self-test (interp) ok")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--seeds", type=int, nargs="*", default=[1, 2, 3])
    ap.add_argument("--engine", default="py")
    ap.add_argument("--sumo", default=os.path.join(SR, "sumo.exe"))
    ap.add_argument("--self-test", action="store_true")
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    rs = vcl.load_rs()
    _GEO.update(load_geo(rs.DEFAULT_INPX))
    vcl.Detector = InterpDetector  # run_seed builds `Detector()` per port from the module global
    for seed in a.seeds:
        _TRACK.clear()
        sim, imp, cmd = vcl.run_seed(seed, rs, a.engine, a.sumo)
        vis = vcl.vissim_states(seed)
        eq = 100 * vcl.equality(sim, vis)
        ve = vcl.vap_events(vis)
        si, vi = sum(sum(r.values()) for r in imp), vissim_impulses(seed)
        print(f"seed {seed}: eq={eq:.1f}% (old {OLD.get(seed, float('nan'))}%) impulses SUMO={si} VISSIM={vi} "
              f"({100 * (si - vi) / vi:+.1f}%) events={vcl.count_matched(ve, vcl.vap_events(sim), win=10)}/{len(ve)}"
              f" ({'ok' if eq > OLD.get(seed, 0) and abs(si - vi) <= 0.1 * vi else 'not ok'})", flush=True)
        if eq < 90:
            ft = first_diff(cmd, vis)
            print(f"seed {seed}: first diverging tick (engine answer) = {ft}", flush=True)


if __name__ == "__main__":
    main()
