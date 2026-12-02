//! Loading of the Massachusetts public catalogs as `standards::StandardsProfile`s.
//!
//! The catalogs are authored as data and each carries its own compact predicate
//! syntax: the MBTA and bike catalogs use `operator`/`field`/`value`/`conditions`,
//! the MUTCD catalog uses `op`/`input`/`value`. This module translates that
//! syntax once, at load time, into the declarative schema the rule engine
//! evaluates, keeping rule ids, citations, severities, and exceptions intact.

use serde::Deserialize;
use serde_json::Value;
use standards::{
    Check, Citation, ComparisonOperator, DocumentVersion, Predicate, Rule, RuleError,
    RuleException, RuleSeverity, SCHEMA_VERSION, StandardSource, StandardsProfile,
};

pub struct CatalogSet {
    pub profiles: Vec<(String, StandardsProfile)>,
}

/// Load the Massachusetts MUTCD, MassDOT design, MBTA, bike, and streetscape catalogs.
pub fn load_massachusetts() -> Result<CatalogSet, RuleError> {
    let mut profiles = Vec::new();

    // The MassDOT design profile is already stored in the standards profile schema.
    let design: StandardsProfile =
        serde_json::from_str(include_str!("../../../data/standards/ma-design/profile.json"))
            .map_err(|error| RuleError::InvalidJson(error.to_string()))?;
    profiles.push(("ma-design".to_owned(), design));

    profiles.push((
        "ma-mutcd".to_owned(),
        convert_mutcd(include_str!("../../../data/standards/ma-mutcd/catalog.json"))?,
    ));
    profiles.push((
        "mbta".to_owned(),
        convert_catalog(
            include_str!("../../../data/standards/mbta/catalog.json"),
            "mbta-ma",
            "MBTA bus-stop operations",
        )?,
    ));
    profiles.push((
        "ma-bike".to_owned(),
        convert_catalog(
            include_str!("../../../data/standards/ma-bike/catalog.json"),
            "ma-bike",
            "Massachusetts bicycle facilities",
        )?,
    ));

    let streetscape: StandardsProfile = serde_json::from_str(include_str!(
        "../../../data/standards/ma-streetscape/profile.json"
    ))
    .map_err(|error| RuleError::InvalidJson(error.to_string()))?;
    profiles.push(("ma-streetscape".to_owned(), streetscape));

    Ok(CatalogSet { profiles })
}

// ---- MBTA and bike catalogs ----

#[derive(Deserialize)]
struct CatalogFile {
    #[serde(default)]
    jurisdiction: Option<String>,
    #[serde(default)]
    revision: Option<String>,
    #[serde(default)]
    sources: Vec<CatalogSource>,
    #[serde(default)]
    rules: Vec<CatalogRule>,
}

#[derive(Deserialize)]
struct CatalogSource {
    id: String,
    #[serde(default)]
    publisher: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    edition: Option<String>,
    #[serde(default)]
    url: Option<String>,
}

#[derive(Deserialize)]
struct CatalogRule {
    id: String,
    title: String,
    #[serde(default)]
    requirement: String,
    #[serde(default)]
    source: String,
    #[serde(default)]
    section: String,
    #[serde(default)]
    severity: String,
    applicability: Cond,
    check: Cond,
    #[serde(default)]
    exception: Option<CatalogException>,
}

#[derive(Deserialize)]
struct CatalogException {
    when: Cond,
    #[serde(default)]
    required_evidence: Vec<String>,
}

/// One catalog predicate, in either the simple or the grouped form.
#[derive(Deserialize)]
struct Cond {
    operator: String,
    #[serde(default)]
    field: Option<String>,
    #[serde(default)]
    value: Value,
    #[serde(default)]
    conditions: Vec<Cond>,
    #[serde(default)]
    other_field: Option<String>,
}

