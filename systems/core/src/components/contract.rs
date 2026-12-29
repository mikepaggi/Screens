//! The component contract is independent of the consumer's layer model.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as Json};
use std::collections::BTreeMap;

/// `overrides[nodeId]` = fields to change on that node at this breakpoint and wider.
pub type NodeOverrides = BTreeMap<String, Map<String, Json>>;

/// Links a component to its implementation in one framework, so agents can
/// generate or check code against the design.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodeBinding {
    /// Exported symbol, e.g. "Button".
    pub name: String,
    /// Module to import from, e.g. "@acme/ui" or "AcmeUI".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub import: Option<String>,
    /// Source file relative to `codeRoot`, e.g. "packages/ui/src/button.tsx".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Screens prop name to code prop name, where they differ.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub props: BTreeMap<String, String>,
    /// Screens slot name to the prop or slot that takes its content in code,
    /// where they differ, such as `"content": "children"`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub slots: BTreeMap<String, String>,
    /// The prop that sets a state the app decides on, such as
    /// `"invalid": "isInvalid"`. The platform sets `hover`, `pressed` and
    /// `focus`, so they have none.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub states: BTreeMap<String, String>,
}

/// `variants[prop][value][nodeId]` = fields to override on that node.
pub type Variants = BTreeMap<String, BTreeMap<String, BTreeMap<String, Map<String, Json>>>>;

/// How a component looks in one state, such as `hover` or `disabled`, or in
/// several at once, such as `invalid+focus`.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ComponentState {
    /// What causes the state, in a sentence. Needed when the name is not one
    /// of the suggested ones.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    /// What a screen reader announces when the state appears. Can refer to
    /// props and strings, such as `{props.error}`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub announce: Option<String>,
    /// Node fields that change in this state, whatever the variant. Nested
    /// objects such as `style` merge; `null` removes a field.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub overrides: NodeOverrides,
    /// What a variant needs instead, on top of `overrides`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub variants: Variants,
}

/// One file in `components/`.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schemars(rename = "Component")]
pub struct Component<Root = Map<String, Json>> {
    pub format: String,
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub props: BTreeMap<String, PropDef>,
    /// Places where an instance can put layers of its own, by name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub slots: BTreeMap<String, SlotDef>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub variants: Variants,
    /// How it looks in a state, by name: `hover`, `pressed`, `selected`,
    /// `invalid`, `disabled`, `focus` or another. They apply in that order,
    /// later ones winning, then combinations such as `invalid+focus`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub states: BTreeMap<String, ComponentState>,
    /// Implementations keyed by framework: "react", "swiftui", "vue", "compose", "web".
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub code: BTreeMap<String, CodeBinding>,
    pub root: Root,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PropDef {
    #[serde(rename = "type")]
    pub kind: PropType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Json>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// A place in a component for an instance's own layers, like a named slot on
/// the web or `@ViewBuilder` content in SwiftUI.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SlotDef {
    /// The frame in the component that the layers go in, and whose auto layout
    /// places them. Its own children are shown while the slot is not filled.
    pub node: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Ids of the only components meant to go in it. Empty allows any layer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allow: Vec<String>,
    /// The most layers meant to go in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1))]
    pub max: Option<u32>,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PropType {
    String,
    Number,
    Boolean,
    Enum,
}

/// A consumer's argument that disagrees with the component definition.
#[derive(Debug, PartialEq)]
pub struct PropIssue {
    pub code: &'static str,
    pub prop: String,
    pub message: String,
}

impl PropDef {
    pub(super) fn accepts(&self, value: &Json) -> bool {
        match self.kind {
            PropType::String => value.is_string(),
            PropType::Number => value.is_number(),
            PropType::Boolean => value.is_boolean(),
            PropType::Enum => value
                .as_str()
                .is_some_and(|v| self.options.iter().any(|o| o == v)),
        }
    }
}

impl<Root> Component<Root> {
    /// Apply defaults, then consumer values. Call check_props to validate the input.
    pub fn given_props(&self, own: Option<&Map<String, Json>>) -> Map<String, Json> {
        let mut props = Map::new();
        for (name, def) in &self.props {
            if let Some(d) = &def.default {
                props.insert(name.clone(), d.clone());
            }
        }
        for (name, value) in own.into_iter().flatten() {
            props.insert(name.clone(), value.clone());
        }
        props
    }

    /// Check a single instance against the declared props, without rendering it.
    pub fn check_props(&self, own: Option<&Map<String, Json>>) -> Vec<PropIssue> {
        let mut issues = Vec::new();
        let id = &self.id;
        for (name, value) in own.into_iter().flatten() {
            let Some(def) = self.props.get(name) else {
                issues.push(PropIssue {
                    code: "unknown-prop",
                    prop: name.clone(),
                    message: format!("`{id}` has no prop `{name}`"),
                });
                continue;
            };
            if !def.accepts(value) {
                let expected = match def.kind {
                    PropType::Enum => format!("one of {}", def.options.join(", ")),
                    k => format!("a {k:?}").to_lowercase(),
                };
                issues.push(PropIssue {
                    code: "bad-prop",
                    prop: name.clone(),
                    message: format!("prop `{name}` must be {expected}, found {value}"),
                });
            }
        }
        for (name, def) in &self.props {
            if def.default.is_none() && !own.is_some_and(|props| props.contains_key(name)) {
                issues.push(PropIssue {
                    code: "missing-prop",
                    prop: name.clone(),
                    message: format!("`{id}` needs prop `{name}` ({:?})", def.kind).to_lowercase(),
                });
            }
        }
        issues
    }
}
