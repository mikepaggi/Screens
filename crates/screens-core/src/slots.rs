//! Component slots: the frames in a component that take an instance's own
//! layers.
//!
//! The layers are the instance's `children`, and each says in `slot` which one
//! it goes in. So they are layers of the screen like any other, with ids,
//! breakpoints and comments of their own; only where they are laid out comes
//! from the component.

use crate::diagnostic::Diagnostic;
use crate::model::{Component, Node, NodeType, SlotDef};
use crate::project::Project;
use std::collections::{BTreeMap, HashMap};

/// Whether an instance fills a slot, and so replaces its default content.
/// Hidden layers count, so hiding one never brings the default back.
pub(crate) fn is_filled(slot: &str, content: &[Node]) -> bool {
    content.iter().any(|c| c.slot.as_deref() == Some(slot))
}

/// The id a slot's frame has inside an instance.
pub(crate) fn frame_id(component: &Component, slot: &SlotDef, instance: &str) -> String {
    if slot.node == component.root.id {
        instance.to_owned()
    } else {
        format!("{instance}/{}", slot.node)
    }
}

/// Puts the layers for one slot in its frame, somewhere in `root`, in place of
/// the default content. Does nothing when there are none.
pub(crate) fn fill(root: &mut Node, frame: &str, slot: &str, content: &[Node]) {
    if is_filled(slot, content)
        && let Some(frame) = find_mut(root, frame)
    {
        let own = content.iter().filter(|c| c.slot.as_deref() == Some(slot));
        frame.children = own
            .map(|c| Node {
                slot: None,
                ..c.clone()
            })
            .collect();
    }
}

/// Takes out the default content of the slots that `instance` fills, from its
/// component's layers.
pub(crate) fn drop_defaults(root: &mut Node, component: &Component, instance: &Node) {
    for (name, slot) in &component.slots {
        if is_filled(name, &instance.children)
            && let Some(frame) = find_mut(root, &slot.node)
        {
            frame.children.clear();
        }
    }
}

fn find_mut<'a>(node: &'a mut Node, id: &str) -> Option<&'a mut Node> {
    if node.id == id {
        return Some(node);
    }
    node.children.iter_mut().find_map(|c| find_mut(c, id))
}

fn find<'a>(node: &'a Node, id: &str) -> Option<&'a Node> {
    if node.id == id {
        return Some(node);
    }
    node.children.iter().find_map(|c| find(c, id))
}

/// Whether auto layout places what is in `parent`, or in one of its slots.
pub(crate) fn lays_out(project: &Project, parent: &Node, slot: Option<&str>) -> bool {
    if parent.kind != NodeType::Instance {
        return parent.layout.is_some();
    }
    let component = parent.component.as_ref();
    let component = component.and_then(|id| project.components.get(id));
    component.zip(slot).is_some_and(|(c, slot)| {
        let node = c.doc.slots.get(slot).map(|s| &s.node);
        node.and_then(|id| find(&c.doc.root, id))
            .is_some_and(|n| n.layout.is_some())
    })
}

/// The slots of every component, for edits that hold on to the project.
pub(crate) struct Slots(BTreeMap<String, BTreeMap<String, Frame>>);

struct Frame {
    /// Its id in the component, or `None` for the component's root.
    id: Option<String>,
    /// It has auto layout.
    layout: bool,
}

impl Slots {
    pub fn of(project: &Project) -> Slots {
        let of_component = |c: &Component| {
            let slots = c.slots.iter().map(|(name, slot)| {
                let frame = Frame {
                    id: (slot.node != c.root.id).then(|| slot.node.clone()),
                    layout: find(&c.root, &slot.node).is_some_and(|n| n.layout.is_some()),
                };
                (name.clone(), frame)
            });
            slots.collect()
        };
        let all = project.components.iter();
        Slots(
            all.filter(|(_, c)| !c.doc.slots.is_empty())
                .map(|(id, c)| (id.clone(), of_component(&c.doc)))
                .collect(),
        )
    }

    fn frame(&self, instance: &Node, slot: Option<&str>) -> Option<&Frame> {
        self.0.get(instance.component.as_ref()?)?.get(slot?)
    }

    /// Whether auto layout places what is in `parent`, or in one of its slots.
    pub fn lays_out(&self, parent: &Node, slot: Option<&str>) -> bool {
        match parent.kind {
            NodeType::Instance => self.frame(parent, slot).is_some_and(|f| f.layout),
            _ => parent.layout.is_some(),
        }
    }

    /// The id on the resolved screen of the frame that layers in `parent`, or
    /// in one of its slots, are placed from.
    pub fn frame_id(&self, parent: &Node, slot: Option<&str>) -> String {
        match self.frame(parent, slot).and_then(|f| f.id.as_ref()) {
            Some(frame) => format!("{}/{frame}", parent.id),
            None => parent.id.clone(),
        }
    }

