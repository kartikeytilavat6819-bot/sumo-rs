#!/bin/bash
# Detached FULL gate (all official tt_ cases, VM only) for one agent branch or wave2; used by autogate.sh to fill idle
# VM slots with regression checks the per-commit agent gates skip.
#   bash tools/lead/fullgate_bg.sh <ID|wave2>
# Report -> .claude/full-<ID>.report; regressions vs .claude/baseline-full.out (written from the first full wave2 gate);
# marker .claude/full-done/<ID> for deliver.py.
ID=$1; R=/c/Users/karti/sumo-rs/.claude; mkdir -p $R/full-done
BR=$([ "$ID" = wave2 ] && echo wave2 || echo worktree-agent-$ID)
nohup bash -c "
res=\$(powershell.exe -ExecutionPolicy Bypass -File 'C:\\Users\\karti\\sumo-rs\\tools\\gcloud\\vm_gate.ps1' -Branch '$BR' -FullRun 2>&1 | tr -d '\\r')
sha=\$(sed -n 1p <<<\"\$res\" | awk '{print \$2}' | grep -xE '[0-9a-f]{7,40}'); [ -n \"\$sha\" ] || sha=\$(git -C /c/Users/karti/sumo-rs rev-parse --short '$BR')   # commit vm_gate actually tested (first output line: <branch> <sha>); the tip can move during the run
printf '%s\n' \"\$res\" > $R/full-$ID.out
rows() { sed '/GATE DONE/q' | grep -E 'FAIL|PANIC|TIMEOUT|ERROR' | grep -vE '^PASS=|oracle: PASS=|test result|FAIL=0|^FAIL categories:' | awk '/^netopts_new:/{n=split(\$0,a,\" \");for(i=1;i<=n;i++) if(a[i]~/:(FAIL|PANIC)\$/){sub(/:(FAIL|PANIC)\$/,\"\",a[i]);print a[i]} next} \$1==\"FAIL\"{print \$2;next}{print \$1}' | sort -u; }
reg=''; [ -f $R/baseline-full.out ] && reg=\$(comm -23 <(rows <<<\"\$res\") <(rows < $R/baseline-full.out) | tr '\n' ' ')
if [ '$ID' = wave2 ] && grep -q 'GATE DONE' <<<\"\$res\" && ! grep -q 'No space left' <<<\"\$res\" && [ \$(grep -oP 'netopts_new: PASS=\K[0-9]+' <<<\"\$res\" || echo 0) -gt 1400 ] && grep -q 'complex suite oracle' <<<\"\$res\"; then cp $R/full-$ID.out $R/baseline-full.out; fi
{ echo \"=== FULL gate of $BR \$sha: \$(grep -m1 '^PASS=' <<<\"\$res\")\"; echo \"=== new failures vs full wave2 baseline: \${reg:-none}\"; grep -q 'GATE DONE' <<<\"\$res\" || echo '=== (gate did not finish)'; } > $R/full-$ID.report
echo \$sha > $R/fullgated-$ID
date +%H:%M > $R/full-done/$ID
" >/dev/null 2>&1 &
disown
echo "full gate started: $ID"
