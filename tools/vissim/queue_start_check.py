"""Queue start-up per queue position: VISSIM vs SUMO secure-gap vs SUMO FullModel.

Queue event (queue_discharge_headway.md section 1): a car on one of the 8 signal-approach lanes that stands
(<0.1 m/s) >= 2 s, then exceeds 0.3 m/s. First start on a lane = position 1; position k = k-th standing car
behind it (standing at that moment, front-to-front <= 12 m). Delay = own start - position 1's start;
accel = (v(start+4 s) - v(start)) / 4 s.

  python tools/vissim/queue_start_check.py --seeds 1 2                  # run SUMO (--sumo) + print table
  python tools/vissim/queue_start_check.py --seeds 1 2 --reuse-before   # also print the stored "before" runs
  python tools/vissim/queue_start_check.py --self-test
"""
import argparse, csv, os, subprocess, tempfile, statistics as st
import xml.etree.ElementTree as ET

TMP = os.environ.get("TEMP", tempfile.gettempdir())
SCR = os.path.join(TMP, "opencode")
REF = os.environ.get("VISSIM_REF", os.path.join(SCR, "vissim_ref"))
SIG = os.environ.get("SIG_REPLAY", os.path.join(SCR, "sig_replay"))
FT, MPH = 0.3048, 0.44704
V0, V1 = 0.1, 0.3  # standing / moving thresholds m/s
APPR = {f"{l}_{i}" for l in (15, 16, 17, 18, 19, 20, 2, 3) for i in range(3)}


def load_vissim(seed):
    tr = {}
    for r in csv.DictReader(open(f"{REF}/sigon_seed{seed}_traj.csv")):
        if r["veh_type"] == "300":
            continue
        tr.setdefault((r["veh_no"], r["entry_time"]), []).append(
            (round(float(r["t"]) * 10), r["link"] + "_" + str(int(r["lane"].split("-")[1]) - 1),
             float(r["pos"]) * FT, float(r["speed"]) * MPH))
    return tr


def load_sumo(path):
    tr = {}
    for _, e in ET.iterparse(path, events=("end",)):
        if e.tag == "timestep":
            t = round(float(e.get("time")) * 10)
            for v in e.iter("vehicle"):
                if v.get("id").startswith("pt_"):
                    continue
                tr.setdefault(v.get("id"), []).append((t, v.get("lane"), float(v.get("pos")), float(v.get("speed"))))
            e.clear()
    return tr


def episodes(tr, tmin=301):
    ev = []
    for vid, rows in tr.items():
        rows = sorted(rows)
        stand = None
        for i, (t, lane, pos, v) in enumerate(rows):
            if v < V0:
                if stand is None or rows[stand][1] != lane:
                    stand = i
            elif v >= V1:
                if (stand is not None and lane in APPR and t - rows[stand][0] >= 20
                        and rows[stand][1] == lane and rows[stand][0] >= tmin - 1):
                    ev.append((t, lane, vid, pos, i, rows))
                stand = None
    return ev


def queues(tr, nq=5, tmin=301):
    bylane = {}
    for e in episodes(tr, tmin):
        bylane.setdefault(e[1], []).append(e)
    res = {k: [] for k in range(1, nq + 1)}  # position -> [(delay, accel)]
    for es in bylane.values():
        es.sort(key=lambda e: (e[0], str(e[2])))  # same order as the original scratch script on ties
        used = set()
        for e0 in es:
            if e0[2] in used:
                continue
            T0 = e0[0]
            cand = []
            for e in es:
                if e is e0 or e[2] in used or e[0] < T0 or e[0] - T0 > 80:
                    continue
                p = next(((r[2], r[3]) for r in e[5] if r[0] == T0), None)
                if p and p[1] < V0 and p[0] < e0[3] + 1:
                    cand.append((p[0], e))
            cand.sort(key=lambda x: -x[0])
            ch, last = [e0], e0[3]
            for p, e in cand:
                if last - p > 12:
                    break
                ch.append(e)
                last = p
            used.update(e[2] for e in ch)
            for k, e in enumerate(ch[:nq], 1):
                i, rows = e[4], e[5]
                tgt = e[0] + 40
                j = i
                while j < len(rows) and rows[j][0] < tgt:
                    j += 1
                if j >= len(rows) or rows[j][0] != tgt:
                    continue  # need a continuous 4 s on the same series
                res[k].append(((e[0] - T0) / 10.0, (rows[j][3] - rows[i][3]) / 4.0))
    return res


def med(x):
    return st.median(x) if x else float("nan")


def pooled(trs, **kw):
    allq = {k: [] for k in range(1, 6)}
    for tr in trs:
        for k, v in queues(tr, **kw).items():
            allq[k] += v
    return allq


