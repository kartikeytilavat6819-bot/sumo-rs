"""Lead's automatic gate-result delivery (so agents never wait for the lead to read a report).
For every marker .claude/gate-done/<ID>: if the result is infrastructure-damaged, clear .claude/lastgated/<ID> so
autogate.sh re-gates it; otherwise send a compact result message to the agent via `paseo send`. Then remove the marker.
Agent IDs: .claude/agent_ids.tsv (<ID> TAB <paseo agent id>); IDs not listed (e.g. finished agents) are left for the lead.
Called by tools/lead/autogate.sh every loop."""
import os, re, subprocess, sys

R = "C:/Users/karti/sumo-rs/.claude"
PASEO = r"C:\Users\karti\.local\bin\paseo.cmd"
INFRA = ("VM-DISK-FULL", "NETOPTS-TRUNCATED", "(gate did not finish)")
HEADER = ("Gate result (sent automatically). A QUICK gate (header says QUICK) only builds, runs the unit tests, YOUR target/changed rows and your agent_run.sh (about 10 min); it does not check regressions in other rows: the lead runs a full gate before merging your branch. 'Regressions' = rows that pass on wave2 but fail here. A single TraCI/complex/"
          "duarouter-random/jtrrouter_random row failing alone is known gate flakiness unless your change touches it. "
          "Handle this, then keep working (do not end your turn just to wait).\n\n")


def compact(text):
    lines = text.splitlines()
    head = lines[:3]
    body, probe = [], []
    after = False
    for ln in lines[3:]:
        if "GATE DONE" in ln:
            after = True
            continue
        if after:
            probe.append(ln[:1200])  # probe counter lines are long; 300 cut off the deciding counters
        elif re.search(r"FAIL|PANIC|TIMEOUT|ERROR|BUILD FAILED|error\[|^PASS=|netopts_new|oracle: PASS", ln):
            body.append(ln[:300])
    out = head + ["", "-- failing / summary lines:"] + body[:90]
    if probe:
        out += ["", "-- your agent_run.sh output (last 160 lines):"] + probe[-160:]
    return "\n".join(out)


def main():
    ids = {}
    if os.path.exists(f"{R}/agent_ids.tsv"):
        for ln in open(f"{R}/agent_ids.tsv", encoding="utf-8"):
            p = ln.split()
            if len(p) >= 2:
                ids[p[0]] = p[1]
    os.makedirs(f"{R}/delivered", exist_ok=True)
    for mid in sorted(os.listdir(f"{R}/gate-done")):
        rep = f"{R}/oc-{mid}.report"
        if not os.path.exists(rep) or mid not in ids:
            continue
        text = open(rep, encoding="utf-8", errors="replace").read()
        lines = text.splitlines()
        # an empty/one-line report (e.g. a stopped gate wrapper) is infrastructure too: re-gate, never send it
        # a BUILD FAILED report is the agent's compile error, never infrastructure: deliver it
        if len(lines) < 2 or (any(m in lines[1] for m in INFRA) and ("BUILD FAILED" not in lines[1] or "VM-DISK-FULL" in lines[1])):
            for f in (f"{R}/lastgated/{mid}", f"{R}/stdgated-{mid}"):  # re-gate the same tip (quick and standard)
                try:
                    os.remove(f)
                except FileNotFoundError:
                    pass
            os.remove(f"{R}/gate-done/{mid}")
            print(f"{mid}: infrastructure-damaged result, re-gate requested")
            continue
        msg = f"{R}/delivered/{mid}.msg"
        open(msg, "w", encoding="utf-8").write(HEADER + compact(text))
        r = subprocess.run([PASEO, "send", ids[mid], "--prompt-file", msg.replace("/", "\\"), "--behavior", "steer",
                            "--no-wait"], capture_output=True, text=True)
        if r.returncode == 0:
            os.remove(f"{R}/gate-done/{mid}")
            print(f"{mid}: delivered ({lines[0][:60]})")
        else:
            print(f"{mid}: send failed: {(r.stderr or r.stdout)[:200]}")


def deliver_full(ids):
    """FULL gates (filler): send only when they find failures beyond the full wave2 baseline."""
    d = f"{R}/full-done"
    if not os.path.isdir(d):
        return
    for mid in sorted(os.listdir(d)):
        rep = f"{R}/full-{mid}.report"
        if mid == "wave2" or not os.path.exists(rep):
            continue  # wave2 results are for the lead
        text = open(rep, encoding="utf-8", errors="replace").read()
        lines = text.splitlines()
        newf = lines[1].split(":", 1)[1].strip() if len(lines) > 1 and ":" in lines[1] else ""
        if "did not finish" in text or not newf or newf == "none" or mid not in ids:
            os.remove(f"{d}/{mid}")
            print(f"full {mid}: {'clean' if newf in ('', 'none') else 'not delivered'}")
            continue
        msg = f"{R}/delivered/full-{mid}.msg"
        open(msg, "w", encoding="utf-8").write(
            "FULL regression check of your branch (all ~4000 official cases, run automatically on an idle VM slot). "
            "These rows fail on your branch but pass in the full wave2 baseline; check whether your changes cause them "
            "(single flaky TraCI rows excepted):\n\n" + text[:6000])
        r = subprocess.run([PASEO, "send", ids[mid], "--prompt-file", msg.replace("/", "\\"), "--behavior", "steer",
                            "--no-wait"], capture_output=True, text=True)
        if r.returncode == 0:
            os.remove(f"{d}/{mid}")
            print(f"full {mid}: delivered new failures")


