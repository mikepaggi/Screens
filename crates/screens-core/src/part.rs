//! Reading part of a screen, for agents: a large screen is too long to read
//! whole. Works on replies as JSON, so stored documents and resolved screens
//! are cut the same way.
//!
//! A cut document has fields the format does not (`partial`, `childCount`), so
//! it is refused if it is ever sent back as a whole screen.

use serde_json::{Value as Json, json};
use std::collections::BTreeSet;

/// Set on a screen or document that has only some of its layers.
pub const PARTIAL: &str = "partial";
/// Replaces a layer's `children` when they are left out: how many there are.
pub const CHILD_COUNT: &str = "childCount";

/// Which part of a screen to read. The default is all of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    /// A layer to read with what is inside it, instead of the screen.
    pub node: Option<String>,
    /// How many levels of layers to read below the layer, or the screen.
    pub depth: Option<usize>,
}

/// The layers of one tree, by id.
#[derive(Default)]
struct Layers {
    /// Still in the reply.
    shown: BTreeSet<String>,
    /// In the part asked for, also when too deep to show.
    inside: BTreeSet<String>,
}

impl Part {
    /// Reads `node` and `depth` from a request.
    pub fn from_request(request: &Json) -> Result<Part, String> {
        let node = match request.get("node") {
            None | Some(Json::Null) => None,
            Some(Json::String(id)) => Some(id.clone()),
            Some(_) => return Err("`node` must be a layer id".into()),
        };
        let depth = match request.get("depth") {
            None | Some(Json::Null) => None,
            Some(v) => Some(
                v.as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .ok_or("`depth` must be a whole number, 0 or more")?,
            ),
        };
        Ok(Part { node, depth })
    }

    /// Cuts a reply down to this part: the layers in its `screen` and
    /// `document`, and the `overrides`, `comments` and `diagnostics` about them.
    pub fn keep(&self, reply: &mut Json) -> Result<(), String> {
        if *self == Part::default() {
            return Ok(());
        }
        let missing = |id: &str| format!("layer `{id}` is not on this screen");
        let node = self.node.as_deref();
        let resolved = match reply.get_mut("screen") {
            Some(screen) => Some(
                self.cut(screen, node)
                    .ok_or_else(|| missing(node.unwrap_or_default()))?,
            ),
            None => None,
        };
        let mut stored = None;
        if let Some(doc) = reply.get_mut("document") {
            // A layer inside an instance is stored in its component, so the
            // document shows the instance.
            let node = match &resolved {
                Some(_) => node.map(instance_of),
                None => node,
            };
            let layers = self
                .cut(doc, node)
                .ok_or_else(|| missing(node.unwrap_or_default()))?;
            if let Some(breakpoints) = doc.get_mut("breakpoints").and_then(Json::as_object_mut) {
                for breakpoint in breakpoints.values_mut() {
                    keep_overrides(breakpoint.get_mut("overrides"), &layers);
                }
            }
            if let Some(states) = doc.get_mut("states").and_then(Json::as_object_mut) {
                for state in states.values_mut() {
                    keep_overrides(state.get_mut("overrides"), &layers);
                }
            }
            let behavior = doc.get_mut("behavior").and_then(|b| b.get_mut("layers"));
            if let Some(about) = behavior.and_then(Json::as_object_mut) {
                about.retain(|id, _| layers.shown.contains(instance_of(id)));
            }
            if node.is_some() {
                keep_about(doc.get_mut("comments"), &layers);
            }
            stored = Some(layers);
        }
        let Some(layers) = resolved.as_ref().or(stored.as_ref()) else {
            return Ok(());
        };
        keep_overrides(
            reply.get_mut("overrides"),
            stored.as_ref().unwrap_or(layers),
        );
        if node.is_some() {
            keep_about(reply.get_mut("diagnostics"), layers);
        }
        Ok(())
    }

    /// Cuts one tree, whose `children` are its top-level layers. `None` when
    /// it does not have `node`.
    fn cut(&self, tree: &mut Json, node: Option<&str>) -> Option<Layers> {
        let mut layers = Layers::default();
        let cut_any = match node {
            Some(id) => {
                let mut layer = find(tree, id)?.clone();
                self.cut_layer(&mut layer, 0, &mut layers);
                tree["children"] = json!([layer]);
                true
            }
            None => self.cut_layer(tree, 0, &mut layers),
        };
        if cut_any {
            tree[PARTIAL] = json!(true);
        }
        Some(layers)
    }

    /// Leaves out what is too deep below a layer, `level` levels down already.
    /// Says whether there was any.
    fn cut_layer(&self, layer: &mut Json, level: usize, layers: &mut Layers) -> bool {
        if let Some(id) = layer["id"].as_str() {
            layers.shown.insert(id.to_owned());
            layers.inside.insert(id.to_owned());
        }
        let Some(children) = layer.get_mut("children").and_then(Json::as_array_mut) else {
            return false;
        };
        if self.depth.is_none_or(|depth| level < depth) {
            let mut cut = false;
            for child in children {
                cut |= self.cut_layer(child, level + 1, layers);
            }
            return cut;
        }
        let count = children.len();
        if count == 0 {
            return false;
        }
        children.iter().for_each(|c| collect(c, &mut layers.inside));
        if let Some(fields) = layer.as_object_mut() {
            // Not `remove`, which moves the last field into the gap.
            fields.retain(|key, _| key != "children");
        }
        layer[CHILD_COUNT] = json!(count);
        true
    }
}

/// The layer that holds `id` in the document: the instance, for `row/label`.
fn instance_of(id: &str) -> &str {
    id.split_once('/').map_or(id, |(instance, _)| instance)
}

fn children(tree: &Json) -> impl Iterator<Item = &Json> {
    tree["children"].as_array().into_iter().flatten()
}

fn find<'a>(tree: &'a Json, id: &str) -> Option<&'a Json> {
    children(tree).find_map(|c| if c["id"] == id { Some(c) } else { find(c, id) })
}

fn collect(layer: &Json, ids: &mut BTreeSet<String>) {
    ids.extend(layer["id"].as_str().map(str::to_owned));
    children(layer).for_each(|c| collect(c, ids));
}

fn keep_overrides(overrides: Option<&mut Json>, layers: &Layers) {
    if let Some(overrides) = overrides.and_then(Json::as_object_mut) {
        overrides.retain(|id, _| layers.shown.contains(id));
    }
}

/// Keeps the comments or diagnostics whose `node` is in the part asked for.
fn keep_about(list: Option<&mut Json>, layers: &Layers) {
    if let Some(list) = list.and_then(Json::as_array_mut) {
        list.retain(|item| {
            item["node"].as_str().is_some_and(|id| {
                layers.inside.contains(id) || layers.inside.contains(instance_of(id))
            })
        });
    }
}
