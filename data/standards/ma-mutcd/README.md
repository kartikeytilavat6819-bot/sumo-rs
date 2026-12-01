# Massachusetts MUTCD amendment rules (January 2026)

Machine-readable catalog of the Massachusetts Amendments to the 11th Edition
MUTCD, limited to the areas SUMOLab evaluates: pavement markings, bus lanes,
traffic signals, pedestrian controls, and bicycle facilities.

- Edition: `ma-mutcd-2026` — *The Massachusetts Amendments to the 11th Edition
  of the MUTCD*, January 2026, applied on top of the federal MUTCD 11th Edition
  Revision 1 (December 2025).
- Source: <https://www.mass.gov/lists/mutcd-massachusetts-amendments>
- 46 rules: 16 markings, 10 signals, 10 pedestrian, 6 bicycle, 4 bus.
- Every rule is a paraphrase. No third-party text is reproduced. Page numbers
  are the printed page labels of the amendment PDF (`3-1` is the first page of
  Part 3), so a reviewer can open the PDF and check each rule directly.

## Files

| File | Purpose |
|---|---|
| `catalog.json` | The rules |
| `schema.json` | JSON Schema (2020-12) for the catalog, for editors and tooling |
| `validate.py` | Shape validation plus the evaluator, standard library only |
| `tests/test_catalog.py` | Unit tests: shape, schema, evaluator, sample cases |
| `tests/sample_cases.json` | Hand-written design scenarios with expected verdicts |

## Rule model

```json
{
  "id": "MA-MUTCD-3A.04-02A",
  "category": "markings",
  "section": "3A.04",
  "paragraph": "02A",
  "amendment": "insert",
  "kind": "standard",
  "severity": "error",
  "edition": "ma-mutcd-2026",
  "source_url": "https://www.mass.gov/lists/mutcd-massachusetts-amendments",
  "page": "3-1",
  "applies_to": {"road_class": ["state_highway"], "modes": ["motor_vehicle"]},
  "inputs": [{"name": "normal_line_width_in", "type": "number", "unit": "in"}],
  "checks": [{"op": "eq", "input": "normal_line_width_in", "value": 6}],
  "paraphrase": "..."
}
```

- `id` is `MA-MUTCD-<section>-<paragraph>` and is built from the two fields next
  to it, so a typo cannot silently retarget a rule.
- `kind` is the MUTCD paragraph type (`standard`, `guidance`, `option`,
  `support`). `severity` is derived from it and validated: a **standard** is an
  `error`, **guidance** a `warning`, option and support are `info`. The catalog
  contains no `info` rules yet because no option paragraph in scope carries a
  testable requirement.
- `applies_to` is the scenario selector: road class, speed band, locations,
  modes, and free-text conditions. The rule engine decides *whether* to run a
  rule from this block; `checks` decides *whether the design passes*.
- `checks` are `eq`, `min`, `max`, `range`, `in`, `not_in`. All checks must
  pass. A missing input is a failure, never a skip.
- Checks compare **design values**, not field measurements. A measured 5.9 in
  line is a tolerance question that belongs in the survey layer.

## Running

```bash
python data/standards/ma-mutcd/validate.py
python data/standards/ma-mutcd/validate.py --rule MA-MUTCD-3A.04-02A --input normal_line_width_in=4
python -m unittest discover -s data/standards/ma-mutcd/tests -v
```

The tests prove four things: the catalog is well formed, every rule accepts a
satisfying input set, every individual check can actually fail, and the
hand-written scenarios get the verdict the amendment text implies. When
`jsonschema` is installed the catalog is also checked against `schema.json`;
otherwise that one test is skipped.

## Reporting results

PRODUCT_SWARM requires evaluated, warning, exception, and not-evaluated checks
to be reported separately. The catalog supports this directly:

- **evaluated** — rules whose `applies_to` matched and whose checks passed;
- **warning** — failed `guidance` rules (severity `warning`);
- **exception** — failed `standard` rules (severity `error`) with a recorded
  justification;
- **not evaluated** — rules whose `applies_to` did not match, or rules listed
  under `scope.excludes` and the limitations below.

## Limitations

- `Table 3E-1` (bus lane separation patterns) and the figure-only requirements
  are not in the extracted text. The two bus-lane separation rules therefore
  check that the separation was applied, not which pattern was chosen.
- Figure MA-4H-1, MA-3B-16, MA-3J-07 and similar figures are referenced by
  rules but not encoded; geometry-only requirements are absent rather than
  guessed.
- Procedural rules (Intersection Control Evaluation, eight hours of counts,
  Warrant 1) are encoded as booleans. A rule engine can flag a missing study,
  but cannot verify the study itself.
- Sign size tables, Part 6 temporary traffic control, Part 7 school areas, and
  Part 8 railroad crossings are out of scope.
- This catalog is an engineering aid. It is not a legal opinion and its
  presence says nothing about a project's compliance.
