//! Consumer-facing fields only. Never serialize a layer, patch, path or source binding.
use super::{Component, PropDef, PropType};
use anyhow::{Context, Result, ensure};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Contract {
    pub version: Version,
    pub components: BTreeMap<String, PublicComponent>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub enum Version {
    #[serde(rename = "1")]
    V1,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PublicComponent {
    pub props: BTreeMap<String, Input>,
    pub variants: BTreeSet<String>,
    pub slots: BTreeMap<String, Slot>,
    pub states: BTreeSet<String>,
    pub bindings: BTreeMap<String, Binding>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Input {
    #[serde(rename = "type")]
    pub kind: PropType,
    pub required: bool,
    pub image: bool,
    pub options: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Literal>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Literal {
    Text(String),
    Number(serde_json::Number),
    Boolean(bool),
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Slot {
    pub allow: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<u32>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    pub name: String,
    pub props: BTreeMap<String, String>,
    pub slots: BTreeMap<String, String>,
    pub states: BTreeMap<String, String>,
}

impl PublicComponent {
    pub(super) fn project(c: &Component, images: &BTreeSet<String>) -> Result<Self> {
        let mut props = BTreeMap::new();
        for (name, def) in &c.props {
            let image = images.contains(name);
            let default = if image {
                None
            } else {
                def.default
                    .clone()
                    .map(serde_json::from_value)
                    .transpose()?
            };
            props.insert(
                name.clone(),
                Input {
                    kind: def.kind,
                    required: def.default.is_none(),
                    image,
                    options: def.options.iter().cloned().collect(),
                    default,
                },
            );
        }
        let slots = c
            .slots
            .iter()
            .map(|(name, s)| {
                (
                    name.clone(),
                    Slot {
                        allow: s.allow.iter().cloned().collect(),
                        max: s.max,
                    },
                )
            })
            .collect();
        let mut variants: BTreeSet<_> = c.variants.keys().cloned().collect();
        let mut states = BTreeSet::new();
        for (name, state) in &c.states {
            if !name.contains('+') {
                states.insert(name.clone());
            }
            variants.extend(state.variants.keys().cloned());
        }
        let mut bindings = BTreeMap::new();
        for (framework, b) in &c.code {
            bindings.insert(
                framework.clone(),
                Binding {
                    name: b.name.clone(),
                    props: b.props.clone(),
                    slots: b.slots.clone(),
                    states: b.states.clone(),
                },
            );
        }
        let public = Self {
            props,
            variants,
            states,
            slots,
            bindings,
        };
        public.validate_bindings()?;
        Ok(public)
    }

    fn validate_bindings(&self) -> Result<()> {
        for (framework, b) in &self.bindings {
            ensure!(
                !framework.trim().is_empty() && !b.name.trim().is_empty(),
                "code.{framework}: empty framework or binding name"
            );
            let mut used = BTreeSet::new();
            for (kind, explicit, keys) in [
                ("props", &b.props, self.props.keys().collect::<Vec<_>>()),
                ("slots", &b.slots, self.slots.keys().collect()),
                (
                    "states",
                    &b.states,
                    self.states
                        .iter()
                        .filter(|k| !matches!(k.as_str(), "hover" | "focus" | "pressed"))
                        .collect(),
                ),
            ] {
                for key in explicit.keys() {
                    ensure!(
                        keys.contains(&key),
                        "code.{framework}.{kind}: unknown or platform-controlled name {key}"
                    );
                }
                for key in keys {
                    let mapped = explicit.get(key).unwrap_or(key);
                    ensure!(
                        !mapped.trim().is_empty() && used.insert(mapped),
                        "code.{framework}.{kind}.{key}: empty or ambiguous mapping to {mapped}"
                    );
                }
            }
        }
        Ok(())
    }
}

impl Contract {
    /// JSON Schema for the public consumer format, independent of Screens' layer schema.
    pub fn schema() -> serde_json::Value {
        serde_json::json!(schemars::schema_for!(Contract))
    }
}

impl Input {
    pub(super) fn declaration(&self) -> PropDef {
        PropDef {
            kind: self.kind,
            options: self.options.iter().cloned().collect(),
            default: self.default.as_ref().map(|value| serde_json::json!(value)),
            description: None,
        }
    }
}

impl Contract {
    /// Validate semantic constraints that the JSON structure alone cannot express.
    pub fn validate(&self) -> Result<()> {
        for (id, c) in &self.components {
            ensure!(!id.trim().is_empty(), "empty component ID");
            c.validate_bindings()
                .with_context(|| format!("component {id}"))?;
            for (key, p) in &c.props {
                ensure!(
                    !key.trim().is_empty()
                        && (p.kind == PropType::Enum) == !p.options.is_empty()
                        && p.options.iter().all(|s| !s.trim().is_empty()),
                    "{id}.{key}: invalid prop name or options"
                );
                ensure!(
                    !p.image || p.kind == PropType::String,
                    "{id}.{key}: expected a string image prop"
                );
                ensure!(
                    p.default.is_some() == (!p.required && !p.image),
                    "{id}.{key}: inconsistent requiredness or default"
                );
                let def = p.declaration();
                ensure!(
                    def.default.as_ref().is_none_or(|v| def.accepts(v)),
                    "{id}.{key}: invalid default"
                );
            }
            for axis in &c.variants {
                ensure!(
                    c.props.get(axis).is_some_and(|p| p.kind == PropType::Enum),
                    "{id}: invalid variant axis {axis}"
                );
            }
            for (key, slot) in &c.slots {
                ensure!(
                    !key.trim().is_empty()
                        && slot.max != Some(0)
                        && slot
                            .allow
                            .iter()
                            .all(|child| self.components.contains_key(child)),
                    "{id}: invalid slot {key}"
                );
            }
            ensure!(
                c.states
                    .iter()
                    .all(|name| !name.trim().is_empty() && !name.contains('+')),
                "{id}: invalid public state"
            );
        }
        Ok(())
    }
}
