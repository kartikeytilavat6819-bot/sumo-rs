#!/bin/bash
# Detached gate for one Paseo agent: survives the lead's session ending. Report -> .claude/oc-<ID>.report,
# then a marker .claude/gate-done/<ID> that tools/lead/gate_wait.sh (the lead's watcher) picks up.
#   bash tools/lead/gate_bg.sh <ID> ["tt rows"]
ID=$1 TT=${2:-}
R=/c/Users/karti/sumo-rs/.claude
mkdir -p $R/gate-done
nohup bash -c "bash /c/Users/karti/sumo-rs/tools/lead/paseo_gate.sh '$ID' '$TT' > $R/oc-$ID.report.new.\$\$ 2>&1; mv -f $R/oc-$ID.report.new.\$\$ $R/oc-$ID.report; head -1 $R/oc-$ID.report | grep -q QUICK || cp -f $R/oc-$ID.report $R/oc-$ID.std.report; date +%H:%M > $R/gate-done/$ID" >/dev/null 2>&1 &
disown
echo "gate started: $ID $(git -C /c/Users/karti/sumo-rs rev-parse --short worktree-agent-$ID)"
