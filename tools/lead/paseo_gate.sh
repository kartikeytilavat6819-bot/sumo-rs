#!/bin/bash
# Lead helper for Paseo-run agents: gate one agent branch on the VMs, save the result, list regressions.
#   bash tools/lead/paseo_gate.sh <ID> ["tt_row1 tt_row2 ..."]     (run in background; prints the report)
# Regressions = failing rows that do not fail in the wave2 baseline gate (.claude/baseline-wave2-*.out).
set -u
ID=$1 TT=${2:-}
REPO=/c/Users/karti/sumo-rs BR=worktree-agent-$ID
BASE=$(ls -t $REPO/.claude/baseline-wave2-*.out | head -1)
# once a FULL wave2 gate exists (written by fullgate_bg.sh / autogate filler), it is the current baseline: it reflects
# everything merged into wave2 since, including known-failing rows that agents inherit when they merge wave2
[ -s $REPO/.claude/baseline-full.out ] && BASE=$REPO/.claude/baseline-full.out   # only written by a full wave2 run with sane netopts counts
sha=$(git -C $REPO rev-parse --short $BR)
res=$(powershell.exe -ExecutionPolicy Bypass -File 'C:\Users\karti\sumo-rs\tools\gcloud\vm_gate.ps1' -Branch "$BR" ${TT:+-TtRows "$TT"} ${QUICK:+-Quick} 2>&1 | tr -d '\r')
printf '%s\n' "$res" > $REPO/.claude/oc-$ID.lastgate
# failing row names: run_all rows, tool-oracle rows (name<TAB>FAIL), netopts_new rows (name:FAIL), TraCI "FAIL <test>"
# only the gate's own rows: stop at GATE DONE (the agent's agent_run.sh output follows it)
rows() { sed '/GATE DONE/q' | grep -E 'FAIL|PANIC|TIMEOUT|ERROR|^complex failing:' | grep -vE '^PASS=|oracle: PASS=|test result|FAIL=0|^FAIL categories:' | awk '
  /^netopts_new:/ { n=split($0,a," "); for(i=1;i<=n;i++) if (a[i] ~ /:(FAIL|PANIC)$/) { sub(/:(FAIL|PANIC)$/,"",a[i]); print a[i] } next }
  /^complex failing:/ { for(i=3;i<=NF;i++) print $i; next }
  $1=="FAIL" { print $2; next } { print $1 }' | sort -u; }
# the agent's own target rows were never run by the baseline: report them apart, not as regressions
# (plus every tt_ case the branch adds or changes: imported/un-parked cases are new rows, not regressions)
chg=$(git -C $REPO diff --name-only "$(git -C $REPO merge-base wave2 $BR)" $BR -- tools/oracle/cases/ | sed -n 's|^tools/oracle/cases/\(tt_[^/]*\)/.*|\1|p')
tgt=$(printf '%s\n%s\n' "$(tr ' ' '\n' <<<"$TT")" "$chg" | grep . | sed 's|$|/ref|' | sort -u)
fails=$(comm -23 <(rows <<<"$res") <(rows < "$BASE"))
reg=$(comm -23 <(sort -u <<<"$fails") <(sort -u <<<"$tgt") | grep . | tr '\n' ' ')
# complex TraCI tests (names like misc/concurrent) that wave2's bundle lacks were imported by this branch: new, not regressions
reg=$(for r in $reg; do case $r in */ref) ;; */*) git -C $REPO cat-file -e wave2:tools/oracle/complex_bundle/${r%/ref} 2>/dev/null || continue;; esac; echo "$r"; done | tr '
' ' ')
# target rows: compare against ALL failing rows of this run (they usually fail on the baseline too, so 'new failures'
# would hide them), names without /ref; a target row absent from the output was not run and is not a pass either
tn=$(sed 's#/ref$##' <<<"$tgt" | grep . | sort -u)
tfail=$(comm -12 <(rows <<<"$res" | sed 's#/ref$##' | sort -u) <(echo "$tn") | grep . | tr '
' ' ')
tnr=$(for t in $tn; do grep -qF "$t" <<<"$res" || echo "$t"; done | tr '
' ' ')
[ -n "${tnr// /}" ] && tfail="$tfail NOT-RUN: $tnr"
grep -q 'GATE DONE' <<<"$res" || reg="$reg (gate did not finish)"
grep -q 'BUILD FAILED' <<<"$res" && reg="BUILD FAILED $reg"
grep -q 'No space left on device' <<<"$res" && reg="$reg VM-DISK-FULL (infrastructure: re-gate, do not trust this result)"
# a netopts_new run that covered fewer rows than the baseline was cut short (overloaded VM): its row failures are not evidence
nb=$(grep -oP '^netopts_new: PASS=\d+ of \K\d+' "$BASE"); nr=$(grep -oP '^netopts_new: PASS=\d+ of \K\d+' <<<"$res")
[ -n "$nr" ] && [ -n "$nb" ] && [ "$nr" -lt "$nb" ] && reg="$reg NETOPTS-TRUNCATED ($nr of $nb rows ran: infrastructure, re-gate)"
echo "=== $ID ${QUICK:+QUICK }gate of $sha: $(grep -m1 '^PASS=' <<<"$res")"
echo "=== regressions vs wave2 baseline: ${reg:-none}"
if grep -q 'BUILD FAILED' <<<"$res"; then echo "=== target rows: not run (build failed)"
elif [ -n "$tgt" ]; then echo "=== target rows still failing: ${tfail:-none (all target rows PASS)}"; fi
echo "=== full gate output:"
printf '%s\n' "$res"
