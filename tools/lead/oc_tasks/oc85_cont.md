CONTINUATION: your branch worktree-agent-oc85 already has commits (and maybe uncommitted edits) from an earlier session of this same task (it stopped on a model usage limit). Read them first (git status; git log -p wave2..HEAD), do not redo them, then continue.

YOUR TARGET: these official SUMO tests (rail) still differ from the official sumo in a full census (C:/Users/karti/sumo-src/tests/sumo, refs from the official sumo). Case names are tt_<path with _> (import with tools/oracle/import_texttest.py if a case is not in tools/oracle/cases yet; refs via the importer's normal path):
- tt_rail_rail_signal_indirect_guard_route_conflict_reroute
- tt_rail_rail_signal_moving_block_protect_bidi
- tt_rail_rerouter_closing_backtrack
- tt_rail_rerouter_closing_blockedStopEdge_skip
- tt_rail_rerouter_closing_dest_unreachable2
- tt_rail_rerouter_closing_dest_unreachable_skip
- tt_rail_rerouter_closing_dest_unreachable_skip2
- tt_rail_rerouter_closing_detour_accept
- tt_rail_rerouter_closing_detour_default
- tt_rail_rerouter_closing_detour_ignoreBrakeGap
- tt_rail_rerouter_closing_detour_onInit
- tt_rail_rerouter_closing_detour_replace
- tt_rail_rerouter_closing_detour_replace2
- tt_rail_rerouter_closing_detour_skip
- tt_rail_rerouter_closing_short_closing_wait
- tt_rail_rerouter_closing_short_rerouter_edge
- tt_rail_rerouter_closing_unreachable_default
- tt_rail_rerouter_closing_unreachable_skip

Find the cause for each in the Rust and fix it faithfully against C:/Users/karti/sumo-src/src, largest group first, one fix per commit; a fix must turn its row PASS in the gate or be reverted. No guards/shortcuts that C++ does not have. Never delete or rewrite other agents' cases. Keep every passing row passing.
