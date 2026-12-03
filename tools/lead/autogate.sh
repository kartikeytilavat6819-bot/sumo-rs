#!/bin/bash
# Lead's automatic gater (user: VMs + Kaggle busy all the time, agents never wait for the lead to notice a commit).
# Every 3 min: for each agent ID in .claude/active_ids.txt whose branch tip changed since its last gate and that has no gate
# running, start tools/lead/gate_bg.sh (target tt rows from .claude/ttrows/<ID> if present). Run detached:
#   nohup bash tools/lead/autogate.sh >/dev/null 2>&1 &
R=/c/Users/karti/sumo-rs; L=$R/.claude/lastgated; mkdir -p $L $R/.claude/ttrows
n=0
while true; do
  n=$((n+1)); [ $((n % 15)) -eq 1 ] && bash $R/tools/lead/vm_clean.sh >> $R/.claude/autogate.log 2>&1 &
  [ $((n % 5)) -eq 3 ] && bash $R/tools/lead/autofinish.sh >> $R/.claude/autogate.log 2>&1   # merge finished agents, archive done ones
  [ $((n % 60)) -eq 30 ] && bash $R/tools/lead/housekeep.sh >> $R/.claude/autogate.log 2>&1 &   # hourly housekeeping
  # deliver finished gate results to their agents first (and request re-gates for infrastructure-damaged ones)
  python $R/tools/lead/deliver.py >> $R/.claude/autogate.log 2>&1
  python $R/tools/lead/kaggle_fill.py >> $R/.claude/autogate.log 2>&1   # keep all Kaggle notebooks busy
  powershell.exe -NoProfile -ExecutionPolicy Bypass -File 'C:\Users\karti\sumo-rs\tools\lead\kaggle_watchdog.ps1' >> $R/.claude/autogate.log 2>&1
  for id in $(cat $R/.claude/active_ids.txt 2>/dev/null); do
    tip=$(git -C $R rev-parse --short worktree-agent-$id 2>/dev/null) || continue
    [ "$tip" = "$(cat $L/$id 2>/dev/null)" ] && continue
    [ "$(git -C $R rev-list --count wave2..worktree-agent-$id 2>/dev/null)" = 0 ] && continue   # no own commits yet
    [ "$(ps -ef | grep -F "paseo_gate.sh '$id'" | grep -v grep | wc -l)" -ge 2 ] && continue   # at most 2 gates per agent in flight
    echo "$tip" > $L/$id
    QUICK=1 bash $R/tools/lead/gate_bg.sh "$id" "$(cat $R/.claude/ttrows/$id 2>/dev/null)" >> $R/.claude/autogate.log 2>&1
  done
  # filler (user: VMs as busy as possible): when VM slots are idle, run FULL gates (all tt_ cases) in rotation:
  # wave2 first (fresh full baseline), then each agent branch whose tip has not been full-gated yet
  used=$(ls /c/Users/karti/AppData/Local/Temp/vmgate_runs 2>/dev/null | wc -l)
  fulls=$(ps -ef | grep -oE "Branch '[^']*' -FullRun" | sort -u | wc -l)   # distinct full gates (each spans several processes)
  queued=$(ls /c/Users/karti/.kaggle/gateq 2>/dev/null | grep -c '\.req$')   # agent gates waiting for a slot
  # shortcut: filler OFF (each full run writes ~14 GB of /tmp and filled both VM disks), re-enable after per-case cleanup in run_all
  # filler v2: idle VM slots run STANDARD (regression) gates of agent branches whose tip has none yet: what a merge needs
  # user: every VM slot and Kaggle notebook busy. Standard gates go to a free VM slot, else they queue on Kaggle
  kbusy=$(python -c "import json;print(len(json.load(open(r'C:/Users/karti/.kaggle/gateq/_busy.json'))))" 2>/dev/null || echo 8)
  if [ "$used" -lt 22 ]; then   # Kaggle is filled separately by kaggle_fill.py; this keeps the VM slots full
    for id in $(cat $R/.claude/active_ids.txt 2>/dev/null); do
      tip=$(git -C $R rev-parse --short worktree-agent-$id 2>/dev/null) || continue
      [ "$tip" = "$(cat $R/.claude/stdgated-$id 2>/dev/null)" ] && continue
      [ "$(git -C $R rev-list --count wave2..worktree-agent-$id 2>/dev/null)" = 0 ] && continue
      [ "$(ps -ef | grep -F "paseo_gate.sh '$id'" | grep -v grep | wc -l)" -ge 2 ] && continue
      echo "$tip" > $R/.claude/stdgated-$id
      bash $R/tools/lead/gate_bg.sh "$id" "$(cat $R/.claude/ttrows/$id 2>/dev/null)" >> $R/.claude/autogate.log 2>&1
      break
    done
  fi
  # full-suite rotation (wave2 first, then branches) on spare VM slots; the per-gate reaper keeps disks safe now
  if [ "$used" -lt 22 ] && [ "$fulls" -lt 6 ]; then   # cap 6 (was 8: starved quick gates; 4 left VMs idle with few agents)
    for id in wave2 $(cat $R/.claude/active_ids.txt 2>/dev/null); do
      br=$([ $id = wave2 ] && echo wave2 || echo worktree-agent-$id)
      tip=$(git -C $R rev-parse --short $br 2>/dev/null) || continue
      # re-check a tip after 3 h (flaky rows, interaction with newly merged wave2): keeps idle VM slots on useful work
      [ "$tip" = "$(cat $R/.claude/fullgated-$id 2>/dev/null)" ] && [ -n "$(find $R/.claude/fullgated-$id -mmin -180 2>/dev/null)" ] && continue
      ps -ef | grep -F "Branch '$br' -FullRun" | grep -qv grep && continue
      echo "$tip" > $R/.claude/fullgated-$id   # claim it so the next loop picks another branch
      bash $R/tools/lead/fullgate_bg.sh "$id" >> $R/.claude/autogate.log 2>&1
      break
    done
  fi
  sleep 60
done
