//! Compare public interfaces in memory, independently of any known call sites.
use super::{Contract, PublicComponent};
use anyhow::Result;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Serialize, Debug)]
pub struct Comparison {
    pub valid: bool,
    pub changes: Vec<Change>,
}

#[derive(Clone, Serialize, Debug)]
pub struct Change {
    pub component: String,
    pub field: String,
    pub target: Option<String>,
    pub severity: &'static str,
    pub before: Value,
    pub after: Value,
    pub guidance: &'static str,
}

struct Changes<'a> {
    id: &'a str,
    target: Option<&'a str>,
    out: &'a mut Vec<Change>,
}

impl Changes<'_> {
    fn add(
        &mut self,
        field: &str,
        severity: &'static str,
        before: Value,
        after: Value,
        guidance: &'static str,
    ) {
        self.out.push(Change {
            component: self.id.into(),
            field: field.into(),
            target: self.target.map(str::to_owned),
            severity,
            before,
            after,
            guidance,
        });
    }

    fn compare(&mut self, old: &PublicComponent, new: &PublicComponent) {
        for key in keys(&old.props, &new.props) {
            let field = format!("props.{key}");
            match (old.props.get(key), new.props.get(key)) {
                (Some(_), None) => self.add(
                    &field,
                    "breaking",
                    json!(old.props[key]),
                    Value::Null,
                    "Remove or replace this input.",
                ),
                (None, Some(p)) if p.required => self.add(
                    &field,
                    "breaking",
                    Value::Null,
                    json!(p),
                    "Supply this input at every call.",
                ),
                (None, Some(p)) => self.add(
                    &field,
                    "compatible",
                    Value::Null,
                    json!(p),
                    "The new input can be omitted.",
                ),
                (Some(a), Some(b)) => {
                    if a.kind != b.kind || a.image != b.image {
                        self.add(
                            &field,
                            "breaking",
                            json!(a),
                            json!(b),
                            "Convert values to the new input type.",
                        );
                        continue;
                    }
                    if a.required != b.required {
                        let (level, guide) = if b.required {
                            ("breaking", "Supply a value where the default was used.")
                        } else {
                            ("compatible", "This input can now be omitted.")
                        };
                        self.add(
                            &format!("{field}.required"),
                            level,
                            json!(a.required),
                            json!(b.required),
                            guide,
                        );
                    } else if a.default != b.default {
                        self.add(
                            &format!("{field}.default"),
                            "review",
                            json!(a.default),
                            json!(b.default),
                            "Pass the old default explicitly to preserve behavior.",
                        );
                    }
                    if a.options != b.options {
                        let (level, guide) = if a.options.is_subset(&b.options) {
                            ("review", "Check exhaustive switches for new enum cases.")
                        } else {
                            (
                                "breaking",
                                "Replace removed enum values with supported choices.",
                            )
                        };
                        self.add(
                            &format!("{field}.options"),
                            level,
                            json!(a.options),
                            json!(b.options),
                            guide,
                        );
                    }
                }
                _ => unreachable!(),
            }
        }
        for key in keys(&old.slots, &new.slots) {
            let field = format!("slots.{key}");
            match (old.slots.get(key), new.slots.get(key)) {
                (Some(a), None) => self.add(
                    &field,
                    "breaking",
                    json!(a),
                    Value::Null,
                    "Remove or relocate slot content.",
                ),
                (None, Some(b)) => self.add(
                    &field,
                    "compatible",
                    Value::Null,
                    json!(b),
                    "The new slot is optional.",
                ),
                (Some(a), Some(b)) if a.allow != b.allow || a.max != b.max => {
                    let narrower =
                        !b.allow.is_empty() && (a.allow.is_empty() || !a.allow.is_subset(&b.allow));
                    let fewer = b.max.is_some_and(|limit| a.max.is_none_or(|m| limit < m));
                    self.add(
                        &field,
                        if narrower || fewer {
                            "breaking"
                        } else {
                            "compatible"
                        },
                        json!(a),
                        json!(b),
                        "Check child types and counts against the new constraints.",
                    );
                }
                _ => {}
            }
        }
        for (kind, a, b) in [
            ("states", &old.states, &new.states),
            ("variants", &old.variants, &new.variants),
        ] {
            for key in a.symmetric_difference(b) {
                let removed = a.contains(key);
                self.add(
                    &format!("{kind}.{key}"),
                    if removed { "breaking" } else { "compatible" },
                    json!(removed),
                    json!(!removed),
                    if removed {
                        "Remove uses of this declaration."
                    } else {
                        "No change required."
                    },
                );
            }
        }
        for framework in keys(&old.bindings, &new.bindings) {
            let mut changes = Changes {
                id: self.id,
                target: Some(framework),
                out: self.out,
            };
            match (old.bindings.get(framework), new.bindings.get(framework)) {
                (Some(a), None) => changes.add(
                    "binding",
                    "breaking",
                    json!(a),
                    Value::Null,
                    "Switch to an available binding.",
                ),
                (None, Some(b)) => changes.add(
                    "binding",
                    "compatible",
                    Value::Null,
                    json!(b),
                    "A new framework is supported.",
                ),
                (Some(a), Some(b)) => {
                    if a.name != b.name {
                        changes.add(
                            "binding.name",
                            "breaking",
                            json!(a.name),
                            json!(b.name),
                            "Update the imported component name.",
                        );
                    }
                    for (kind, left, right) in [
                        ("props", &a.props, &b.props),
                        ("slots", &a.slots, &b.slots),
                        ("states", &a.states, &b.states),
                    ] {
                        for key in keys(left, right) {
                            let common = match kind {
                                "props" => {
                                    old.props.contains_key(key) && new.props.contains_key(key)
                                }
                                "slots" => {
                                    old.slots.contains_key(key) && new.slots.contains_key(key)
                                }
                                _ => old.states.contains(key) && new.states.contains(key),
                            };
                            let from = left.get(key).unwrap_or(key);
                            let to = right.get(key).unwrap_or(key);
                            if common && from != to {
                                changes.add(
                                    &format!("binding.{kind}.{key}"),
                                    "breaking",
                                    json!(from),
                                    json!(to),
                                    "Rename the framework argument.",
                                );
                            }
                        }
                    }
                }
                _ => unreachable!(),
            }
        }
    }
}

fn keys<'a, T>(a: &'a BTreeMap<String, T>, b: &'a BTreeMap<String, T>) -> BTreeSet<&'a String> {
    a.keys().chain(b.keys()).collect()
}

impl Contract {
    /// Compare this baseline with a proposed export. A missing target means all consumers.
    pub fn compare(&self, candidate: &Contract) -> Result<Comparison> {
        self.validate()?;
        candidate.validate()?;
        let mut out = Vec::new();
        for id in keys(&self.components, &candidate.components) {
            let mut changes = Changes {
                id,
                target: None,
                out: &mut out,
            };
            match (self.components.get(id), candidate.components.get(id)) {
                (Some(a), Some(b)) => changes.compare(a, b),
                (Some(_), None) => changes.add(
                    "component",
                    "breaking",
                    json!(id),
                    Value::Null,
                    "Migrate uses to another component.",
                ),
                (None, Some(_)) => changes.add(
                    "component",
                    "compatible",
                    Value::Null,
                    json!(id),
                    "No change required.",
                ),
                _ => unreachable!(),
            }
        }
        Ok(Comparison {
            valid: !out.iter().any(|c| c.severity == "breaking"),
            changes: out,
        })
    }
}
