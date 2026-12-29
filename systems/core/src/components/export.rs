//! Consumer-facing fields only. Never serialize a layer, patch, path or source binding.
use super::{Component, PropType};
use anyhow::{Result, ensure};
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

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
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
            ensure!(
                !framework.trim().is_empty() && !b.name.trim().is_empty(),
                "code.{framework}: empty framework or binding name"
            );
            let mut used = BTreeSet::new();
            for (kind, explicit, keys) in [
                ("props", &b.props, c.props.keys().collect::<Vec<_>>()),
                ("slots", &b.slots, c.slots.keys().collect()),
                (
                    "states",
                    &b.states,
                    states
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
        Ok(Self {
            props,
            variants,
            states,
            slots,
            bindings,
        })
    }
}

impl Contract {
    /// JSON Schema for the public consumer format, independent of Screens' layer schema.
    pub fn schema() -> serde_json::Value {
        serde_json::json!(schemars::schema_for!(Contract))
    }
}
