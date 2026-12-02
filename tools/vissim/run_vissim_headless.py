"""Run the installed PTV VISSIM headless via COM and export per-link speed and
travel time to CSV, as a live oracle for the Rust engine.

Usage:
  python tools/vissim/run_vissim_headless.py --out ref_links.csv \
      --seed 42 --duration 600 --warmup 120 [--inpx D:\\PROJECT1VISSIM\\Project1.inpx]
  python tools/vissim/run_vissim_headless.py --probe-only

What it does:
  1. Probes the COM ProgIDs (registry lookup only, no process is started) and
     reports which ones resolve; the first one that resolves is used unless
     --progid is given.
  2. Copies the .inpx's project folder (minus *.err / *.results) to a temp
     directory and loads the copy, so the original .inpx is never touched and
     VISSIM's .err/.results clutter lands in the temp dir. --in-place loads the
     original instead (still never saved; its SHA-256 is checked afterwards).
  3. Sets RandSeed, runs warmup + duration seconds with RunSingleStep, and
     samples every vehicle each step after the warmup.
  4. Writes one CSV row per link/connector.

CSV columns:
  link, name, is_connector, length          network attributes (project units)
  vehicle_samples                           vehicle-steps observed on the link
  veh_seconds                               vehicle_samples * step length
  speed_mean, speed_min, speed_max          time-mean speed over vehicle-steps
                                            (VISSIM's units: km/h or mph,
                                            per the project's unit setting)
  traversals                                complete entries->exits seen
  tt_mean, tt_min, tt_max                   travel time per traversal [s]
  space_mean_speed                          length * traversals / sum(tt) in
                                            length-units/s; empty if none

A traversal starts at the first step a vehicle is sampled on the link and
ends at the first step it is sampled on another link or has left the
network. Vehicles already on a link when the warmup ends are not counted for
that link. Times have step resolution (1/simres s).

Cleanup: the COM object is closed with Exit(); any VISSIM process that this
script started and that is still alive afterwards is killed.
"""
import argparse
import csv
import hashlib
import math
import os
import shutil
import subprocess
import sys
import tempfile
import time

PROGIDS = (
    "Vissim.PTVissim",
    "VISSIM.PTVissim",
    "Vissim.Vissim",
    "Vissim.Vissim.25",
    "Vissim.Vissim-64.25",
    "Vissim.Vissim.26",
)
DEFAULT_PROJECT_DIR = r"D:\PROJECT1VISSIM"


def log(*parts):
    print(*parts, file=sys.stderr, flush=True)


def import_pywin32():
    try:
        import pythoncom  # noqa: F401
        import pywintypes  # noqa: F401
        import win32com.client.dynamic  # noqa: F401
    except ImportError as exc:
        log(f"error: pywin32 is not installed ({exc}). Install it with: python -m pip install pywin32")
        sys.exit(2)
    return pythoncom, pywintypes, win32com.client.dynamic


def probe_progids(pywintypes, candidates):
    """[(progid, clsid or None)], resolved from the registry without launching VISSIM."""
    out = []
    for progid in candidates:
        try:
            out.append((progid, str(pywintypes.IID(progid))))
        except pywintypes.com_error:
            out.append((progid, None))
    return out


def find_default_inpx():
    if not os.path.isdir(DEFAULT_PROJECT_DIR):
        return None
    hits = []
    for root, _dirs, files in os.walk(DEFAULT_PROJECT_DIR):
        hits += [os.path.join(root, f) for f in files
                 if f.lower().endswith(".inpx") and f.lower().startswith("project1")]
    return sorted(hits, key=len)[0] if hits else None


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def stage_copy(inpx):
    """Copy the project folder (without run artifacts) to a temp dir; return (tmpdir, inpx copy)."""
    src = os.path.dirname(os.path.abspath(inpx))
    tmp = tempfile.mkdtemp(prefix="vissim_headless_")
    dst = os.path.join(tmp, "project")
    shutil.copytree(src, dst, ignore=shutil.ignore_patterns("*.err", "*.results", "__pycache__"))
    return tmp, os.path.join(dst, os.path.basename(inpx))


def vissim_pids():
    """PIDs of running VISSIM*.exe processes."""
    try:
        res = subprocess.run(["tasklist", "/FO", "CSV", "/NH"], capture_output=True, text=True, timeout=30)
    except (OSError, subprocess.SubprocessError):
        return set()
    pids = set()
    for row in csv.reader(res.stdout.splitlines()):
        if len(row) >= 2 and row[0].lower().startswith("vissim") and row[0].lower().endswith(".exe"):
            try:
                pids.add(int(row[1]))
            except ValueError:
                pass
    return pids


