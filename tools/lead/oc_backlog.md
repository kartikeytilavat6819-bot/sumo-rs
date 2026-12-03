# Lead backlog (2026-11-21): next agent tasks, in order

When a Paseo agent replies DONE (or gives up), start a new opencode-go/hy4-flash-free agent on the first unclaimed item here
(worktree from wave2, task file in oc_tasks/, brief in .oc_task.md). Counts come from PENDING markers on wave2 59d375f56.

| # | Task | Cases | PENDING reason (first line) | Claimed by |
|---|---|---|---|---|
| 1 | Multi-modal person stages (MSStageDriving/Walking/Trip, MSTransportable) | 20 | "Multi-modal person stage handling in the Rust port is not yet faithful" | oc101 (in agent-oc94 dir) |
| 2 | Bluelight device (rescue/emergency vehicles) | 11 | "Bluelight device behaviour differs" | oc102 (D:\sumo-wt) |
| 3 | Stationfinder device rerouting | 7 | "Stationfinder rerouting behaviour differs" | oc103 (D:\sumo-wt) |
| 4 | FCD-replay device (vehicle mapping, person trips) | 5 | "FCD-replay device is incompletely ported" | oc104 (D:\sumo-wt) |
| 5 | Harness: compare error-exit tests (official exits non-zero) by console/error text instead of parking them. Includes the active rows tt_basic_routes_parsing_nested_ref and tt_basic_routes_parsing_repeat_stops_no_period (official 1.28.0 errors identically and writes empty refs; oc96 measured; run_all reports them as sim-PANIC) | ~220 | "error-message test", "official sumo exit N: Error:", "expected-error test" | oc105 (D:\sumo-wt) |
| 6 (merged into 5) | Deprecated-output warnings (VTypeProbes, raw netstate dumps) parked only because of the warning exit | 17 | "official sumo exit N: Warning: ... deprecated" | |

| 7 | Import missing official tests: basic | ~227 | (not imported) | oc106 (D:) |
| 8 | Import missing official tests: cf_model | ~178 | (not imported) | oc107 (D:) |
| 9 | Import missing official tests: extended | ~195 | (not imported) | oc108 (D:) |
| 10 | Import missing official tests: small gaps in bugs/tls/output/devices/... | ~200 | (not imported) | oc109 (D:) |
| 11 | Official tool test suites coverage (netconvert/duarouter/polyconvert/...) | ? | (coverage gap) | oc109 (D:) |
| 12 | Official TraCI/complex tests coverage | ? | (coverage gap) | oc100 |
| 14 | Parked rerouting leftovers (depart_beyond_arrival, tlsPenalty_0.5, randomCircling, loaded_weights, persons, persons_router_pending) | 6 | various | oc103 |
| 15 | Official netconvert test coverage | ? | (coverage gap) | oc92 |
| 16 | Extended/rerouter parking group import | ~37 | (not imported) | oc106 |
| 17 | After oc105 merges: make run_netopts_new.sh score EXPECT_EXIT rows by error text (oc91's 29 netconvert error rows are exit-code-only until then) | 29 | harness | oc91 |
| 18 | VERSION AUDIT A: port release-1.28.0 behaviour where ours follows the post-release snapshot (netbuild/netwrite/netload/netimport/polyconvert/router/utils, 75 files) | 75 | version | oc111 (agent-oc92 dir) |
| 19 | VERSION AUDIT B: same for microsim/mesosim/libsumo/traci-server/foreign | 89 | version | oc112 (D:) |
| MAIN | Before merging wave2 into main: `git rm tools/kaggle/agent_run.sh` (an empty no-op placeholder arrived in wave2 with oc105's merge; agents cannot delete files) and check no other probe/debug files are in the tree | - | lead | lead |
| ESC | Escalations to Claude Haiku (low) via Paseo claude provider (user, 2026-11-21; opencode-go Haiku hit its monthly limit): oc93-H (agent e79e3fa8) took over the rail hang in agent-oc93's workspace; keep the hy4 oc93 agent (086f886d) IDLE so two agents never edit one branch | - | escalation | oc93-H |
| 13 | Official sumo/meta tests | 27 | (not imported) | oc110 (agent-oc96 dir, agent f7606609) |

Not workable here: JuPedSim (no C API bindings, 18 + 6 segfaulting in official sumo).
Task 5 edits tools/oracle (harness): it is the one task allowed to touch tools/, and must not change any existing PASS row.
