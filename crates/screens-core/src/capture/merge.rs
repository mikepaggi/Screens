//! Puts the widths of a page together as one screen: the narrowest is the base
//! design, and each wider one becomes what is different at its breakpoint. The
//! result shows exactly the layers each width was drawn with, so where auto
//! layout fits at one width and positions at another, each keeps its own.

use crate::breakpoints::{apply_order, merge};
use crate::model::*;
use serde_json::{Map, Value as Json};
use std::collections::{BTreeMap, HashMap};

type Fields = Map<String, Json>;

/// One width, as layers of its own.
pub(super) struct Drawing {
    pub breakpoint: String,
    /// Where the breakpoint starts.
    pub starts: f64,
    pub width: f64,
    pub height: f64,
    pub children: Vec<Node>,
}

/// The new ids of layers that had the id of another kind of layer, or of one in
/// another frame, for each width.
pub(super) type Renamed = Vec<HashMap<String, String>>;

/// Adds the wider ones, narrowest first, to a screen that is the narrowest.
pub(super) fn widths(screen: &mut Screen, mut wider: Vec<Drawing>) -> Renamed {
    let mut renamed = Renamed::new();
    for drawing in &mut wider {
        let mut known = HashMap::new();
        index(&screen.children, None, &mut known);
        let mut names = HashMap::new();
        rename(&mut drawing.children, None, &mut known, &mut names);
        renamed.push(names);
        insert(&mut screen.children, &drawing.children);
    }
    let mut now = HashMap::new();
    let mut orders = HashMap::new();
    read(&screen.children, None, &mut now, &mut orders);
    let base_height = screen.height;
    for drawing in &wider {
        let mut entry = ScreenBreakpoint {
            width: (drawing.width != drawing.starts).then_some(drawing.width),
            height: (drawing.height != base_height).then_some(drawing.height),
            ..Default::default()
        };
        change(None, &drawing.children, &mut now, &mut orders, &mut entry);
        let name = drawing.breakpoint.clone();
        screen.breakpoints.insert(name, entry);
    }
    renamed
}

type Known = HashMap<String, (Option<String>, NodeType)>;

fn index(nodes: &[Node], parent: Option<&str>, known: &mut Known) {
    for node in nodes {
        known.insert(node.id.clone(), (parent.map(str::to_owned), node.kind));
        index(&node.children, Some(&node.id), known);
    }
}

/// A layer can only be in one frame, and be of one kind. One that isn't at this
/// width gets another id, so that both are there.
fn rename(
    nodes: &mut [Node],
    parent: Option<&str>,
    known: &mut Known,
    names: &mut HashMap<String, String>,
) {
    for node in nodes {
        let here = (parent.map(str::to_owned), node.kind);
        if known.get(&node.id).is_some_and(|there| *there != here) {
            let mut more = (2..).map(|n| format!("{}-{n}", node.id));
            let id = more.find(|id| !known.contains_key(id));
            let id = id.expect("numbers never run out");
            names.insert(node.id.clone(), id.clone());
            node.id = id;
        }
        known.insert(node.id.clone(), here);
        rename(&mut node.children, Some(&node.id), known, names);
    }
}

/// Adds the layers that aren't there yet, hidden, beside those they are beside.
fn insert(all: &mut Vec<Node>, nodes: &[Node]) {
    let mut next = 0;
    for node in nodes {
        match all.iter().position(|n| n.id == node.id) {
            Some(i) => {
                insert(&mut all[i].children, &node.children);
                next = i + 1;
            }
            None => {
                let mut node = node.clone();
                node.visible = Some(false);
                all.insert(next, node);
                next += 1;
            }
        }
    }
}

/// The fields of a layer, without what is in it.
fn fields(node: &Node) -> Fields {
    let mut own = node.clone();
    own.children.clear();
    match serde_json::to_value(own).expect("nodes serialize") {
        Json::Object(fields) => fields,
        _ => unreachable!("a node is an object"),
    }
}

/// The ids in each frame, by its own, in the order they have now.
type Orders = HashMap<Option<String>, Vec<String>>;