def kill_leftovers(started):
    if not started:
        return
    deadline = time.time() + 15
    alive = started & vissim_pids()
    while alive and time.time() < deadline:
        time.sleep(0.5)
        alive = started & vissim_pids()
    for pid in sorted(alive):
        log(f"VISSIM pid {pid} still running after Exit(); killing it")
        subprocess.run(["taskkill", "/F", "/T", "/PID", str(pid)], capture_output=True)


def multi(coll, attr):
    """{key: value} for one attribute over a COM collection."""
    return dict(coll.GetMultiAttValues(attr))


def link_table(net):
    links = net.Links
    lengths = multi(links, "Length2D")
    names = multi(links, "Name")
    try:
        is_conn = multi(links, "IsConn")
    except Exception:
        is_conn = {}
    return {int(no): {"name": names.get(no, ""), "length": float(lengths[no]),
                      "is_connector": bool(is_conn.get(no, False))}
            for no in lengths}


def lane_link(lane):
    if not lane:
        return None
    try:
        return int(str(lane).split("-", 1)[0])
    except ValueError:
        return None


class LinkStats:
    __slots__ = ("samples", "speed_sum", "speed_min", "speed_max", "tts")

    def __init__(self):
        self.samples = 0
        self.speed_sum = 0.0
        self.speed_min = math.inf
        self.speed_max = -math.inf
        self.tts = []

    def add_speed(self, v):
        self.samples += 1
        self.speed_sum += v
        self.speed_min = min(self.speed_min, v)
        self.speed_max = max(self.speed_max, v)


def run(vissim, args, inpx):
    vissim.LoadNet(inpx, False)
    try:
        vissim.SuspendUpdateGUI()
    except Exception:
        pass
    if args.disable_signal_controllers:
        for controller in vissim.Net.SignalControllers:
            controller.SetAttValue("Active", False)

    sim = vissim.Simulation
    total = args.warmup + args.duration
    sim.SetAttValue("RandSeed", args.seed)
    sim.SetAttValue("SimRes", args.simres)
    sim.SetAttValue("SimPeriod", int(math.ceil(total)) + 1)
    sim.SetAttValue("UseMaxSimSpeed", True)

    links = link_table(vissim.Net)
    stats = {no: LinkStats() for no in links}
    dt = 1.0 / args.simres
    steps = int(round(total * args.simres))
    warm_steps = int(round(args.warmup * args.simres))
    # vehicle -> (link, entry time or None if entry was not observed)
    on_link = {}

    def close(veh_no, t_exit):
        link, t_entry = on_link.pop(veh_no)
        if t_entry is not None and link in stats:
            stats[link].tts.append(t_exit - t_entry)

    for step in range(steps):
        sim.RunSingleStep()
        if step + 1 <= warm_steps:
            continue
        t = (step + 1) * dt
        # explicit "No" column: GetMultiAttValues keys are not guaranteed to be vehicle numbers
        vrows = vissim.Net.Vehicles.GetMultipleAttributes(("No", "Lane", "Speed"))
        lanes = {}
        first_sample = step + 1 == warm_steps + 1
        for veh_no, lane, speed in vrows:
            link = lane_link(lane)
            if link is None:
                continue
            lanes[veh_no] = link
            if speed is not None and link in stats:
                stats[link].add_speed(float(speed))
            prev = on_link.get(veh_no)
            if prev is None:
                on_link[veh_no] = (link, None if first_sample else t)
            elif prev[0] != link:
                close(veh_no, t)
                on_link[veh_no] = (link, t)
        for veh_no in [v for v in on_link if v not in lanes]:
            close(veh_no, t)  # left the network
        if step % (args.simres * 60) == 0:
            log(f"t={t:.1f}s / {total:.1f}s, vehicles={len(lanes)}")

    rows = []
    for no in sorted(links):
        info, st = links[no], stats[no]
        tts = st.tts
        row = {
            "link": no,
            "name": info["name"],
            "is_connector": int(info["is_connector"]),
            "length": f"{info['length']:.3f}",
            "vehicle_samples": st.samples,
            "veh_seconds": f"{st.samples * dt:.1f}",
            "speed_mean": f"{st.speed_sum / st.samples:.3f}" if st.samples else "",
            "speed_min": f"{st.speed_min:.3f}" if st.samples else "",
            "speed_max": f"{st.speed_max:.3f}" if st.samples else "",
            "traversals": len(tts),
            "tt_mean": f"{sum(tts) / len(tts):.3f}" if tts else "",
            "tt_min": f"{min(tts):.3f}" if tts else "",
            "tt_max": f"{max(tts):.3f}" if tts else "",
            "space_mean_speed": (f"{info['length'] * len(tts) / sum(tts):.3f}"
                                 if tts and sum(tts) > 0 else ""),
        }
        rows.append(row)
    return rows


