#!/bin/bash
# Auto-finish (user: "when an agent finishes, combine its work, gate it, delete the agent and free its files").
# Run from autogate.sh every 5 loops. For each active agent ID:
#   * its latest STANDARD (non-quick) gate is of its current tip and reports no regressions -> merge the branch into
#     wave2 (probe script dropped), push wave2, tell the agent to `git merge wave2` and continue;
#   * if that gate also shows all its target rows passing -> archive the agent and remove its worktree.
# Non-trivial merge conflicts are aborted and sent back to the agent to resolve.
R=/c/Users/karti/sumo-rs; C=$R/.claude; W=$C/worktrees/wave2; P=/c/Users/karti/.local/bin/paseo.cmd
send() { local aid=$(awk -v i="$1" '$1==i{print $2}' $C/agent_ids.tsv); [ -n "$aid" ] && $P send "$aid" --prompt "$2" --behavior steer --no-wait >/dev/null 2>&1; }
for id in $(cat $C/active_ids.txt 2>/dev/null); do
  rep=$C/oc-$id.std.report; [ -f "$rep" ] || continue   # latest STANDARD gate (quick gates overwrite oc-ID.report)
  head -1 "$rep" | grep -q 'QUICK' && continue                       # need a standard regression gate
  sha=$(head -1 "$rep" | grep -oE 'gate of [0-9a-f]+' | awk '{print $3}'); [ -n "$sha" ] || continue
  br=worktree-agent-$id; tip=$(git -C $R rev-parse --short $br 2>/dev/null) || continue
  git -C $R merge-base --is-ancestor $sha $br 2>/dev/null || continue  # gated commit must be on the branch (merge that verified commit, not later ones)
  [ "$(cat $C/autofinished-$id 2>/dev/null)" = "$sha" ] && continue  # already handled this gated commit
  sed -n 2p "$rep" | grep -qE 'baseline: none *$' || continue        # no regressions
  ahead=$(git -C $R rev-list --count wave2..$sha)
  # agents' debug probes inside the Rust code (env-gated or not) must not reach wave2/main
  dbg=$(git -C $R diff wave2...$sha -- crates | grep -cE '^\+.*(eprintln!\("OC[0-9]|OC[0-9]+(DBG|PROBE|_DEBUG|_TRACE|_COUNT|_DUMP))')
  if [ "${dbg:-0}" -gt 0 ]; then echo "$sha" > $C/autofinished-$id
    send $id "Your branch is regression-free at $sha but still contains $dbg line(s) of OC-prefixed debug probes in crates/ (eprintln!(\"OC..\") or OC.._DUMP/_DEBUG/_TRACE env switches). Remove them (keep the fix), commit; the next clean standard gate merges you automatically."
    echo "autofinish: $id has debug probes, sent back"; continue; fi
  [ -n "$(git -C $W status --porcelain --untracked-files=no)" ] && { echo "autofinish: wave2 worktree dirty, skip"; break; }
  if [ "$ahead" -gt 0 ]; then
    if ! git -C $W merge -q --no-edit -m "Merge $br at $sha (gated clean) into wave2" $sha >/dev/null 2>&1; then
      u=$(git -C $W diff --name-only --diff-filter=U)
      if [ "$u" = "tools/kaggle/agent_run.sh" ]; then git -C $W rm -q tools/kaggle/agent_run.sh && git -C $W commit -q --no-edit
      else git -C $W merge --abort; echo "$sha" > $C/autofinished-$id
        send $id "Your branch is regression-free (standard gate of $sha) and ready to merge, but it conflicts with wave2 in: $(echo $u | tr '\n' ' '). Please run \`git merge wave2\` in your worktree, resolve faithfully (keep both sides' fixes), commit; the next clean standard gate merges you automatically."
        echo "autofinish: $id conflict ($u), sent back"; continue; fi
    fi
    git -C $W ls-files --error-unmatch tools/kaggle/agent_run.sh >/dev/null 2>&1 && git -C $W rm -q tools/kaggle/agent_run.sh && git -C $W commit -q -m "drop probe script after merging $br (lead)"
    git -C $R push -q origin wave2 2>/dev/null
    echo "autofinish: merged $id $sha into wave2 ($ahead commits)"
  fi
  echo "$sha" > $C/autofinished-$id
  # also require that none of its target rows fails in the latest FULL wave2 run (a gate-side check once said PASS
  # while the rows still failed); rows fixed by this merge clear in the next full run, then the agent is archived
  bfail=$(sed '/GATE DONE/q' $C/baseline-full.out 2>/dev/null | grep -aE 'FAIL|PANIC|TIMEOUT|^complex failing:' | awk '/^complex failing:/{for(i=3;i<=NF;i++)print $i;next} $1=="FAIL"{print $2;next}{print $1}' | sed 's#/ref$##' | sort -u)
  still=$(tr ' ' '
' < $C/ttrows/$id 2>/dev/null | sed 's#/ref$##' | grep -E '^[a-z]' | sort -u | comm -12 - <(echo "$bfail") | tr '
' ' ')
  if [ "$sha" = "$tip" ] && sed -n 3p "$rep" | grep -q 'none (all target rows PASS)' && [ -z "${still// /}" ]; then
    aid=$(awk -v i="$id" '$1==i{print $2}' $C/agent_ids.tsv)
    [ -n "$aid" ] && $P archive "$aid" >/dev/null 2>&1
    sed -i "/^$id$/d" $C/active_ids.txt; sed -i "/^$id\t/d" $C/agent_ids.tsv
    wt=$(git -C $R worktree list --porcelain | awk -v b="refs/heads/$br" '/^worktree /{w=$2} $0=="branch "b{print w}')
    [ -n "$wt" ] && [ -z "$(git -C "$wt" status --porcelain 2>/dev/null | grep -vE 'opencode.jsonc|\.oc_')" ] && git -C $R worktree remove --force "$wt" >/dev/null 2>&1
    echo "autofinish: $id DONE (all target rows pass): archived, worktree freed"
  else
    send $id "Your fixes up to $sha are merged into wave2 (regression-free). Run \`git merge wave2\` in your worktree to pick up everyone else's merged work, then continue with your remaining failing target rows."
  fi
done