fn read(
    nodes: &[Node],
    parent: Option<&str>,
    now: &mut HashMap<String, Fields>,
    orders: &mut Orders,
) {
    let ids = nodes.iter().map(|n| n.id.clone()).collect();
    orders.insert(parent.map(str::to_owned), ids);
    for node in nodes {
        now.insert(node.id.clone(), fields(node));
        read(&node.children, Some(&node.id), now, orders);
    }
}

/// Notes in `entry` what has to change from `now` to show `nodes`, and changes
/// `now` to that.
fn change(
    parent: Option<&str>,
    nodes: &[Node],
    now: &mut HashMap<String, Fields>,
    orders: &mut Orders,
    entry: &mut ScreenBreakpoint,
) {
    let all = orders.entry(parent.map(str::to_owned)).or_default();
    let wanted: Vec<String> = nodes.iter().map(|n| n.id.clone()).collect();
    if !all.iter().filter(|id| wanted.contains(id)).eq(&wanted) {
        apply_order(all, &wanted, Clone::clone);
        match parent {
            None => entry.child_order.clone_from(all),
            Some(id) => {
                let fields = entry.overrides.entry(id.to_owned()).or_default();
                fields.insert(CHILD_ORDER.into(), Json::from(all.clone()));
            }
        }
    }
    let gone: Vec<String> = all
        .iter()
        .filter(|id| !wanted.contains(id))
        .cloned()
        .collect();
    let hidden = |f: &Fields| f.get("visible") == Some(&Json::Bool(false));
    for id in gone {
        let was = now.get_mut(&id).expect("every layer was read");
        if !hidden(was) {
            let hide = Map::from_iter([("visible".to_owned(), Json::Bool(false))]);
            merge(was, &hide);
            entry.overrides.entry(id).or_default().extend(hide);
        }
    }
    for node in nodes {
        let was = now.get_mut(&node.id).expect("every layer was read");
        let mut wanted = fields(node);
        if was.contains_key("visible") {
            // Once it is hidden somewhere, it says that it is there.
            wanted.insert("visible".into(), Json::Bool(true));
        }
        let changes = difference(was, &wanted);
        if !changes.is_empty() {
            let own = entry.overrides.entry(node.id.clone()).or_default();
            own.extend(changes);
            *was = wanted;
        }
        change(Some(&node.id), &node.children, now, orders, entry);
    }
}

/// What to merge into `from` to get `to`. Null takes a field away.
fn difference(from: &Fields, to: &Fields) -> Fields {
    let mut out = Fields::new();
    for (key, value) in to {
        match (from.get(key), value) {
            (Some(was), _) if was == value => {}
            (Some(Json::Object(was)), Json::Object(value)) => {
                out.insert(key.clone(), Json::Object(difference(was, value)));
            }
            _ => {
                out.insert(key.clone(), value.clone());
            }
        }
    }
    for key in from.keys().filter(|k| !to.contains_key(*k)) {
        out.insert(key.clone(), Json::Null);
    }
    out
}

/// The breakpoint each width is for, by its place in the list: the widest that
/// starts at or below it. Widths are in order, and the first is the base design.
pub(super) fn breakpoints(
    system: &[crate::breakpoints::Breakpoint],
    widths: &[f64],
) -> Result<BTreeMap<usize, (String, f64)>, String> {
    let mut out: BTreeMap<usize, (String, f64)> = BTreeMap::new();
    for (i, width) in widths.iter().enumerate().skip(1) {
        let at = system.iter().rfind(|b| b.min_width <= *width);
        let Some(at) = at.filter(|b| b.min_width > widths[0]) else {
            return Err(format!(
                "no breakpoint starts between the widths {} and {width}, so they can't be one screen; capture one of them",
                widths[0]
            ));
        };
        if out.values().any(|(name, _)| *name == at.name) {
            return Err(format!(
                "the widths {} and {width} are both for the breakpoint `{}`; capture one of them",
                widths[i - 1],
                at.name
            ));
        }
        out.insert(i, (at.name.clone(), at.min_width));
    }
    Ok(out)
}
