# MBTA bus-stop operations catalog (P05)

This is a **partial, advisory screening catalog**, not a compliance certificate. It summarizes measurable criteria and review triggers from the public MBTA *Bus Stop Planning & Design Guide*, Final, April 2018. The coordinator listed this source for P05. No AASHTO publication text is used, and no publication text is reproduced here.

## Files

- `catalog.json` — sources, coverage, declarative rules, and rule-level test cases.
- `tests/test_catalog.py` — standard-library schema, provenance, threshold, and evaluation tests.

## Run the checks

From the repository root:

```sh
python -m unittest discover -s data/standards/mbta/tests -v
```

No Rust code or SUMO defaults are changed. The catalog is data for the P02 rule engine; it does not alter simulation behavior.

## Rule contract

Each rule contains `id`, `category`, `title`, `rule_kind`, `source`, `edition`, `section`, `applicability`, `severity`, `requirement`, `check`, and `tests`.

- `source` identifies an entry in `sources`; `edition` and `section` are repeated on the rule so a detached rule remains traceable.
- `severity` is `error`, `warning`, or `information`. Preferences and planning factors are not mandatory failures.
- `applicability` is a declarative condition over scenario context. A false condition returns `not_applicable`.
- `check` uses the small condition language below. Missing inputs return `not_evaluated`; they never pass by default.
- `exception` requires both its condition and every listed evidence field. An approved exception is reported as `exception`, not `pass`.
- `tests` use the same condition evaluator as a consumer would. `test_defaults.context` is merged with each test's context.

Supported operators: `eq`, `neq`, `gt`, `gte`, `lt`, `lte`, `between` (inclusive), `in`, `not_in`, `lte_field`, `all`, `any`, `constant`, and `manual`. Fields are dotted paths into the merged test context/input object. `manual` deliberately returns `not_evaluated`.

Expected outcomes are `pass`, `error`, `warning`, `exception`, `information`, `not_evaluated`, and `not_applicable`. A UI must count these separately and link each result to its source and edition.

## Coverage and limits

Automated screening covers selected stop-placement, curb-length, boarding-accessibility, dwell-planning, and bicycle-conflict criteria. Human attestations are identified in the requirement text where site conditions cannot be measured from a network model.

Not evaluated: full ADA/PROWAG or 521 CMR compliance; MUTCD signal/pedestrian timing; Title VI; shelter eligibility; complete turnout geometry; multi-bus berthing calculations; utility, drainage, lighting, signage, and property approvals; or any criterion absent from the cited edition. Existing-stop alteration obligations require project-scope review under Table 5.1.

### Source ambiguity retained

Table 4.1 prints **12 ft** as the standard mid-block length for a 40 ft bus and **100 ft** as its minimum. That ordering is internally inconsistent. `MBTA-BS-LEN-007` therefore remains `manual` / `not_evaluated` pending MBTA clarification; the catalog does not infer 112 ft. The other Table 4.1 values are transcribed directly and independently checked in tests.

### Review authority

The guide requires MBTA and roadway-authority review. Model output must not be presented as approval. Site-specific exceptions need documented authority approval and remain subject to the separate front-door curb-gap check.