fn convert_catalog(json: &str, id: &str, name: &str) -> Result<StandardsProfile, RuleError> {
    let file: CatalogFile =
        serde_json::from_str(json).map_err(|error| RuleError::InvalidJson(error.to_string()))?;

    let sources: Vec<StandardSource> = file
        .sources
        .iter()
        .map(|source| StandardSource {
            id: source.id.clone(),
            publisher: source.publisher.clone().unwrap_or_default(),
            title: source.title.clone().unwrap_or_default(),
            version: DocumentVersion {
                edition: source.edition.clone().unwrap_or_default(),
                revision: file.revision.clone(),
                effective_on: None,
            },
            url: source.url.clone().unwrap_or_default(),
        })
        .collect();
    if sources.is_empty() {
        return Err(RuleError::InvalidJson(format!(
            "catalog `{id}` declares no sources"
        )));
    }

    let mut rules = Vec::new();
    for rule in &file.rules {
        if !sources.iter().any(|source| source.id == rule.source) {
            return Err(RuleError::UnknownSource {
                rule: rule.id.clone(),
                source: rule.source.clone(),
            });
        }
        // Severity "information" marks a planning factor rather than a pass/fail
        // check, so it is reported as a manual item instead of claiming a pass.
        let (severity, check) = if rule.severity == "information" {
            let reason = if rule.requirement.is_empty() {
                rule.title.clone()
            } else {
                rule.requirement.clone()
            };
            (RuleSeverity::Warning, Check::Manual { reason })
        } else {
            let severity = match rule.severity.as_str() {
                "warning" => RuleSeverity::Warning,
                _ => RuleSeverity::Error,
            };
            (
                severity,
                Check::Automatic {
                    predicate: predicate(&rule.check),
                },
            )
        };
        let requirement = if rule.requirement.is_empty() {
            rule.title.clone()
        } else {
            rule.requirement.clone()
        };
        let mut exceptions = Vec::new();
        if let Some(exception) = &rule.exception {
            // Evidence fields are conditions too: a documented exception only
            // applies when its traceable reference is present in the context.
            let mut when = vec![predicate(&exception.when)];
            when.extend(
                exception
                    .required_evidence
                    .iter()
                    .map(|field| Predicate::Exists {
                        field: field.clone(),
                    }),
            );
            let reason = if exception.required_evidence.is_empty() {
                "Documented exception.".to_owned()
            } else {
                format!(
                    "Documented exception; evidence required: {}",
                    exception.required_evidence.join(", ")
                )
            };
            exceptions.push(RuleException {
                reason,
                when: Predicate::All { predicates: when },
            });
        }
        rules.push(Rule {
            id: rule.id.clone(),
            title: rule.title.clone(),
            requirement,
            citation: Citation {
                source_id: rule.source.clone(),
                section: rule.section.clone(),
                locator: None,
            },
            severity,
            applicability: predicate(&rule.applicability),
            check,
            exceptions,
        });
    }

    Ok(StandardsProfile {
        schema_version: SCHEMA_VERSION,
        id: id.to_owned(),
        name: name.to_owned(),
        jurisdiction: file.jurisdiction.unwrap_or_else(|| "US-MA".to_owned()),
        version: file.revision.unwrap_or_else(|| "1".to_owned()),
        sources,
        rules,
    })
}

fn predicate(cond: &Cond) -> Predicate {
    let field = cond.field.clone().unwrap_or_default();
    match cond.operator.as_str() {
        "all" => Predicate::All {
            predicates: cond.conditions.iter().map(predicate).collect(),
        },
        "any" => Predicate::Any {
            predicates: cond.conditions.iter().map(predicate).collect(),
        },
        "constant" => {
            if cond.value.as_bool().unwrap_or(false) {
                Predicate::Always
            } else {
                Predicate::Never
            }
        }
        "in" => match cond.value.as_array() {
            Some(values) => Predicate::In {
                field,
                values: values.clone(),
            },
            None => Predicate::Compare {
                field,
                operator: ComparisonOperator::Eq,
                value: cond.value.clone(),
            },
        },
        // "between" is inclusive on both bounds; a missing bound stays unknown
        // and therefore reports not_evaluated rather than passing.
        "between" => {
            let bounds = cond.value.as_array().cloned().unwrap_or_default();
            Predicate::All {
                predicates: vec![
                    Predicate::Compare {
                        field: field.clone(),
                        operator: ComparisonOperator::Gte,
                        value: bounds.first().cloned().unwrap_or(Value::Null),
                    },
                    Predicate::Compare {
                        field,
                        operator: ComparisonOperator::Lte,
                        value: bounds.get(1).cloned().unwrap_or(Value::Null),
                    },
                ],
            }
        }
        "gte_field" => Predicate::CompareFields {
            field,
            operator: ComparisonOperator::Gte,
            other_field: cond.other_field.clone().unwrap_or_default(),
        },
        operator => Predicate::Compare {
            field,
            operator: comparison_operator(operator),
            value: cond.value.clone(),
        },
    }
}

