"""Compatibility shim: re-export scenario_compiler module."""
import importlib.util
import os
import sys

_ROOT = os.path.dirname(os.path.abspath(__file__))
_spec = importlib.util.spec_from_file_location("_scenario_compiler", os.path.join(_ROOT, "scenario_compiler.py"))
_mod = importlib.util.module_from_spec(_spec)
sys.modules["scenario_compiler"] = _mod
_spec.loader.exec_module(_mod)
from scenario_compiler import *  # noqa: F401,F403
