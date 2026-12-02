# Massachusetts landscaping and street trees

`profile.json` is a `StandardsProfile` (schema version 1) loaded by `crates/standards_adapter`
as the `ma-streetscape` catalog.

Massachusetts has **no statewide minimum** number of street trees or planted area. Such amounts
come from local bylaws, ordinances, or permit conditions (DCR, *Guide to Local Tree Bylaws*,
March 2021). So these rules never assume an amount:

| Rule | Check | Without data |
|---|---|---|
| `MA-GREEN-001` | `landscape.street_trees_provided >= landscape.street_trees_required` | not evaluated |
| `MA-GREEN-002` | `landscape.planted_area_provided_sq_ft >= landscape.planted_area_required_sq_ft` | not evaluated |
| `MA-GREEN-003` | removing public shade trees (`public_shade_trees_removed > 0`) needs `tree_warden_hearing_held` (M.G.L. c.87 s.3); exception inside a state highway | not evaluated |

`MA-GREEN-001`/`002` apply only when `landscape.requirement_source` names the local document the
required amount comes from. A required amount without a source stays not evaluated.

## Context fields (`landscape`)

| Field | Type | Meaning |
|---|---|---|
| `requirement_source` | string | Local bylaw/ordinance/permit section the required amounts come from |
| `street_trees_required` | number | Required street trees in the project limits |
| `street_trees_provided` | number | Street trees in the design |
| `planted_area_required_sq_ft` | number | Required landscaped/planted area, sq ft |
| `planted_area_provided_sq_ft` | number | Landscaped/planted area in the design, sq ft |
| `public_shade_trees_removed` | number | Public shade trees the design cuts down or removes |
| `tree_warden_hearing_held` | boolean | The c.87 s.3 public hearing has been held |
| `within_state_highway` | boolean | Trees are within a state highway (MassDOT care and control) |

The P10 scenario document cannot carry these yet (gap: needs a `landscape` block, owner P10).
Until it does, pass them as extra context: `standards-eval --context landscape.json --scenario s.json`
with `{"landscape": {...}}`, or `Adapter::evaluate_scenario_report_with`. Extra context may add
keys but never replace a value derived from the scenario.