fn comparison_operator(operator: &str) -> ComparisonOperator {
    match operator {
        "eq" => ComparisonOperator::Eq,
        "ne" => ComparisonOperator::Ne,
        "lt" => ComparisonOperator::Lt,
        "lte" => ComparisonOperator::Lte,
        "gt" => ComparisonOperator::Gt,
        "gte" | "min" => ComparisonOperator::Gte,
        other => {
            debug_assert!(false, "unmapped standards comparison operator `{other}`");
            ComparisonOperator::Eq
        }
    }
}

// ---- MUTCD catalog ----

#[derive(Deserialize)]
struct MutcdFile {
    editions: std::collections::BTreeMap<String, MutcdEdition>,
    #[serde(default)]
    rules: Vec<MutcdRule>,
}

#[derive(Deserialize)]
struct MutcdEdition {
    id: String,
    title: String,
    #[serde(default)]
    published: Option<String>,
    #[serde(default)]
    url: String,
}

#[derive(Deserialize)]
struct MutcdRule {
    id: String,
    #[serde(default)]
    heading: String,
    #[serde(default)]
    paraphrase: String,
    #[serde(default)]
    severity: String,
    #[serde(default)]
    edition: String,
    #[serde(default)]
    section: String,
    #[serde(default)]
    page: String,
    #[serde(default)]
    checks: Vec<MutcdCheck>,
}

#[derive(Deserialize)]
struct MutcdCheck {
    #[serde(default)]
    op: String,
    #[serde(default)]
    input: String,
    #[serde(default)]
    value: Value,
}

fn convert_mutcd(json: &str) -> Result<StandardsProfile, RuleError> {
    let file: MutcdFile =
        serde_json::from_str(json).map_err(|error| RuleError::InvalidJson(error.to_string()))?;

    let sources: Vec<StandardSource> = file
        .editions
        .values()
        .map(|edition| StandardSource {
            id: edition.id.clone(),
            publisher: "Massachusetts Department of Transportation".to_owned(),
            title: edition.title.clone(),
            version: DocumentVersion {
                edition: edition.title.clone(),
                revision: None,
                effective_on: edition.published.clone(),
            },
            url: edition.url.clone(),
        })
        .collect();

    let mut rules = Vec::new();
    for rule in &file.rules {
        if !sources.iter().any(|source| source.id == rule.edition) {
            return Err(RuleError::UnknownSource {
                rule: rule.id.clone(),
                source: rule.edition.clone(),
            });
        }
        let severity = match rule.severity.as_str() {
            "warning" => RuleSeverity::Warning,
            _ => RuleSeverity::Error,
        };
        let mut checks: Vec<Predicate> = rule
            .checks
            .iter()
            .map(|check| Predicate::Compare {
                field: check.input.clone(),
                operator: comparison_operator(&check.op),
                value: check.value.clone(),
            })
            .collect();
        let check = match checks.len() {
            0 => Predicate::Always,
            1 => checks.remove(0),
            _ => Predicate::All {
                predicates: checks,
            },
        };
        let title = if rule.heading.is_empty() {
            rule.id.clone()
        } else {
            rule.heading.clone()
        };
        let requirement = if rule.paraphrase.is_empty() {
            title.clone()
        } else {
            rule.paraphrase.clone()
        };
        rules.push(Rule {
            id: rule.id.clone(),
            title,
            requirement,
            citation: Citation {
                source_id: rule.edition.clone(),
                section: rule.section.clone(),
                locator: if rule.page.is_empty() {
                    None
                } else {
                    Some(rule.page.clone())
                },
            },
            severity,
            // shortcut: `applies_to` (road class and modes) is not mapped to a
            // predicate, so MUTCD amendments are evaluated whenever their inputs
            // are present; add the road class and mode fields to the context and
            // map them here when scenarios start carrying those attributes.
            applicability: Predicate::Always,
            check: Check::Automatic { predicate: check },
            exceptions: Vec::new(),
        });
    }

    Ok(StandardsProfile {
        schema_version: SCHEMA_VERSION,
        id: "ma-mutcd".to_owned(),
        name: "Massachusetts MUTCD amendments".to_owned(),
        jurisdiction: "US-MA".to_owned(),
        version: "1".to_owned(),
        sources,
        rules,
    })
}
