# Standards rule engine

`standards` defines a versioned, JSON-serializable profile and evaluates its rules
without executing code or changing SUMO behaviour. Catalogs provide human-authored
summaries and citations; this crate does not contain standards publication text.

## Profile shape

```json
{
  "schema_version": 1,
  "id": "example-profile",
  "name": "Synthetic example",
  "jurisdiction": "US-TEST",
  "version": "1",
  "sources": [
    {
      "id": "example-source",
      "publisher": "Example publisher",
      "title": "Synthetic document",
      "version": {
        "edition": "First edition",
        "revision": "A",
        "effective_on": "2026-01-01"
      },
      "url": "https://example.invalid/document"
    }
  ],
  "rules": [
    {
      "id": "example-width",
      "title": "Synthetic width check",
      "requirement": "The example width must be at least 3 metres.",
      "citation": {
        "source_id": "example-source",
        "section": "1.1"
      },
      "severity": "error",
      "applicability": { "kind": "always" },
      "check": {
        "kind": "automatic",
        "predicate": {
          "kind": "compare",
          "field": "facility.width_m",
          "operator": "gte",
          "value": 3.0
        }
      },
      "exceptions": []
    }
  ]
}
```

Field paths use dot-separated object keys and array indexes, such as
`facility.lanes.0.width_m`. Supported predicates are `always`, `never`, `exists`,
`compare`, `in`, `all`, `any`, and `not`. Ordered comparisons require JSON numbers.
Missing fields and unusable value types produce an unknown result rather than a
violation. `all` and `any` use three-valued logic, so an unknown branch does not
hide a decisive `false` or `true` branch.

## Evaluation

```rust
use serde_json::json;
use standards::{RuleEngine, RuleOutcome};

let profile_json = std::fs::read_to_string("profile.json")?;
let engine = RuleEngine::from_json(&profile_json)?;
let report = engine.evaluate(&json!({"facility": {"width_m": 2.5}}));
assert_eq!(report.results[0].outcome, RuleOutcome::Violation);
assert_eq!(report.summary.violations, 1);
```

Results retain profile rule order and include the rule citation. Summary counts
separate evaluated checks (`passed`, `violations`, `warnings`) from `exceptions`,
`not_applicable`, and `not_evaluated`. Manual checks and undecidable predicates
are `not_evaluated`; they are never reported as compliance.

`RuleEngine::new` and `RuleEngine::from_json` reject unsupported schema versions,
duplicate identifiers, missing required fields, invalid predicates, and citations
to unknown sources.

## Checks

```sh
cargo test -p standards
```

The tests use synthetic data only and do not assert full regulatory compliance.
