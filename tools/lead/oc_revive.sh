#!/bin/bash
# Restart OpenCode agents that an older oc_agent.sh stopped on the free-usage limit (the current driver
# rotates through free models instead). The new session gets the task plus a continuation note.
cd /c/Users/karti/sumo-rs
while :; do
  for log in .claude/oc-*.log; do
    id=$(basename "$log" .log); id=${id#oc-}
    tail -n 2 "$log" | grep -q 'free usage limit reached: stopping' || continue
    ps -ef | grep -q "[o]c_agent.sh $id " && continue
    task=tools/lead/oc_tasks/$id.md; [ -f "$task" ] || continue
    cont=tools/lead/oc_tasks/${id}_cont.md
    { echo "CONTINUATION: your branch worktree-agent-$id already has commits from an earlier session of this same task (it stopped on a model usage limit). Read them first (git log -p main..HEAD), do not redo them, then continue."; echo; cat "$task"; } > "$cont"
    echo "$(date +%H:%M) revive: restarting $id" >> .claude/oc-revive.log
    echo "$(date +%H:%M) revived by oc_revive.sh with model rotation" >> "$log"
    (OC_RULES=oc_rules_fix.md nohup bash tools/lead/oc_agent.sh "$id" "$cont" 10 >/dev/null 2>&1 &)
    sleep 20
  done
  sleep 120
done