COLUMNS = ("link", "name", "is_connector", "length", "vehicle_samples", "veh_seconds",
           "speed_mean", "speed_min", "speed_max", "traversals",
           "tt_mean", "tt_min", "tt_max", "space_mean_speed")


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--inpx", default=None, help=f"default: Project1*.inpx under {DEFAULT_PROJECT_DIR}")
    ap.add_argument("--out", default=None, help="output CSV (required unless --probe-only)")
    ap.add_argument("--seed", type=int, default=42)
    ap.add_argument("--duration", type=float, default=600.0, help="recorded seconds after warmup")
    ap.add_argument("--warmup", type=float, default=0.0, help="seconds simulated before recording")
    ap.add_argument("--simres", type=int, default=10,
                    help="steps per simulated second; must match VAP controller frequency (10 for Project1)")
    ap.add_argument("--disable-signal-controllers", action="store_true",
                    help="deactivate signal controllers in memory (Project1's VAP controller is unstable headless)")
    ap.add_argument("--progid", default=None, help="skip probing and use this ProgID")
    ap.add_argument("--in-place", action="store_true",
                    help="load the original .inpx instead of a temp copy (it is still never saved)")
    ap.add_argument("--probe-only", action="store_true", help="report ProgIDs and exit")
    args = ap.parse_args()

    pythoncom, pywintypes, dynamic = import_pywin32()

    probed = probe_progids(pywintypes, PROGIDS)
    for progid, clsid in probed:
        log(f"progid {progid:24s} -> {clsid or 'not registered'}")
    progid = args.progid or next((p for p, c in probed if c), None)
    if progid is None:
        log("error: no VISSIM COM ProgID is registered; is PTV Vissim installed?")
        return 3
    log(f"using progid {progid}")
    if args.probe_only:
        return 0

    if not args.out:
        ap.error("--out is required")
    if args.duration <= 0 or args.warmup < 0 or args.simres <= 0:
        ap.error("--duration and --simres must be > 0, --warmup >= 0")
    inpx = args.inpx or find_default_inpx()
    if not inpx or not os.path.isfile(inpx):
        log(f"error: .inpx not found ({inpx or 'nothing under ' + DEFAULT_PROJECT_DIR})")
        return 3
    inpx = os.path.abspath(inpx)
    original_hash = sha256(inpx)

    tmpdir = None
    load_path = inpx
    if not args.in_place:
        tmpdir, load_path = stage_copy(inpx)
        log(f"loading temp copy {load_path}")

    pythoncom.CoInitialize()
    before = vissim_pids()
    started = set()
    vissim = None
    rc = 0
    try:
        try:
            vissim = dynamic.Dispatch(pythoncom.CoCreateInstanceEx(
                pywintypes.IID(progid), None, pythoncom.CLSCTX_SERVER, None,
                (pythoncom.IID_IDispatch,))[0])
        except pywintypes.com_error as exc:
            log(f"error: could not start VISSIM via {progid}: {exc}")
            return 4
        finally:
            started = vissim_pids() - before
        try:
            log(f"VISSIM started (pid {sorted(started)}): {vissim.AttValue('Version')}")
        except Exception:
            log(f"VISSIM started (pid {sorted(started)})")
        t0 = time.time()
        rows = run(vissim, args, load_path)
        out_dir = os.path.dirname(os.path.abspath(args.out))
        os.makedirs(out_dir, exist_ok=True)
        with open(args.out, "w", newline="", encoding="utf-8") as fh:
            w = csv.DictWriter(fh, fieldnames=COLUMNS)
            w.writeheader()
            w.writerows(rows)
        log(f"wrote {args.out}: {len(rows)} links, seed={args.seed}, warmup={args.warmup}s, "
            f"duration={args.duration}s, wall={time.time() - t0:.1f}s")
    except pywintypes.com_error as exc:
        log(f"error: VISSIM COM call failed: {exc}")
        rc = 5
    finally:
        if vissim is not None:
            try:
                vissim.Simulation.Stop()
            except Exception:
                pass
            try:
                vissim.Exit()
            except Exception:
                pass
            vissim = None
        kill_leftovers(started)
        pythoncom.CoUninitialize()
        if tmpdir:
            shutil.rmtree(tmpdir, ignore_errors=True)
        if sha256(inpx) != original_hash:
            log(f"WARNING: {inpx} changed during the run")
            rc = rc or 6
    return rc


if __name__ == "__main__":
    sys.exit(main())