NUDGE = ("Keep working (automatic nudge; the user wants every agent busy). Your gate results arrive by themselves, "
         "so do not wait for them: work on your remaining target rows in .oc_haiku_rows.txt / .oc_task.md. If you lack a "
         "measurement, extend tools/kaggle/agent_run.sh (official $SUMO_PRISTINE_BIN vs ours, first differences) and COMMIT it; "
         "otherwise read the RELEASE C++ (C:/Users/karti/sumo-src/release-1.28.0/src) on the code path of a failing row and "
         "port the difference, or pin a confirmed fix with a #[cfg(test)] unit test. Commit as you go. Only stop when every "
         "remaining step needs a pending gate result, and say which.")
SKIP_AGENTS = {"008e3432-281f-4642-a977-6e6e81c17cdd", "d9dd5a0a-2f61-45bd-8ad5-d0f067523c48", "a216cbfc-dc77-40b9-8283-432e895ca383", "6e6c5adc-93b5-4378-bddf-36fd6f2920f3", "3c981c47-a7b3-48de-b0db-fc0f9725bcb5", "7053fc9b-4e4f-4413-9f1c-93bb026200ac", "c9c31f1c-7cf1-4059-b717-3d42d15edfdc", "cc327d30-dd21-46df-bbda-8b4e92d619f8", "f7606609-0740-49ad-b017-bf2a4a2aa0de", "da74eb73-0400-4bb6-8aef-a7a21512c449", "a6bb8d21-ea91-4513-92b6-248e8be8d54d", "75f89c21-db6a-4746-9912-4c8eed3b185f", "8ccce613-71bf-4da8-a5ed-61fddd6cfff9", "d32967f8-db9c-4084-a9e5-792be90d0c1c", "e1bd417d-353d-4a49-b698-c409c1eadb64", "086f886d-73df-4e17-94ae-42965018c13f", "2e07c04c-b7c1-4813-b152-979fe261a25c", "ce0cf505-5031-44a1-95b7-9d8d978a5a91"}  # superseded/finished


def nudge_idle(ids):
    """Agents idle for >= 2 consecutive loops get a nudge, at most once per 20 minutes each."""
    import json, time
    rev = {v: k for k, v in ids.items()}
    r = subprocess.run([PASEO, "ls", "-a", "--json"], capture_output=True, text=True)  # -a: closed/archived agents too
    try:
        agents = json.loads(r.stdout)
    except Exception:
        return
    os.makedirs(f"{R}/idle", exist_ok=True)
    now = time.time()
    for a in agents:
        aid = a.get("id", "")
        if aid not in rev or aid in SKIP_AGENTS:
            continue
        f = f"{R}/idle/{rev[aid]}"
        if a.get("status") not in ("idle", "error", "closed"):  # Paseo closes idle sessions; a message reopens them
            if os.path.exists(f):
                os.remove(f)
            continue
        seen, last = (0.0, 0.0)
        if os.path.exists(f):
            try:
                seen, last = map(float, open(f).read().split())
            except ValueError:
                pass
        if not seen:
            seen = now
        if now - last >= 900:  # 25 min: most idle agents are waiting on gates; frequent nudges were only noise
            s = subprocess.run([PASEO, "send", aid, "--prompt", NUDGE, "--behavior", "steer", "--no-wait"],
                               capture_output=True, text=True)
            open(f, "w").write(f"{seen} {now}")
            print(f"nudged {rev[aid]} ({'ok' if s.returncode == 0 else 'send failed'})")


if __name__ == "__main__":
    import traceback
    try:
        _ids = {l.split()[0]: l.split()[1] for l in open(f"{R}/agent_ids.tsv", encoding="utf-8") if len(l.split()) >= 2}
    except FileNotFoundError:
        _ids = {}
    # each step runs even if another fails: one bad report must never stop deliveries or nudges
    for step in (main, lambda: deliver_full(_ids), lambda: nudge_idle(_ids)):
        try:
            step()
        except Exception:
            print("deliver.py step failed:", traceback.format_exc().splitlines()[-1])