def run_sumo(exe, rou_suffix, outdir, seeds):
    os.makedirs(outdir, exist_ok=True)
    for s in seeds:
        for f in ("det01.xml", "tls.xml"):
            if os.path.exists(f"{SIG}/{f}"):
                os.remove(f"{SIG}/{f}")
        with open(f"{outdir}/log{s}.txt", "w") as lg:
            subprocess.run([exe, "-n", "sig.net.xml", "-r", f"replay_s{s}{rou_suffix}.rou.xml", "-a", "add01.xml",
                            "--step-length", "0.1", "--end", "330.1", "--seed", str(s), "--no-step-log", "true",
                            "--fcd-output", f"{outdir}/fcd_s{s}.xml"], cwd=SIG, stdout=lg,
                           stderr=subprocess.STDOUT, check=True)
        for f in ("det01.xml", "tls.xml"):  # the add file writes these next to the net; park them with the run
            if os.path.exists(f"{SIG}/{f}"):
                os.replace(f"{SIG}/{f}", f"{outdir}/{f[:-4]}_s{s}.xml")


def table(cols):
    print("pos | " + " | ".join(f"{n} (n/delay s/accel m/s2)" for n, _ in cols))
    for k in range(1, 6):
        cells = [f"{len(q[k])}/{med([d for d, _ in q[k]]):.2f}/{med([a for _, a in q[k]]):.2f}" for _, q in cols]
        print(f"{k}   | " + " | ".join(cells))
    v = dict(cols).get("VISSIM")
    for n, q in cols:
        if n.startswith("FullModel") and v:
            for k in (2, 3):
                d = med([x for x, _ in q[k]]) - med([x for x, _ in v[k]])
                print(f"  {n} pos {k}: delay - VISSIM = {d:+.2f} s ({'OK' if abs(d) <= 0.8 else 'MISS'}, target |d| <= 0.8)")


def self_test():
    # Three cars queue on lane 15_0 (front-to-front 6 m), start at 40.0 / 41.2 / 42.4 s, accelerate 2 m/s2 for 4 s.
    p = os.path.join(tempfile.mkdtemp(), "fcd.xml")
    starts = {"a": (100.0, 40.0), "b": (94.0, 41.2), "c": (88.0, 42.4)}
    a = 2.0
    out = ["<fcd-export>"]
    for ti in range(300, 600):
        t = ti / 10
        out.append(f'<timestep time="{t:.1f}">')
        for vid, (pos, t0) in starts.items():
            dt = max(0.0, t - t0)
            v = a * min(dt, 4.0)
            x = pos + (0.5 * a * dt * dt if dt <= 4 else 0.5 * a * 16 + a * 4 * (dt - 4))
            out.append(f'<vehicle id="{vid}" lane="15_0" pos="{x:.3f}" speed="{v:.3f}"/>')
        out.append("</timestep>")
    out.append("</fcd-export>")
    open(p, "w").write("\n".join(out))
    q = queues(load_sumo(p), tmin=0)
    assert [len(q[k]) for k in (1, 2, 3, 4)] == [1, 1, 1, 0], q
    # a car counts as started at its first sample >= 0.3 m/s, 0.2 s after t0 at 2 m/s2; leaders and followers shift alike
    assert [round(q[k][0][0], 2) for k in (1, 2, 3)] == [0.0, 1.2, 2.4], q
    assert all(abs(q[k][0][1] - 2.0) < 0.15 for k in (1, 2, 3)), q
    print("self-test ok")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--seeds", type=int, nargs="+", default=[1, 2])
    ap.add_argument("--sumo", default=f"{SIG}/sumo.exe")
    ap.add_argument("--work", default=f"{SIG}/qd", help="output dir; runs go to <work>/<tag>_sg and <work>/<tag>_fm")
    ap.add_argument("--tag", default="after")
    ap.add_argument("--reuse-before", action="store_true", help="add the stored <work>/before and <work>/before_fm runs")
    ap.add_argument("--no-run", action="store_true", help="only read existing <work>/<tag>_* runs")
    ap.add_argument("--self-test", action="store_true")
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    cols = [("VISSIM", pooled(load_vissim(s) for s in a.seeds))]
    runs = []
    if a.reuse_before:
        runs += [("secure-gap before", f"{a.work}/before"), ("FullModel before", f"{a.work}/before_fm")]
    for name, suf, d in (("secure-gap", "", f"{a.work}/{a.tag}_sg"), ("FullModel", "_fm", f"{a.work}/{a.tag}_fm")):
        if not a.no_run:
            run_sumo(a.sumo, suf, d, a.seeds)
        runs.append((f"{name} {a.tag}", d))
    for n, d in runs:
        cols.append((n, pooled(load_sumo(f"{d}/fcd_s{s}.xml") for s in a.seeds)))
    table(cols)


if __name__ == "__main__":
    main()
