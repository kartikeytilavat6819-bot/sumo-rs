#!/bin/bash
# Hourly housekeeping (user: housekeeping is the lead's job). Run from autogate.sh every 60 loops.
# Only removes things that can be regenerated or are fully merged: never an unmerged branch or a dirty worktree.
R=/c/Users/karti/sumo-rs
cd $R || exit 0
# 1) worktrees of non-active agents whose branch is merged into wave2 and whose tree is clean (branch + commits stay)
active="$(sed 's/^/agent-/' .claude/active_ids.txt | tr '\n' ' ') agent-oc92 agent-oc94 agent-oc96 wave2"
git branch --merged wave2 --format='%(refname:short)' > /tmp/hk_merged.txt
n=0
while IFS=$'\t' read w b; do
  d=$(basename "$w"); case " $active " in *" $d "*) continue;; esac
  [ "$w" = "C:/Users/karti/sumo-rs" ] && continue
  grep -qx "$b" /tmp/hk_merged.txt || continue
  [ -z "$(git -C "$w" status --porcelain 2>/dev/null | grep -vE 'opencode.jsonc|\.oc_')" ] || continue
  git worktree remove --force "$w" >/dev/null 2>&1 && n=$((n+1))
done < <(git worktree list --porcelain | awk '/^worktree /{w=$2} /^branch /{sub("refs/heads/","",$2); print w"\t"$2}')
# 2) Kaggle queue: results/claims older than 2 days; upload scratch older than 4 h
find ~/.kaggle/gateq -maxdepth 1 -type f \( -name '*.result' -o -name '*.withdrawn' -o -name '*.taken' \) -mtime +2 -delete 2>/dev/null
find /d/sumo-tmp -maxdepth 1 -type d -name 'gateq_w_*' -mmin +240 -exec rm -rf {} + 2>/dev/null
find /d/sumo-tmp /c/Users/karti/AppData/Local/Temp -maxdepth 1 -type f \( -name 'worktree-agent-*.tgz' -o -name 'worktree-agent-*.bundle' -o -name 'wave2-*.bundle' \) -mmin +240 -delete 2>/dev/null
# 3) old delivered-message copies
find $R/.claude/delivered -type f -mtime +1 -delete 2>/dev/null
echo "$(date +%H:%M) housekeep: removed $n merged worktrees; C: $(df -h /c | tail -1 | awk '{print $4}') free, D: $(df -h /d | tail -1 | awk '{print $4}') free"
