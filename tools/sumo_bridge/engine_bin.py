"""Locate the engine binary behind /vap, /rbc and /pedestrians.

Search order: $VISSIM_ENGINE_BIN, next to the sumo binary ($SUMO_BIN),
$CARGO_TARGET_DIR/debug then /release, then PATH. No side effects on import.
"""

import os
import shutil

NAMES = ("vissim-engine.exe", "vissim-engine")


def _in_dir(directory):
    for name in NAMES:
        path = os.path.join(directory, name)
        if os.path.isfile(path):
            return path
    return None


def find(sumo_bin=None):
    """Path to the engine binary, or None when nothing is found."""
    explicit = os.environ.get("VISSIM_ENGINE_BIN")
    if explicit:
        return explicit
    sumo = sumo_bin or os.environ.get("SUMO_BIN")
    if sumo:
        sumo = shutil.which(sumo) or sumo  # a bare "sumo" on PATH still has a directory
        found = _in_dir(os.path.dirname(os.path.abspath(sumo)))
        if found:
            return found
    target = os.environ.get("CARGO_TARGET_DIR")
    if target:
        for profile in ("debug", "release"):
            found = _in_dir(os.path.join(target, profile))
            if found:
                return found
    for name in NAMES:
        found = shutil.which(name)
        if found:
            return found
    return None


def describe(path=None):
    """Short log line naming the engine binary in use."""
    path = path if path is not None else find()
    return "engine binary: %s" % path if path else "engine binary: not found (set VISSIM_ENGINE_BIN)"
