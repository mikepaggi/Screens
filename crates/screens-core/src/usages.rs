//! Where a component is used: every layer that places it in a screen, a
//! template or another component, directly or through a component that has it
//! inside.
//!
//! A breakpoint can swap the component of an instance or hide it, and so can a
//! variant, so each place is read in all of its layouts: the base design and
//! the breakpoints of a screen, or the default props of a component and each
//! other value of a prop.

mod preview;

pub use preview::{At, Mark, Preview, preview_component, preview_use};

use crate::breakpoints::{screen_at, screen_in_state};
use crate::component_states;
use crate::model::{Component, Node, NodeType, PropType};
use crate::project::Project;
use crate::resolve::{MAX_COMPONENT_DEPTH, fill_component, given_props};
use crate::slots;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as Json};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

#[derive(Debug, thiserror::Error, PartialEq)]
#[error("component `{0}` does not exist")]
pub struct UnknownComponent(pub String);

/// A screen, component or template that uses the component.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Place {
    #[serde(rename = "in")]
    pub kind: PlaceKind,
    pub id: String,
    pub name: String,
    /// The layers that use it, in layer order. Never empty.
    pub layers: Vec<Use>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PlaceKind {
    Screen,
    Component,
    Template,
}

/// One instance that puts the component in a place.
///
/// A layout is a breakpoint of a screen or template, or a prop value of a
/// component as `prop=value`. `None` is the base design, or the default props.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Use {
    /// The layer in the place's own file, never one inside an instance.
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The component this layer is an instance of, when the use is somewhere
    /// inside that one. `None` for a direct use.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub through: Option<String>,
    /// The layouts that use it. Empty when all of them do.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub at: Vec<Option<String>>,
    /// The layouts that use it but do not show it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hidden_at: Vec<Option<String>>,
}

/// Every place that uses a component: screens in screen order, then
/// components, then templates.
pub fn component_usages(
    project: &Project,
    component: &str,
) -> Result<Vec<Place>, UnknownComponent> {
    if !project.components.contains_key(component) {
        return Err(UnknownComponent(component.to_owned()));
    }
    let mut finder = Finder {
        project,
        target: component,
        known: HashMap::new(),
    };
    let mut places = Vec::new();
    let mut add = |kind, id: &str, name: &str, layouts: &[Layout]| {
        let layers = finder.uses(layouts);
        if !layers.is_empty() {
            places.push(Place {
                kind,
                id: id.to_owned(),
                name: name.to_owned(),
                layers,
            });
        }
    };
    let screens = project.ordered_screens().into_iter();
    for screen in screens.chain(project.explorations()) {
        let doc = &screen.doc;
        let layouts = screen_layouts(project, &doc.id);
        add(PlaceKind::Screen, &doc.id, &doc.name, &layouts);
    }
    for loaded in project.components.values() {
        let doc = &loaded.doc;
        add(
            PlaceKind::Component,
            &doc.id,
            &doc.name,
            &component_layouts(doc),
        );
    }
    if !project.templates.is_empty() {
        // Templates are screen documents, so they are read as screens.
        let mut templates = project.clone();
        templates.screens = std::mem::take(&mut templates.templates);
        for loaded in templates.screens.values() {
            let doc = &loaded.doc;
            let layouts = screen_layouts(&templates, &doc.id);
            add(PlaceKind::Template, &doc.id, &doc.name, &layouts);
        }
    }
    Ok(places)
}

/// The layers of a place as one of its layouts has them.
struct Layout {
    label: Option<String>,
    nodes: Vec<Node>,
}

/// How the label of a screen's state starts, before its name.
const STATE: &str = "state=";

/// The same for a component's. Its other labels are `prop=value`, and a prop
/// can be called `state`.
pub(crate) const COMPONENT_STATE: &str = "state:";

