# Export every decompiled function of the current program.
#
# Run under Ghidra headless:
#   analyzeHeadless <proj> <name> -import <dll> -postScript export_decompile.py <out_dir>
#
# Produces the same layout the local tooling already reads:
#   <out_dir>/decompile-index.json      {version, target_sha256, provider, functions[]}
#   <out_dir>/functions/0x<addr>.c      one file per function
# @category Export
# @runtime PyGhidra

import hashlib
import json
import os

from ghidra.app.decompiler import DecompInterface
from ghidra.util.task import ConsoleTaskMonitor

VERSION = 1


def sha256_bytes(data):
    return hashlib.sha256(data).hexdigest()


def main():
    args = getScriptArgs()
    if not args:
        printerr("usage: export_decompile.py <out_dir>")
        return
    out_dir = os.path.abspath(args[0])
    func_dir = os.path.join(out_dir, "functions")
    os.makedirs(func_dir, exist_ok=True)

    program = currentProgram
    decomp = DecompInterface()
    decomp.openProgram(program)
    monitor = ConsoleTaskMonitor()

    entries = []
    listing = program.getListing()
    for func in listing.getFunctions(True):
        addr = func.getEntryPoint().toString()
        code = None
        try:
            res = decomp.decompileFunction(func, 120, monitor)
            if res is not None and res.decompileCompleted():
                code = res.getDecompiledFunction().getC()
        except Exception as e:  # keep going; record why this one is missing
            code = None
            err = str(e)
        if code is None:
            entries.append({
                "address": addr,
                "name": func.getName(),
                "status": "failed",
                "relative_path": None,
                "sha256": None,
                "body": {"available": False, "ranges": [], "non_contiguous": False},
                "limitations": ["decompiler returned no body"],
            })
            continue

        rel = "functions/%s.c" % addr
        blob = code.encode("utf-8", "replace")
        with open(os.path.join(out_dir, "functions", addr + ".c"), "wb") as f:
            f.write(blob)
        entries.append({
            "address": addr,
            "name": func.getName(),
            "status": "written",
            "relative_path": rel,
            "sha256": sha256_bytes(blob),
            "body": {
                "available": True,
                "ranges": [{"start": addr, "end": func.getBody().getMaxAddress().toString()}],
                "non_contiguous": not func.getBody().isContiguous(),
            },
            "limitations": ["Pseudocode is Ghidra decompiler output, not original source."],
        })

    index = {
        "version": VERSION,
        "target_sha256": program.getExecutableSHA256(),
        "provider": {"id": "ghidra", "name": "Ghidra", "version": getGhidraVersion()},
        "layout": "address",
        "layout_status": "address",
        "limitations": [],
        "functions": entries,
    }
    with open(os.path.join(out_dir, "decompile-index.json"), "w", encoding="utf-8") as f:
        json.dump(index, f, indent=2)
    print("exported %d functions to %s" % (len(entries), out_dir))


main()
