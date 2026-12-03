"""Keep Kaggle full (user: all 46 gates busy). Called every autogate loop.
1) Fill: while Kaggle gates in flight (busy batches x ids + queued .req) < CAP, queue a full-suite check of the agent
   branch tip that was checked longest ago (never-checked tips first; re-check after RECHECK_H hours).
   The Kaggle runner always runs the full main suite, so each is a real regression check of that branch.
2) Collect: for every finished .result of a fill request, diff its failing rows against the wave2 full baseline and send
   the agent only NEW failures (none -> nothing sent)."""
import json, os, re, subprocess, sys, time

REPO = "C:/Users/karti/sumo-rs"
R = REPO + "/.claude"
Q = os.path.expanduser("~/.kaggle/gateq")
CAP, RECHECK_H = 24, 3
PASEO = r"C:\Users\karti\.local\bin\paseo.cmd"
STATE = R + "/kaggle_fill.json"


def git(*a):
    return subprocess.run(["git", "-C", REPO, *a], capture_output=True, text=True).stdout.strip()


def gid(branch, sha):
    return re.sub(r"[^a-z0-9]+", "-", f"{branch}-{sha}".lower()).strip("-")


def rows(text):
    out = set()
    for ln in text.split("GATE DONE")[0].splitlines():
        if re.search(r"FAIL|PANIC|TIMEOUT", ln) and not re.match(r"^(PASS=|.*oracle: PASS|test result)", ln):
            parts = ln.split()
            if parts:
                out.add(parts[1] if parts[0] == "FAIL" and len(parts) > 1 else parts[0])
    return out


def main():
    st = json.load(open(STATE)) if os.path.exists(STATE) else {"checked": {}, "pending": {}}
    ids = [l.strip() for l in open(R + "/active_ids.txt") if l.strip()]
    agents = {l.split()[0]: l.split()[1] for l in open(R + "/agent_ids.tsv") if len(l.split()) >= 2}
    # collect finished fills
    base = rows(open(R + "/baseline-full.out", encoding="utf-8", errors="replace").read()) if os.path.exists(R + "/baseline-full.out") else None
    for k, (aid, sha) in list(st["pending"].items()):
        res = f"{Q}/{k}.result"
        if not os.path.exists(res):
            continue
        txt = open(res, encoding="utf-8", errors="replace").read()
        new = sorted(rows(txt) - base) if base is not None and "GATE DONE" in txt else []
        if new and aid in agents:
            msg = (f"FULL-SUITE check of your commit {sha} ran on Kaggle (automatic). Rows failing on your branch that pass "
                   f"in the wave2 baseline ({len(new)}): {' '.join(new[:60])}. Check whether your changes cause them "
                   "(single flaky TraCI/complex rows excepted).")
            subprocess.run([PASEO, "send", agents[aid], "--prompt", msg, "--behavior", "steer", "--no-wait"], capture_output=True)
        print(f"kaggle_fill: {aid} {sha} done, {len(new)} new failures")
        st["checked"][aid] = [sha, time.time()]
        del st["pending"][k]
    # fill
    busy = json.load(open(f"{Q}/_busy.json")) if os.path.exists(f"{Q}/_busy.json") else {}
    inflight = sum(len(v.get("ids", [])) for v in busy.values()) + len([f for f in os.listdir(Q) if f.endswith(".req")])
    now = time.time()
    cands = []
    for aid in ids:
        sha = git("rev-parse", "--short", f"worktree-agent-{aid}")
        if not sha or git("rev-list", "--count", f"wave2..worktree-agent-{aid}") in ("", "0"):
            continue
        last_sha, last_t = st["checked"].get(aid, ["", 0])
        if any(p[0] == aid for p in st["pending"].values()):
            continue
        if last_sha == sha and now - last_t < RECHECK_H * 3600:
            continue
        cands.append((last_sha == sha, last_t, aid, sha))
    for _, _, aid, sha in sorted(cands)[: max(0, CAP - inflight)]:
        br = f"worktree-agent-{aid}"
        k = gid(br, sha)
        if os.path.exists(f"{Q}/{k}.result"):
            os.remove(f"{Q}/{k}.result")
        open(f"{Q}/{k}.req", "w").write(f"{br} {sha} C:\\Users\\karti\\sumo-rs")
        st["pending"][k] = [aid, sha]
        print(f"kaggle_fill: queued {aid} {sha}")
    json.dump(st, open(STATE, "w"))


if __name__ == "__main__":
    try:
        main()
    except Exception as e:  # never break the autogate loop
        print("kaggle_fill failed:", e)