/// The base design, then each breakpoint, narrowest first, then each state that
/// has a design on this screen, at the narrowest width. Breakpoints the
/// design system does not have are never shown, so they are left out.
fn screen_layouts(project: &Project, screen: &str) -> Vec<Layout> {
    let Some(loaded) = project.screen(screen) else {
        return Vec::new();
    };
    let mut wider: Vec<_> = loaded
        .doc
        .breakpoints
        .keys()
        .filter_map(|name| {
            let (at, _) = screen_at(project, screen, Some(name)).ok()?;
            let start = at.breakpoint.map_or(0.0, |b| b.min_width);
            let label = Some(name.clone());
            let nodes = at.screen.children;
            Some((start, Layout { label, nodes }))
        })
        .collect();
    wider.sort_by(|a, b| a.0.total_cmp(&b.0));
    let base = Layout {
        label: None,
        nodes: loaded.doc.children.clone(),
    };
    let states = loaded.doc.states.keys().filter_map(|name| {
        let (at, _) = screen_in_state(project, screen, None, Some(name)).ok()?;
        Some(Layout {
            label: Some(format!("{STATE}{name}")),
            nodes: at.screen.children,
        })
    });
    std::iter::once(base)
        .chain(wider.into_iter().map(|(_, layout)| layout))
        .chain(states)
        .collect()
}

/// The component with its default props, then with each other value a prop can
/// have, one prop at a time, then in each of its states.
fn component_layouts(component: &Component) -> Vec<Layout> {
    let defaults = given_props(component, None);
    let root = fill_component(component, &defaults, &[], |_, _, _| {});
    let mut layouts = vec![Layout {
        label: None,
        nodes: vec![root.unwrap_or_else(|_| component.root.clone())],
    }];
    let mut values: BTreeMap<&String, BTreeSet<&String>> = BTreeMap::new();
    for (prop, def) in &component.props {
        if def.kind == PropType::Enum {
            values.entry(prop).or_default().extend(&def.options);
        }
    }
    for (prop, by_value) in &component.variants {
        values.entry(prop).or_default().extend(by_value.keys());
    }
    for (prop, values) in values {
        let default = defaults.get(prop).and_then(Json::as_str);
        for value in values {
            if default == Some(value) {
                continue;
            }
            let mut props = defaults.clone();
            props.insert(prop.clone(), Json::String(value.clone()));
            if let Ok(root) = fill_component(component, &props, &[], |_, _, _| {}) {
                layouts.push(Layout {
                    label: Some(format!("{prop}={value}")),
                    nodes: vec![root],
                });
            }
        }
    }
    for name in component_states::in_order(component) {
        let states: Vec<String> = name.split('+').map(str::to_owned).collect();
        if let Ok(root) = fill_component(component, &defaults, &states, |_, _, _| {}) {
            layouts.push(Layout {
                label: Some(format!("{COMPONENT_STATE}{name}")),
                nodes: vec![root],
            });
        }
    }
    layouts
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Reach {
    Hidden,
    Shown,
}

/// What each layout has of one use, if anything.
type States = Vec<Option<Reach>>;

struct Finder<'a> {
    project: &'a Project,
    target: &'a str,
    /// What was found in an instance, by [`key`]: rows of a list are alike.
    known: HashMap<String, Option<Reach>>,
}

