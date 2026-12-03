#!/bin/bash
# Every 30 min from autogate.sh: free gate leftovers on both VMs (2026-11-22 both disks hit 100% and every gate failed).
# Removes only snapshots older than 30 min and per-slot scratch dirs untouched for 60 min (running gates write constantly).
export CLOUDSDK_CORE_ACCOUNT=kartikeytilavat6819@gmail.com CLOUDSDK_CORE_PROJECT=project-b17b0335-3081-4c61-89b
for vm in "sumo-gate us-central1-a"; do   # sumo-gate2 stopped (owner, 2026-11-24)
  set -- $vm
  free=$(timeout 300 gcloud compute ssh "$1" --zone "$2" --quiet --command 'git -C ~/gaterepo.git fetch -q https://github.com/kartikeytilavat6819-bot/sumo-rs.git "+refs/heads/*:refs/gh/*" 2>/dev/null; sudo find /tmp/score* /tmp/netopts2_* /tmp/dua* -type f -size +1M -mmin +15 -delete 2>/dev/null; sudo find /tmp/score* -type f -size +100M -mmin +8 -delete 2>/dev/null; sudo find /tmp /home/gate -maxdepth 1 -name "*.tgz" -mmin +30 -delete; for d in /tmp/score[0-9]* /tmp/netopts2_* /tmp/dua[0-9]* /tmp/traci[0-9]* /tmp/complex[0-9]* /tmp/genpoly[0-9]* /tmp/jtr[0-9]* /tmp/*_o[0-9]*; do [ -d "$d" ] && [ -z "$(find "$d" -mmin -60 -print -quit 2>/dev/null)" ] && sudo rm -rf "$d"; done; df -h / | tail -1 | awk "{print \$4}"' 2>/dev/null | tail -1)
  echo "$(date +%H:%M) vm_clean $1: ${free:-unreachable} free"
done
