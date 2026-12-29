//! Check consumer-supplied examples. Never echo application values in a report.
use super::{Contract, PropType};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Usage {
    pub source: String,
    pub component: String,
    pub framework: Option<String>,
    #[serde(default)]
    pub props: BTreeMap<String, Value>,
    #[serde(default)]
    pub slots: BTreeMap<String, Vec<Option<String>>>,
    #[serde(default)]
    pub states: Vec<String>,
}

#[derive(Serialize, Debug)]
pub struct UsageReport {
    pub valid: bool,
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub unverified: usize,
    pub issues: Vec<UsageIssue>,
}

#[derive(Serialize, Debug)]
pub struct UsageIssue {
    pub source: String,
    pub component: String,
    pub field: String,
    pub code: &'static str,
    pub expected: Value,
    pub received: Value,
    pub guidance: &'static str,
}

fn shape(value: &Value) -> &'static str {
    match value {
        Value::Bool(_) => "boolean",
        Value::Null => "null",
        Value::Number(_) => "number",
        Value::Object(_) => "object",
        Value::String(_) => "string",
        Value::Array(_) => "array",
    }
}

fn mapped<'a>(key: &'a str, mapping: Option<&'a BTreeMap<String, String>>) -> &'a str {
    mapping.and_then(|m| m.get(key)).map_or(key, String::as_str)
}

impl Usage {
    fn check(&self, contract: &Contract, issues: &mut Vec<UsageIssue>) {
        let mut issue = |field: String, code, expected: Value, received: Value, guidance| {
            issues.push(UsageIssue {
                source: self.source.clone(),
                component: self.component.clone(),
                field,
                code,
                expected,
                received,
                guidance,
            });
        };
        let Some(c) = contract.components.get(&self.component) else {
            issue(
                "component".into(),
                "unknown-component",
                json!("declared component"),
                json!(self.component),
                "Use a component in the selected contract.",
            );
            return;
        };
        let binding = if let Some(framework) = &self.framework {
            let Some(binding) = c.bindings.get(framework) else {
                issue(
                    "framework".into(),
                    "unknown-binding",
                    json!(c.bindings.keys().collect::<Vec<_>>()),
                    json!(framework),
                    "Supply a declared framework or translate to design names.",
                );
                return;
            };
            Some(binding)
        } else {
            None
        };

        let mut known = BTreeSet::new();
        for (key, p) in &c.props {
            let name = mapped(key, binding.map(|b| &b.props));
            known.insert(name);
            let field = format!("props.{name}");
            let expected = if p.kind == PropType::Enum {
                json!(p.options)
            } else {
                json!(p.kind)
            };
            match self.props.get(name) {
                None if p.required => issue(
                    field,
                    "missing-prop",
                    expected,
                    json!("omitted"),
                    "Supply the required input.",
                ),
                Some(v) if *v == json!({"$dynamic":true}) => issue(
                    field,
                    "dynamic",
                    expected,
                    json!("dynamic"),
                    "Capture a concrete value in a test.",
                ),
                Some(v) if !p.declaration().accepts(v) => {
                    let received = if p.kind == PropType::Enum && v.is_string() {
                        "unsupported enum value"
                    } else {
                        shape(v)
                    };
                    issue(
                        field,
                        "bad-prop",
                        expected,
                        json!(received),
                        "Supply a value of the declared type or an allowed option.",
                    );
                }
                _ => {}
            }
        }
        for name in self
            .props
            .keys()
            .filter(|name| !known.contains(name.as_str()))
        {
            issue(
                format!("props.{name}"),
                "unknown-prop",
                json!(known),
                json!(name),
                "Remove this input or use its declared name.",
            );
        }
        let slots: BTreeMap<_, _> = c
            .slots
            .iter()
            .map(|(key, s)| (mapped(key, binding.map(|b| &b.slots)), s))
            .collect();
        for (key, children) in &self.slots {
            let field = format!("slots.{key}");
            let Some(slot) = slots.get(key.as_str()) else {
                issue(
                    field,
                    "unknown-slot",
                    json!(slots.keys().collect::<Vec<_>>()),
                    json!(key),
                    "Move the children to a declared slot.",
                );
                continue;
            };
            if let Some(max) = slot.max
                && children.len() > max as usize
            {
                issue(
                    field.clone(),
                    "slot-count",
                    json!({"max":max}),
                    json!(children.len()),
                    "Reduce the number of children.",
                );
            }
            for (i, child) in children.iter().enumerate() {
                let allowed = match child {
                    None => slot.allow.is_empty(),
                    Some(id) => {
                        contract.components.contains_key(id)
                            && (slot.allow.is_empty() || slot.allow.contains(id))
                    }
                };
                if !allowed {
                    let expected = if slot.allow.is_empty() {
                        json!("known component or null")
                    } else {
                        json!(slot.allow)
                    };
                    issue(
                        format!("{field}[{i}]"),
                        "slot-child",
                        expected,
                        json!(child),
                        "Use an allowed child component ID.",
                    );
                }
            }
        }
        let states: BTreeSet<_> = c
            .states
            .iter()
            .map(|s| mapped(s, binding.map(|b| &b.states)))
            .collect();
        for state in &self.states {
            if !states.contains(state.as_str()) {
                issue(
                    format!("states.{state}"),
                    "unknown-state",
                    json!(states),
                    json!(state),
                    "Use a declared state name.",
                );
            }
        }
    }
}

impl Contract {
    pub fn check_usage(&self, records: &[Usage]) -> Result<UsageReport> {
        self.validate()?;
        ensure!(
            !records.is_empty(),
            "no usage records supplied; provide at least one application test"
        );
        let mut issues = Vec::new();
        let (mut passed, mut failed, mut unverified) = (0, 0, 0);
        for (i, record) in records.iter().enumerate() {
            ensure!(
                !record.source.trim().is_empty() && !record.component.trim().is_empty(),
                "record {} needs a source label and component ID",
                i + 1
            );
            let start = issues.len();
            record.check(self, &mut issues);
            if start == issues.len() {
                passed += 1
            } else if issues[start..]
                .iter()
                .any(|i| !matches!(i.code, "dynamic" | "unknown-binding"))
            {
                failed += 1
            } else {
                unverified += 1
            }
        }
        Ok(UsageReport {
            valid: passed == records.len(),
            total: records.len(),
            passed,
            failed,
            unverified,
            issues,
        })
    }
}