    /// The slot that a new layer in `parent` goes in. An instance with one
    /// slot needs no name for it. Frames have none.
    pub fn choose(&self, parent: &Node, wanted: Option<&str>) -> Result<Option<String>, String> {
        if parent.kind != NodeType::Instance {
            return match wanted {
                None => Ok(None),
                Some(_) => Err(format!(
                    "`{}` is not an instance, so it has no slots; leave out `slot`",
                    parent.id
                )),
            };
        }
        let component = parent.component.as_deref().unwrap_or_default();
        let slots = self.0.get(component);
        let names = || slots.into_iter().flatten().map(|(name, _)| name);
        match (wanted, names().count()) {
            (_, 0) => Err(format!(
                "`{}` is an instance of `{component}`, which has no slots",
                parent.id
            )),
            (Some(w), _) if names().any(|n| n == w) => Ok(Some(w.to_owned())),
            (Some(w), _) => Err(format!(
                "`{component}` has no slot `{w}`; it has {}",
                quoted(names())
            )),
            (None, 1) => Ok(names().next().cloned()),
            (None, _) => Err(format!(
                "`{component}` has more than one slot; set `slot` to one of {}",
                quoted(names())
            )),
        }
    }
}

fn quoted<'a>(names: impl Iterator<Item = &'a String>) -> String {
    let names: Vec<String> = names.map(|n| format!("`{n}`")).collect();
    names.join(", ")
}

/// Checks the layers an instance puts in slots. Diagnostics have no file yet.
pub(crate) fn check_content(project: &Project, instance: &Node) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    // An instance without a component that exists is reported for that.
    let Some(component) = instance
        .component
        .as_ref()
        .and_then(|id| project.components.get(id))
        .map(|c| &c.doc)
    else {
        return diags;
    };
    let has = match component.slots.len() {
        0 => "it has none".to_owned(),
        _ => format!("it has {}", quoted(component.slots.keys())),
    };
    let mut count: HashMap<&str, u32> = HashMap::new();
    for layer in &instance.children {
        let Some(name) = layer.slot.as_deref() else {
            let message = format!(
                "a layer in an instance needs `slot`; for `{}` {has}",
                component.id
            );
            diags.push(Diagnostic::error("missing-field", message).at_node(&layer.id));
            continue;
        };
        let Some(slot) = component.slots.get(name) else {
            let message = format!(
                "`{}` has no slot `{name}`, so this layer is not shown; {has}",
                component.id
            );
            diags.push(Diagnostic::error("unknown-slot", message).at_node(&layer.id));
            continue;
        };
        if layer.visible == Some(false) {
            continue;
        }
        *count.entry(name).or_default() += 1;
        let allowed = layer
            .component
            .as_ref()
            .is_some_and(|c| slot.allow.contains(c));
        if !slot.allow.is_empty() && !allowed {
            let message = format!(
                "slot `{name}` of `{}` is meant for {} only",
                component.id,
                quoted(slot.allow.iter())
            );
            diags.push(Diagnostic::warning("slot-limit", message).at_node(&layer.id));
        }
    }
    for (name, slot) in &component.slots {
        let found = count.get(name.as_str()).copied().unwrap_or(0);
        if let Some(max) = slot.max
            && found > max
        {
            let layers = if max == 1 { "layer" } else { "layers" };
            let message = format!(
                "slot `{name}` of `{}` is meant for at most {max} {layers}, found {found}",
                component.id
            );
            diags.push(Diagnostic::warning("slot-limit", message).at_node(&instance.id));
        }
    }
    diags
}

/// Checks the slots a component says it has. Diagnostics have no file yet.
pub(crate) fn check_component(project: &Project, component: &Component) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let mut error = |code: &str, message: String| diags.push(Diagnostic::error(code, message));
    for (name, slot) in &component.slots {
        if name.is_empty() || name.contains(['/', ' ']) {
            error(
                "slot",
                format!("slot name `{name}` must be non-empty with no spaces or slashes"),
            );
        }
        for id in &slot.allow {
            if !project.components.contains_key(id) {
                error(
                    "unknown-component",
                    format!("slot `{name}` allows component `{id}`, which does not exist"),
                );
            }
        }
        if slot.max == Some(0) {
            error("slot", format!("`max` of slot `{name}` must be at least 1"));
        }
        let Some(frame) = find(&component.root, &slot.node) else {
            error(
                "slot",
                format!("slot `{name}` is at unknown node `{}`", slot.node),
            );
            continue;
        };
        if frame.kind != NodeType::Frame {
            error(
                "slot",
                format!(
                    "slot `{name}` must be at a frame; `{}` is not one",
                    slot.node
                ),
            );
        }
        for (other, at) in &component.slots {
            if at.node == slot.node && other < name {
                error(
                    "slot",
                    format!("slots `{other}` and `{name}` are both at `{}`", slot.node),
                );
            } else if at.node != slot.node && find(frame, &at.node).is_some() {
                error(
                    "slot",
                    format!(
                        "slot `{other}` is in the default content of slot `{name}`, so filling `{name}` would remove it"
                    ),
                );
            }
        }
    }
    diags
}
