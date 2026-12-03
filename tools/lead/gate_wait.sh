#!/bin/bash
# Lead's watcher: exits (printing the agent IDs) as soon as at least one detached gate has finished.
# The lead reads .claude/oc-<ID>.report, sends it to the agent, then deletes .claude/gate-done/<ID>.
D=/c/Users/karti/sumo-rs/.claude/gate-done
mkdir -p $D
for i in $(seq 1 ${1:-700}); do
  if [ -n "$(ls -A $D 2>/dev/null)" ]; then sleep 20; echo "finished gates: $(ls $D | tr '\n' ' ')"; exit 0; fi
  sleep 10
done
echo "no gate finished within the wait"
