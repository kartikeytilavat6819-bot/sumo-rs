"""Combination grid on the signals-on replay (follow-up to standing_gap_sweep.py, which did single-parameter sweeps).
Grid: vType length {4.483, 5} x minGap {0, 0.5, 1} x w74ax {1.5, 2} x startupDelay {0, 0.5} x stub {22 m (net as is), 12 m}.
Scratch harness %TEMP%/opencode/sig_replay (shared files untouched; only new tags _cb* and one scratch net copy).
  python sigon_served_combo.py [--only SUBSTR ...] [--limit N]      run + table
  python sigon_served_combo.py --self-test
Row: spacing <m> | served ratio <r> | discharge headway <s> | collisions <n>, pooled over seeds 1-3.
Stub shortening: every lane of the 8 signal-approach edges (stub lengths 18-35 m, 22 m for edge 15) is shortened by 10 m
(shape untouched; SUMO uses the length attribute); link_metrics_sp.HEAD is patched to match in the measuring process."""
import inspect, itertools, json, os, re, statistics as st, subprocess, sys
import standing_gap_sweep as sgs

SR, REFSP = sgs.SR, 6.4  # VISSIM standing spacing (standing_gap_sweep.md)
SG_EDGES = ("19", "2", "15", "17", "3", "18", "20", "16")
STUB_CUT = 10.0
NET_STUB = "sig_stop_stub12.net.xml"
# measuring code of standing_gap_sweep.measure (reused verbatim, run after HEAD is patched for the stub net)
MEAS = re.search(r"code = r'''(.*?)'''", inspect.getsource(sgs.measure), re.S).group(1)

def spacing_of(lanes):  # lanes: iterable of standing-car positions per lane; same rule as the sweep (consecutive, < 15 m)
    sp = []
    for ps in lanes:
        ps = sorted(ps, reverse=True); sp += [a - b for a, b in zip(ps, ps[1:]) if a - b < 15]
    return st.mean(sp) if sp else float("nan")

def ratio_of(served_sumo, served_vissim): return served_sumo / served_vissim

def variants():
    for L, mg, ax, sd, stub in itertools.product((4.483, 5), (0, 0.5, 1.0), (1.5, 2), (0, 0.5), (22, 12)):
        tag = "cb_L%g_mg%g_ax%g_sd%g_s%d" % (L, mg, ax, sd, stub)
        tag = tag.replace(".", "")
        yield tag, 'length="%g" minGap="%g" startupDelay="%g"' % (L, mg, sd), {"w74ax": ax}, stub

def make_stub_net():
    net = open(os.path.join(SR, "sig_stop.net.xml")).read(); heads = {}
    def cut(m):
        e = m.group(1)
        if e not in SG_EDGES: return m.group(0)
        new = float(m.group(3)) - STUB_CUT; heads[e] = new
        return m.group(0).replace('length="%s"' % m.group(3), 'length="%.2f"' % new)
    net = re.sub(r'<lane id="(\w+)_(\d+)"[^>]*?length="([\d.]+)"', cut, net)
    open(os.path.join(SR, NET_STUB), "w").write(net)
    # detectors sit near the old lane ends: shift them back by the same cut (comparison-only output, unused here)
    add = re.sub(r'pos="([\d.]+)"', lambda m: 'pos="%.6f"' % max(float(m.group(1)) - STUB_CUT, 0.5), open(os.path.join(SR, "add01.xml")).read())
    open(os.path.join(SR, "add01_stub12.xml"), "w").write(add)
    # scratch copy of replay_sw2.py that takes the additional file from ADDF (the shared script is not edited)
    src = open(os.path.join(SR, "replay_sw2.py")).read()
    open(os.path.join(SR, "replay_cb.py"), "w").write(src.replace('"add01_shift.xml" if SHIFT else "add01.xml"', 'os.environ.get("ADDF", "add01.xml")'))
    return heads

def run(tag, vtx, ps, stub):
    env = dict(os.environ, XTAG="_" + tag, VTX=vtx, NETF=NET_STUB if stub == 12 else "sig_stop.net.xml", PSUB=json.dumps(ps),
               ADDF="add01_stub12.xml" if stub == 12 else "add01.xml")
    subprocess.run([sys.executable, "replay_cb.py", "1", "2", "3"], cwd=SR, env=env, check=True, capture_output=True)

def measure(tag, stub, heads):
    pre = "import json, link_metrics_sp as L\nL.HEAD.update(json.loads(%r))\n" % json.dumps(heads if stub == 12 else {})
    env = dict(os.environ, XTAG="_" + tag, NETF=NET_STUB if stub == 12 else "sig_stop.net.xml")
    out = subprocess.run([sys.executable, "-c", pre + MEAS], cwd=SR, env=env, check=True, capture_output=True, text=True).stdout.strip()
    sp, n, hw, nh, frac, r, col = out.split("|"); ts, tv = map(int, frac.split("/"))
    return dict(spacing=float(sp), hw=float(hw), ts=ts, tv=tv, col=int(col))

def self_test():
    assert abs(spacing_of([[10, 3.5, 0]]) - 5.0) < 1e-12            # gaps 6.5, 3.5
    assert spacing_of([[30, 10], [9, 6]]) == 3.0                    # 20 m gap dropped (>= 15), 3 m kept
    assert abs(ratio_of(220, 354) - 0.6215) < 1e-4
    print("self-test ok")

if __name__ == "__main__":
    if "--self-test" in sys.argv: self_test(); sys.exit()
    only = [a for a in sys.argv[1:] if not a.startswith("-") and not a.isdigit()]
    lim = int(sys.argv[sys.argv.index("--limit") + 1]) if "--limit" in sys.argv else None
    heads = make_stub_net(); res = []; tv0 = None
    for i, (tag, vtx, ps, stub) in enumerate(v for v in variants() if not only or any(o in v[0] for o in only)):
        if lim is not None and i >= lim: break
        run(tag, vtx, ps, stub); m = measure(tag, stub, heads)
        if stub == 22 and tv0 is None: tv0 = m["tv"]
        m["tv"] = tv0 or m["tv"]  # VISSIM served count: stop-line position is the unshortened one
        m["ratio"] = ratio_of(m["ts"], m["tv"]); res.append((tag, m))
        print("%s: spacing %.2f | served ratio %.3f | discharge headway %.2f | collisions %d" % (tag, m["spacing"], m["ratio"], m["hw"], m["col"]), flush=True)
    ok = [(t, m) for t, m in res if m["col"] == 0] or res
    def dist(m): return max(abs(m["spacing"] - REFSP) - 1, 0) + max(0.85 - m["ratio"], 0) * 10  # closeness to both constraints
    full = [x for x in ok if abs(x[1]["spacing"] - REFSP) <= 1 and x[1]["ratio"] >= 0.85]
    t, m = (full or sorted(ok, key=lambda x: dist(x[1])))[0]
    yn = lambda b: "yes" if b else "no"
    print("BEST: %s spacing within 1 m of 6.4: %s, ratio >= 0.85: %s  (spacing %.2f m, ratio %.3f, headway %.2f s, collisions %d)" % (
        t, yn(abs(m["spacing"] - REFSP) <= 1), yn(m["ratio"] >= 0.85), m["spacing"], m["ratio"], m["hw"], m["col"]))