impl Finder<'_> {
    fn uses(&mut self, layouts: &[Layout]) -> Vec<Use> {
        // Where each layer comes, by id. A layer can have another component at
        // a breakpoint, so each component it is an instance of is its own use.
        let mut order: HashMap<String, usize> = HashMap::new();
        let mut found: BTreeMap<(usize, String), (Node, States)> = BTreeMap::new();
        for (i, layout) in layouts.iter().enumerate() {
            let mut instances = Vec::new();
            for node in &layout.nodes {
                collect_instances(node, false, &mut instances);
            }
            for (node, hidden) in instances {
                let next = order.len();
                let at = *order.entry(node.id.clone()).or_insert(next);
                let (Some(component), Some(reach)) = (&node.component, self.reach(node)) else {
                    continue;
                };
                let reach = if hidden { Reach::Hidden } else { reach };
                let (_, states) = found
                    .entry((at, component.clone()))
                    .or_insert_with(|| (node.clone(), vec![None; layouts.len()]));
                states[i] = states[i].max(Some(reach));
            }
        }
        let labels = |states: &[Option<Reach>], keep: fn(&Reach) -> bool| {
            let kept = states
                .iter()
                .zip(layouts)
                .filter(|(s, _)| s.as_ref().is_some_and(keep));
            kept.map(|(_, l)| l.label.clone()).collect::<Vec<_>>()
        };
        found
            .into_iter()
            .map(|((_, component), (node, states))| Use {
                id: node.id,
                name: node.name,
                through: (component != self.target).then_some(component),
                at: if states.contains(&None) {
                    labels(&states, |_| true)
                } else {
                    Vec::new()
                },
                hidden_at: labels(&states, |r| *r == Reach::Hidden),
            })
            .collect()
    }

    /// Whether an instance is one of the target or has one inside, and whether
    /// any of those is visible.
    ///
    /// Goes down one level of components at a time and skips an instance it
    /// has already looked into, so components that use each other end.
    fn reach(&mut self, instance: &Node) -> Option<Reach> {
        let start = key(instance);
        if let Some(known) = self.known.get(&start) {
            return *known;
        }
        let mut best = None;
        let mut seen = HashSet::new();
        let mut level = vec![(instance.clone(), false)];
        'levels: for _ in 0..MAX_COMPONENT_DEPTH {
            let mut next = Vec::new();
            for (node, hidden) in std::mem::take(&mut level) {
                if !seen.insert((key(&node), hidden)) {
                    continue;
                }
                let Some(component) = node
                    .component
                    .as_ref()
                    .and_then(|id| self.project.components.get(id))
                    .map(|c| &c.doc)
                else {
                    continue;
                };
                let props = given_props(component, node.props.as_ref());
                let root = fill_component(component, &props, &node.states, |_, _, _| {});
                let mut root = root.unwrap_or_else(|_| component.root.clone());
                slots::drop_defaults(&mut root, component, &node);
                let hidden = hidden || node.visible.or(root.visible) == Some(false);
                if component.id == self.target {
                    if !hidden {
                        best = Some(Reach::Shown);
                        break 'levels;
                    }
                    best = Some(Reach::Hidden);
                    continue;
                }
                let mut inside = Vec::new();
                if root.kind == NodeType::Instance {
                    inside.push((&root, hidden));
                }
                // The instance's own `visible` replaces the root's.
                for child in &root.children {
                    collect_instances(child, hidden, &mut inside);
                }
                next.extend(inside.into_iter().map(|(n, hidden)| (n.clone(), hidden)));
            }
            level = next;
        }
        self.known.insert(start, best);
        best
    }
}

/// Everything about an instance that decides what is inside it.
fn key(instance: &Node) -> String {
    let none = Map::new();
    let props = instance.props.as_ref().unwrap_or(&none);
    let content = instance.children.iter();
    let filled: BTreeSet<_> = content.filter_map(|c| c.slot.as_deref()).collect();
    serde_json::json!([
        instance.component,
        instance.visible,
        props,
        instance.states,
        filled
    ])
    .to_string()
}

/// The instances in a tree in layer order, and whether each is hidden by
/// itself or a layer around it.
fn collect_instances<'a>(node: &'a Node, hidden: bool, out: &mut Vec<(&'a Node, bool)>) {
    let hidden = hidden || node.visible == Some(false);
    if node.kind == NodeType::Instance {
        // What fills its slots is in this file too, so those are uses as well.
        out.push((node, hidden));
    }
    for child in &node.children {
        collect_instances(child, hidden, out);
    }
}
