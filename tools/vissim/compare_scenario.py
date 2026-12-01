#!/usr/bin/env python3
"""Compare a VISSIM oracle CSV with a SUMO FCD export.

SUMO speeds are m/s; VISSIM speeds in Project1 are mph. Output keeps both.
"""
import argparse
import collections
import csv
import xml.etree.ElementTree as ET

MPS_TO_MPH = 2.2369362920544


def load_vissim(path):
    counts = collections.defaultdict(int)
    speeds = collections.defaultdict(list)
    for row in csv.DictReader(open(path, encoding="utf-8")):
        t = float(row["t"])
        counts[t] += 1
        speeds[t].append(float(row["Speed"]))
    return counts, speeds


def load_sumo(path):
    counts = collections.defaultdict(int)
    speeds = collections.defaultdict(list)
    for ts in ET.parse(path).getroot().findall("timestep"):
        t = round(float(ts.get("time")), 1)
        for veh in ts.findall("vehicle"):
            counts[t] += 1
            speeds[t].append(float(veh.get("speed")) * MPS_TO_MPH)
    return counts, speeds


def mean(values):
    return sum(values) / len(values) if values else 0.0


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--vissim-csv", required=True)
    ap.add_argument("--sumo-fcd", required=True)
    ap.add_argument("--out", default="comparison.csv")
    args = ap.parse_args()

    vc, vs = load_vissim(args.vissim_csv)
    sc, ss = load_sumo(args.sumo_fcd)
    times = sorted(set(vc) & set(sc))

    with open(args.out, "w", newline="", encoding="utf-8") as fh:
        w = csv.writer(fh)
        w.writerow(("t", "vissim_n", "sumo_n", "vissim_mph", "sumo_mph"))
        for t in times:
            w.writerow((t, vc[t], sc[t], round(mean(vs[t]), 3), round(mean(ss[t]), 3)))

    print("times compared:", len(times))
    for t in (10.0, 30.0, 50.0):
        if t in times:
            print(
                f"{t:5.1f}s  n {vc[t]:3d} vs {sc[t]:3d}"
                f"  mean {mean(vs[t]):6.2f} vs {mean(ss[t]):6.2f} mph"
            )
    print("wrote", args.out)


if __name__ == "__main__":
    main()
