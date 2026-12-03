"""Lane-change counts per link/direction: VISSIM nosig oracle vs SUMO replay (off/on hook x w74ax 1/4), seeds 1-3.
Reuses read_vissim/routes_xml from the replay_nosig scratch harness (replay_nosig_per_vehicle.md)."""
import collections, json, os, subprocess, sys, xml.etree.ElementTree as ET
from concurrent.futures import ThreadPoolExecutor
OC = os.path.join(os.environ["TEMP"], "opencode")
sys.path.insert(0, os.path.join(OC, "replay_nosig"))
import run as R  # noqa: E402  (module-level code only defines functions/constants)
OUT = os.path.join(OC, "lc_count"); SUMO = os.path.join(OUT, "sumo.exe")


def count_vissim(seed):
    last, c = {}, collections.Counter()
    for r in __import__("csv").DictReader(open(OC + rf"\vissim_ref\nosig_seed{seed}_traj.csv", encoding="utf-8")):
        if r["veh_type"] == "300": continue
        link, lane = r["link"], int(r["lane"].rsplit("-", 1)[1])
        key = r["veh_no"]
        if key in last and last[key][0] == link and last[key][1] != lane:
            c[("int" if int(link) >= 10000 else link, "L" if lane > last[key][1] else "R")] += 1
        last[key] = (link, lane)
    return c


def run(args):
    on, ax, seed, veh = args
    xml, _ = R.routes_xml(veh, "sg", False)
    xml = xml.replace('<param key="w74ax" value="2.0"/>', f'<param key="w74ax" value="{ax}"/>')
    if on:
        xml = xml.replace('<param key="vissimW74" value="true"/>',
                          '<param key="vissimW74" value="true"/>\n        <param key="vissimW74LaneChange" value="true"/>')
    tag = f"{'on' if on else 'off'}_ax{ax}_s{seed}"
    rp, fp = os.path.join(OUT, f"rou_{tag}.xml"), os.path.join(OUT, f"fcd_{tag}.xml")
    open(rp, "w", encoding="utf-8").write(xml)
    subprocess.run([SUMO, "-n", R.NET, "-r", rp, "-b", "0", "-e", "330", "--step-length", "0.1", "--seed", str(seed),
                    "--fcd-output", fp, "--no-step-log", "--collision.action", "warn"], capture_output=True, text=True)
    last, c = {}, collections.Counter()
    for ts in ET.parse(fp).getroot().iter("timestep"):
        for v in ts.iter("vehicle"):
            e, i = v.get("lane").rsplit("_", 1); i = int(i)
            vid = v.get("id")
            if vid.startswith("pt_"): continue
            if vid in last and last[vid][0] == e and last[vid][1] != i and not e.startswith(":"):
                c[(e, "L" if i > last[vid][1] else "R")] += 1
            last[vid] = (e, i)
    os.remove(fp)
    return tag, c


if __name__ == "__main__":
    vis = {s: R.read_vissim(s)[0] for s in (1, 2, 3)}
    jobs = [(on, ax, s, vis[s]) for on in (0, 1) for ax in ("1.0", "4.0") for s in (1, 2, 3)]
    with ThreadPoolExecutor(4) as ex:
        res = dict(ex.map(run, jobs))
    res = {k: {f"{a}|{b}": n for (a, b), n in v.items()} for k, v in res.items()}
    res.update({f"vissim_s{s}": {f"{a}|{b}": n for (a, b), n in count_vissim(s).items()} for s in (1, 2, 3)})
    json.dump(res, open(os.path.join(OUT, "res.json"), "w"), indent=0)
    print("done")
