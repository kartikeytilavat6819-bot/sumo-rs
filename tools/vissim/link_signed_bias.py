"""Signed per-link speed bias, SUMO minus VISSIM (cal6 replay), behind the link MAE of STATUS.md section 3.

MAE hides direction. This reuses the loaders and pairing of sparse_links_overlap.py (same SUMO Poisson seeds 1-10 vs VISSIM
nosig seeds 1-3, same 0.1 s bins, window 30.1-330 s, same cache) and prints per link: mean signed error (mph, SUMO - VISSIM,
so negative = SUMO slower), MAE, and the signed error in the thirds 30.1-130 / 130-230 / 230-330 s.
Per link, every number is the mean over the (SUMO seed, VISSIM seed) pairs that have an overlapping bin (per pair: mean over
its overlapping bins; the thirds only use pairs with a bin in that third). Pooled numbers are weighted by pairs per link,
exactly like the pooled MAE of sparse_links_overlap.py; first/last_third_abs = bin-pooled mean |error| in that third.
Final line: BIAS pooled_signed=<x> pooled_mae=<y> links_slow=<n> links_fast=<n> first_third_abs=<a> last_third_abs=<b>

Repro:  python tools/vissim/link_signed_bias.py [--cache DIR --seeds 10]    |    python tools/vissim/link_signed_bias.py --self-test

Output summary (cached cal6 runs, 22 links):
  BIAS pooled_signed=-1.82 pooled_mae=5.50 links_slow=15 links_fast=7 first_third_abs=4.53 last_third_abs=4.88
  SUMO is slower overall; worst links 19 (-13.1), 15 (-8.5), 21 (-6.1), 4 (-4.5), 6 (-4.1); fast: 3 (+5.2, only 4 pairs).
  Error is not a start-up transient: |error| in the first third (4.53) is not larger than in the last (4.88).
"""
import argparse, os, statistics as st
from concurrent.futures import ThreadPoolExecutor

import sparse_links_overlap as S

THIRDS = ((S.T0, 130.0), (130.0, 230.0), (230.0, S.T1))


def third(t):
    # bins are on a 0.1 s grid; a bin exactly on a boundary goes to the earlier third (130.0 -> first, 230.0 -> second)
    return 0 if t <= 130.0 + 1e-6 else 1 if t <= 230.0 + 1e-6 else 2


def pair_signed(Sp, Vp):
    """{link: [(t, SUMO speed - VISSIM speed)] over overlapping bins}; same link/bin rule as sparse_links_overlap.pair()."""
    out = {}
    for l in set(Sp) & set(Vp):
        if l == "int":
            continue
        d = [(t, Sp[l]["ts"][t] - Vp[l]["ts"][t]) for t in Vp[l]["ts"] if t in Sp[l]["ts"]]
        if d:
            out[l] = d
    return out


def analyse(VP, SP):
    """-> {link: dict(pairs, signed, mae, thirds=[signed or None]*3)} and bin-pooled |err| per third."""
    per = [pair_signed(SP[s], VP[v]) for s in SP for v in VP]
    links = sorted({l for p in per for l in p}, key=int)
    res, absum, abn = {}, [0.0] * 3, [0] * 3
    for l in links:
        ds = [p[l] for p in per if l in p]
        th = []
        for k in range(3):
            m = [st.mean(e for t, e in d if third(t) == k) for d in ds if any(third(t) == k for t, _ in d)]
            th.append(st.mean(m) if m else None)
        for d in ds:
            for t, e in d:
                absum[third(t)] += abs(e)
                abn[third(t)] += 1
        res[l] = dict(pairs=len(ds), signed=st.mean(st.mean(e for _, e in d) for d in ds),
                      mae=st.mean(st.mean(abs(e) for _, e in d) for d in ds), thirds=th)
    return res, [absum[k] / abn[k] if abn[k] else float("nan") for k in range(3)]


def summary(res, tabs):
    n = sum(r["pairs"] for r in res.values())
    return dict(pooled_signed=sum(r["pairs"] * r["signed"] for r in res.values()) / n,
                pooled_mae=sum(r["pairs"] * r["mae"] for r in res.values()) / n,
                links_slow=sum(r["signed"] < 0 for r in res.values()), links_fast=sum(r["signed"] > 0 for r in res.values()),
                first_third_abs=tabs[0], last_third_abs=tabs[2])


def report(res, tabs, out=print):
    f = lambda x: "    -" if x is None else f"{x:+6.2f}"
    out(f"{'link':>5} {'pairs':>5} {'signed':>7} {'MAE':>6} {'30-130':>7} {'130-230':>8} {'230-330':>8}")
    for l, r in res.items():
        out(f"{l:>5} {r['pairs']:>5} {r['signed']:+7.2f} {r['mae']:6.2f} " + " ".join(f(x).rjust(8) for x in r["thirds"]))
    s = summary(res, tabs)
    out("BIAS pooled_signed=%.2f pooled_mae=%.2f links_slow=%d links_fast=%d first_third_abs=%.2f last_third_abs=%.2f"
        % (s["pooled_signed"], s["pooled_mae"], s["links_slow"], s["links_fast"], s["first_third_abs"], s["last_third_abs"]))


def self_test():
    mk = lambda ts: {"7": dict(ts=ts, n=1, ns=len(ts))}
    # SUMO is 2 mph faster early, 4 mph slower late; bin 130.0 -> first third, 230.0 -> second, 330.0 -> last
    V = {1: mk({50.0: 30.0, 130.0: 30.0, 200.0: 30.0, 230.0: 30.0, 300.0: 30.0, 330.0: 30.0})}
    Sp = {1: mk({50.0: 32.0, 130.0: 32.0, 200.0: 30.0, 230.0: 30.0, 300.0: 26.0, 330.0: 26.0, 99.0: 1.0})}
    res, tabs = analyse(V, Sp)
    r = res["7"]
    assert r["pairs"] == 1 and abs(r["signed"] - (2 + 2 + 0 + 0 - 4 - 4) / 6) < 1e-12  # SUMO - VISSIM; 99.0 has no VISSIM bin
    assert abs(r["mae"] - 12 / 6) < 1e-12 and r["thirds"] == [2.0, 0.0, -4.0] and tabs == [2.0, 0.0, 4.0]
    s = summary(res, tabs)
    assert s["links_slow"] == 1 and s["links_fast"] == 0 and abs(s["pooled_signed"] + 2 / 3) < 1e-12
    assert third(30.1) == 0 and third(130.1) == 1 and third(230.1) == 2
    print("self-test OK")


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--self-test", action="store_true")
    ap.add_argument("--cal6", default=os.path.join(S.OC, "cal6w"))
    ap.add_argument("--vissim-ref", default=os.path.join(S.OC, "vissim_ref"))
    ap.add_argument("--cache", default=os.path.join(S.OC, "sparse_links"))
    ap.add_argument("--seeds", type=int, default=10)
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    os.makedirs(a.cache, exist_ok=True)
    VP = {s: S.profile(S.read_vissim(a.vissim_ref, s)) for s in (1, 2, 3)}
    with ThreadPoolExecutor(4) as ex:  # determinism: map keeps seed order; runs are independent and seeded
        SP = dict(zip(range(1, a.seeds + 1), ex.map(lambda s: S.sumo_profile(s, a), range(1, a.seeds + 1))))
    report(*analyse(VP, SP))


if __name__ == "__main__":
    main()
