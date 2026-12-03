#!/usr/bin/env bash
# Decompile PTV DLLs headlessly on a big machine, in the layout the local tooling reads.
#
#   GHIDRA_HOME=/opt/ghidra ./run_decompile.sh /path/to/out Simulation.dll Network.dll
#
# Each DLL gets its own project so one failure cannot poison the others.
set -uo pipefail

GHIDRA_HOME="${GHIDRA_HOME:-/opt/ghidra}"
OUT_ROOT="${1:?usage: run_decompile.sh <out_root> <dll> [dll...]}"
shift

HERE="$(cd "$(dirname "$0")" && pwd)"
ANALYZE="$GHIDRA_HOME/support/analyzeHeadless"
[ -x "$ANALYZE" ] || { echo "no analyzeHeadless at $ANALYZE (set GHIDRA_HOME)"; exit 1; }
mkdir -p "$OUT_ROOT"

fail=0
for dll in "$@"; do
  base="$(basename "$dll" .dll)"
  out="$OUT_ROOT/$base"
  proj="$(mktemp -d)"
  echo "=== $base"
  if "$ANALYZE" "$proj" "$base" \
        -import "$dll" \
        -scriptPath "$HERE" \
        -postScript export_decompile.py "$out" \
        -deleteProject; then
    n=$(python3 -c "import json,sys;print(len(json.load(open('$out/decompile-index.json'))['functions']))" 2>/dev/null || echo 0)
    echo "    ok: $n functions"
  else
    echo "    FAILED: $base"
    fail=1
  fi
  rm -rf "$proj"
done
exit $fail
