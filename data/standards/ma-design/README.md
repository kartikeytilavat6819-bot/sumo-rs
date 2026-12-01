# Massachusetts geometric design rules (E-20-001 + PDDG)

Machine-readable catalog for P04. It records the pedestrian and bicycle minimum widths,
bicycle facility triggers, transit access and priority criteria, and the design-context inputs
that those checks depend on, taken from public MassDOT documents.

No AASHTO publication text is ingested. Where MassDOT guidance points at an AASHTO guide, the
rule is either omitted or captured only through the MassDOT provision that restates it.

## Files

| File | Purpose |
|---|---|
| `profile.json` | The catalog: 4 sources, 48 rules, citations, applicability predicates, severities, exceptions. |
| `context.schema.json` | JSON Schema for the evaluation context: every input field, unit, and derivation. |
| `tests/fixtures.json` | Base context plus 91 cases that patch it and assert rule outcomes. |
| `tools/validate.py` | Structural validation, rule evaluation, and fixture runner. |

`profile.json` matches the `StandardsProfile` schema of `crates/standards` (schema version 1), so
`RuleEngine::from_json` can load it unchanged once P02 merges.

## Sources

| ID | Document | Version | Used for |
|---|---|---|---|
| `massdot-e-20-001` | Engineering Directive E-20-001, *Controlling Criteria and Design Justification Process* | Issued 2020-01-02 | Pedestrian, bicycle, and transit requirements; 1500 ft continuity; facility widths (Exhibit 6) |
| `massdot-pddg-ch3` | PDDG Chapter 3, *Basic Design Controls* | Current web edition, retrieved 2026-11-30 | Area type, roadway type, design year, demand inputs, accessible bus pad |
| `massdot-pddg-ch6` | PDDG Chapter 6, *Intersections* | Current web edition, retrieved 2026-11-30 | Crosswalk marking, stop bar setback, curb ramp landings, bus stop placement |
| `massdot-pddg-ch5-2006` | PDDG Chapter 5, *Cross-Section and Roadside Elements* | 2006 edition, **legacy** | Superseded sidewalk and bike lane width guidance |

Citations use the heading printed in the document plus a bullet or page locator, because the
retrieved Markdown/OCR text does not preserve PDDG section numbers. Verify against the published
PDF before the catalog is used for a real submission.

## Rule groups

| Group | Count | Content |
|---|---|---|
| `MA-PED-*` | 13 | Both-sides requirement, 5 ft clear width, crosswalk marking, 1500 ft side-street continuity, curb ramp landings, stop bar setback, crossing prohibitions |
| `MA-BIKE-*` | 15 | Service for every direction, five separation triggers, Exhibit 6 widths, 1500 ft continuity |
| `MA-TRANSIT-*` | 9 | Owner review, 250 ft accessible crossing, shelter/bench at 100 boardings, priority at 15 min headways, bus pad, curb space, corner clearances, far-side preference |
| `MA-CTX-*` | 4 | Design-context completeness, design horizon, design-hour basis, transit forecast |
| `MA-LEG-*` | 7 | Superseded 2006 sidewalk, bike lane, and shoulder widths |

44 rules are evaluated automatically; 4 are `manual` and always report `not_evaluated` with the
reason a designer must confirm.

The five `MA-BIKE-*` separation triggers are separate rules because E-20-001 lists them as separate
bullets, so one cross-section that fails several triggers reports several violations. Aggregate by
cross-section, not by rule count, when showing a single finding to a user.

## How legacy Chapter 5 is marked

Chapter 5 (2006) predates the current PDDG and must not be presented as current guidance. Every
rule derived from it carries four independent markers:

1. `citation.source_id` is `massdot-pddg-ch5-2006`, whose `version.revision` reads
   `legacy: superseded by current PDDG Chapter 5`.
2. The rule id is in the `MA-LEG-` group.
3. The severity is `warning`, never `error`.
4. The requirement text starts with `Legacy 2006 guidance (superseded):`.

`tools/validate.py` enforces all four, in both directions: a rule citing the 2006 source must be
`MA-LEG` and `warning`, and an `MA-LEG` rule must cite that source.

## Severity and outcomes

`severity` is `error` for an E-20-001 "shall" or a PDDG requirement, and `warning` for
"should"/"desirable"/"typical" guidance and for legacy values.

An `error` outcome means the design does not meet the cited MassDOT standard. It does not mean the
project is prohibited: E-20-001 routes a departure through the Design Justification Workbook and,
depending on the criterion and project, approval by the Chief Engineer, the Secretary of
Transportation, or FHWA. The catalog does not model that approval process.

Outcomes are reported separately as `passed`, `violation`, `warning`, `exception`,
`not_applicable`, and `not_evaluated`. A missing input yields `not_evaluated`, never a pass, so the
catalog cannot be read as a compliance certificate. Do not report the six counts as one number.

## Design-context inputs

The PDDG treats area type, roadway type, target/design speed, design year, and modal demand as
design controls, not as compliance checks. They appear in two places:

* `context.schema.json` documents all inputs, including the derived fields (`area.is_urbanized`,
  `roadway.directions_without_bike_service`, `intersection.unmarked_signalized_legs_count`,
  `project.design_horizon_years`, and similar) that a cross-section model must compute before
  evaluation.
* `MA-CTX-001` checks that the required controls are present, so the UI can show "context
  incomplete" instead of silently passing rules whose inputs are absent.

`area.is_urbanized` is deliberately separate from `area.type`: E-20-001 uses census urbanized areas
and urban clusters, while the PDDG uses nine illustrative area types, and a rural village can sit
inside an urban cluster.

## Tests

```
python data/standards/ma-design/tools/validate.py
```

The runner checks that ids are unique and well formed, every citation resolves to a declared
source, every predicate is structurally valid, every predicate field is documented in the context
schema, every source is cited, and the legacy markers hold. It then evaluates all 91 fixtures with
the same three-valued logic as the Rust engine and requires:

* every rule has at least one fixture;
* every automatic rule has a passing case and a failing or unknown-input case;
* every manual rule has a `not_evaluated` case.

Threshold cases sit on the boundary (5 ft passes, 4.9 ft fails; 40 mph and 10,000 vpd trigger;
65 ft and 110 ft curb bounds; 250 ft crossing distance; 15 min headway).

## Not evaluated here

* E-20-001 project applicability and exemptions (Exhibits 1, 3, and 5), and the Design Justification
  Workbook workflow. The catalog states the standard; it does not decide whether the project is
  subject to it.
* Current PDDG Chapter 5. Only the 2006 edition was available, so its sidewalk and bike lane widths
  are recorded as legacy; current Chapter 5 values beyond E-20-001 are missing.
* MUTCD marking design details, shared-use path design (PDDG Chapter 11), separated bike lane
  intersection treatments (P06), and MBTA stop spacing and dwell (P05).
* AASHTO content of any kind.

## Known limits

* The 2025 web edition has no stable printed date; it is recorded as the retrieved copy. Refresh the
  `version.revision` fields when the catalog is re-verified.
* E-20-001 applies to projects not yet advertised for construction, with an exemption for projects at
  25 percent approval by 2019-12-31. The catalog does not encode that date logic.
* Several PDDG thresholds are guidance ranges rather than minima (65-110 ft curb space, 4-6 second
  boarding). Those rules are `warning`, and their fixture cases test only the bounds that the text
  states.
