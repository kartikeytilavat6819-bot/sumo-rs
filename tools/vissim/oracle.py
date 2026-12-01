"""Extract VISSIM ground truth: one row per vehicle per simulation step.

Runs a .inpx in the installed VISSIM via COM, steps the simulation and writes
every vehicle's state. The CSV is the reference the Rust driver model is
calibrated against.

Usage:
  python tools/vissim/oracle.py --inpx D:\\PROJECT1VISSIM\\Project1.inpx --out ref.csv --seconds 300 --seed 1 --disable-signal-controllers

Notes:
  - SimRes defaults to 10 because the project's VAP controller runs at 10/s and
    VISSIM refuses a coarser resolution. Units follow the project (m, m/s).
  - Randomness is fixed by --seed.
"""
import argparse
import csv
import sys

import win32com.client

ATTRS = ("VehType", "Lane", "Pos", "Speed", "Acceleration")


def multi(vehicles, name):
    """{veh_no: value} for one attribute, batched over all vehicles."""
    return dict(vehicles.GetMultiAttValues(name))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--inpx", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--seconds", type=int, default=300)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--simres", type=int, default=10,
                    help="steps per simulation second; must match the signal controllers' control frequency")
    ap.add_argument("--disable-signal-controllers", action="store_true",
                    help="set every signal controller inactive; avoids unstable VAP/DDE controllers during driver-model calibration")
    ap.add_argument("--progid", default="Vissim.Vissim.25")
    args = ap.parse_args()

    vissim = win32com.client.DispatchEx(args.progid)
    try:
        vissim.LoadNet(args.inpx, False)
        if args.disable_signal_controllers:
            for controller in vissim.Net.SignalControllers:
                controller.SetAttValue("Active", False)
        sim = vissim.Simulation
        sim.SetAttValue("RandSeed", args.seed)
        sim.SetAttValue("SimRes", args.simres)
        sim.SetAttValue("SimPeriod", args.seconds + 1)
        sim.SetAttValue("UseMaxSimSpeed", True)

        steps = args.seconds * args.simres
        with open(args.out, "w", newline="", encoding="utf-8") as fh:
            w = csv.writer(fh)
            w.writerow(("t", "No", "Link") + ATTRS)
            for step in range(steps):
                sim.RunSingleStep()
                t = round((step + 1) / args.simres, 3)
                veh = vissim.Net.Vehicles
                cols = {a: multi(veh, a) for a in ATTRS}
                for no in sorted(cols["Pos"]):
                    lane = cols["Lane"].get(no, "")
                    link = lane.split("-", 1)[0] if lane else ""
                    w.writerow([t, no, link] + [cols[a].get(no, "") for a in ATTRS])
                if step % 50 == 0:
                    fh.flush()
                    print(f"{step}/{steps}", file=sys.stderr, flush=True)
        print("wrote", args.out, file=sys.stderr)
    finally:
        try:
            vissim.Simulation.Stop()
        except Exception:
            pass


if __name__ == "__main__":
    main()
