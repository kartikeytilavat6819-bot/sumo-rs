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


def load_links(vissim_path, sumo_path):
    """Speeds (mph) keyed by (link, t); SUMO internal lanes are skipped like calibration 3."""
    vis, sumo = collections.defaultdict(list), collections.defaultdict(list)
    for row in csv.DictReader(open(vissim_path, encoding="utf-8")):
        vis[(row["Link"], round(float(row["t"]), 1))].append(float(row["Speed"]))
    for ts in ET.parse(sumo_path).getroot().findall("timestep"):
        t = round(float(ts.get("time")), 1)
        for veh in ts.findall("vehicle"):
            lane = veh.get("lane")
            if not lane.startswith(":"):
                sumo[(lane.rsplit("_", 1)[0], t)].append(float(veh.get("speed")) * MPS_TO_MPH)
    return vis, sumo


def per_link_mae(vis, sumo):
    """{link: (overlap steps, MAE or None)} over VISSIM links (connectors >= 10000 have no SUMO edge)."""
    out = {}
    for link in sorted({l for l, _ in vis if int(l) < 10000}, key=int):
        errs = [abs(mean(sumo[k]) - mean(vis[k])) for k in vis if k[0] == link and k in sumo]
        out[link] = (len(errs), mean(errs) if errs else None)
    return out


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

    links = per_link_mae(*load_links(args.vissim_csv, args.sumo_fcd))
    hit = [l for l, (n, _) in links.items() if n]
    print("links overlapping: %d of %d" % (len(hit), len(links)))
    for link, (n, mae) in links.items():
        print("  link %3s  overlap %4d  MAE %s" % (link, n, "%6.2f mph" % mae if mae is not None else "     -"))
    if hit:
        print("mean link MAE: %.2f mph" % mean([links[l][1] for l in hit]))


if __name__ == "__main__":
    main()
