//! Edits shared by the canvas, the CLI and (next) the MCP server. Every edit
//! changes the document, writes it back in canonical form and leaves
//! validation to the caller, so people and agents go through the same path.

use crate::model::{Node, NumValue, Screen, token_ref};
use crate::project::{Project, ProjectError};
use crate::resolve::{ResolvedNode, ResolvedScreen};
use serde_json::Value as Json;

#[derive(Debug, thiserror::Error)]
pub enum EditError {
    #[error("screen `{0}` does not exist")]
    NoScreen(String),
    #[error("node `{0}` does not exist on this screen")]
    NoNode(String),
    #[error("`{0}` is inside a component instance; edit the instance or the component")]
    InsideInstance(String),
    #[error("`{0}` is placed by auto layout; reorder it or set `absolute: true` to move it freely")]
    InLayout(String),
    #[error("`{field}` of `{node}` is `{value}`; only plain numbers can be nudged")]
    NotNumeric {
        node: String,
        field: String,
        value: String,
    },
    #[error("invalid value for `{field}`: {reason}")]
    Invalid { field: String, reason: String },
    #[error(transparent)]
    Save(#[from] ProjectError),
}

/// The editable node under a point, topmost first. Nodes inside instances
/// resolve to the instance, which is what a designer placed.
pub fn hit_test(screen: &ResolvedScreen, x: f64, y: f64) -> Option<String> {
    fn go(n: &ResolvedNode, x: f64, y: f64) -> Option<String> {
        if n.opacity <= 0.0 {
            return None;
        }
        let inside = n.rect.contains_point(x, y);
        if n.clip && !inside {
            return None;
        }
        // Children paint over their parent, later siblings over earlier ones.
        for c in n.children.iter().rev() {
            if let Some(hit) = go(c, x, y) {
                return Some(hit);
            }
        }
        inside.then(|| n.id.clone())
    }
    screen
        .children
        .iter()
        .rev()
        .find_map(|n| go(n, x, y))
        .map(|id| editable_id(&id).to_owned())
}

/// `instance/inner/node` → `instance`.
pub fn editable_id(id: &str) -> &str {
    id.split('/').next().unwrap_or(id)
}

fn find<'a>(nodes: &'a mut [Node], id: &str) -> Option<&'a mut Node> {
    for n in nodes.iter_mut() {
        if n.id == id {
            return Some(n);
        }
        if let Some(found) = find(&mut n.children, id) {
            return Some(found);
        }
    }
    None
}

/// Whether the node's parent lays it out (so `x`/`y` are ignored).
fn placed_by_layout(nodes: &[Node], id: &str, parent_layout: bool) -> Option<bool> {
    for n in nodes {
        if n.id == id {
            return Some(parent_layout && n.absolute != Some(true));
        }
        if let Some(r) = placed_by_layout(&n.children, id, n.layout.is_some()) {
            return Some(r);
        }
    }
    None
}

fn with_screen<T>(
    project: &mut Project,
    screen_id: &str,
    f: impl FnOnce(&mut Screen) -> Result<T, EditError>,
) -> Result<T, EditError> {
    let loaded = project
        .screens
        .get_mut(screen_id)
        .ok_or_else(|| EditError::NoScreen(screen_id.to_owned()))?;
    let mut doc = loaded.doc.clone();
    let out = f(&mut doc)?;
    project.save_screen(&doc)?;
    project.screens.get_mut(screen_id).unwrap().doc = doc;
    Ok(out)
}

fn check_editable(id: &str) -> Result<(), EditError> {
    if id.contains('/') {
        Err(EditError::InsideInstance(id.to_owned()))
    } else {
        Ok(())
    }
}

/// Moves a node by a delta in points and saves the screen.
pub fn move_node(
    project: &mut Project,
    screen_id: &str,
    node_id: &str,
    dx: f64,
    dy: f64,
) -> Result<(), EditError> {
    check_editable(node_id)?;
    with_screen(project, screen_id, |screen| {
        match placed_by_layout(&screen.children, node_id, false) {
            None => return Err(EditError::NoNode(node_id.to_owned())),
            Some(true) => return Err(EditError::InLayout(node_id.to_owned())),
            Some(false) => {}
        }
        let node = find(&mut screen.children, node_id).unwrap();
        for (field, slot, delta) in [("x", &mut node.x, dx), ("y", &mut node.y, dy)] {
            if delta == 0.0 {
                continue;
            }
            let current = match slot {
                None => 0.0,
                Some(NumValue::Num(v)) => *v,
                Some(NumValue::Ref(r)) => {
                    return Err(EditError::NotNumeric {
                        node: node_id.to_owned(),
                        field: field.into(),
                        value: r.clone(),
                    });
                }
            };
            // Whole points keep files tidy and diffs small.
            *slot = Some(NumValue::Num((current + delta).round()));
        }
        Ok(())
    })
}

/// Sets one field of a node to a JSON value (`null` removes it) and saves.
/// The node must still be valid afterwards, so typos are rejected.
pub fn set_field(
    project: &mut Project,
    screen_id: &str,
    node_id: &str,
    field: &str,
    value: Json,
) -> Result<(), EditError> {
    check_editable(node_id)?;
    if matches!(field, "id" | "children") {
        return Err(EditError::Invalid {
            field: field.into(),
            reason: "cannot be set this way".into(),
        });
    }
    if let Json::String(s) = &value
        && s.starts_with('{')
        && token_ref(s).is_none()
    {
        return Err(EditError::Invalid {
            field: field.into(),
            reason: format!("`{s}` is not a {{token}} reference"),
        });
    }
    with_screen(project, screen_id, |screen| {
        let node = find(&mut screen.children, node_id)
            .ok_or_else(|| EditError::NoNode(node_id.to_owned()))?;
        let mut json = serde_json::to_value(&*node).expect("nodes serialize");
        let obj = json.as_object_mut().unwrap();
        // `style.color` style paths set nested fields.
        let mut parts = field.split('.').peekable();
        let mut target = obj;
        while let Some(part) = parts.next() {
            if parts.peek().is_none() {
                if value.is_null() {
                    target.remove(part);
                } else {
                    target.insert(part.to_owned(), value.clone());
                }
                break;
            }
            let entry = target
                .entry(part.to_owned())
                .or_insert_with(|| Json::Object(Default::default()));
            target = entry.as_object_mut().ok_or_else(|| EditError::Invalid {
                field: field.into(),
                reason: format!("`{part}` is not an object"),
            })?;
        }
        *node = serde_json::from_value(json).map_err(|e| EditError::Invalid {
            field: field.into(),
            reason: e.to_string(),
        })?;
        Ok(())
    })
}

/// Inserts a node into a frame (or at the top level when `parent` is `None`)
/// at `index`, or at the end. Ids must be unique on the screen.
pub fn insert_node(
    project: &mut Project,
    screen_id: &str,
    parent: Option<&str>,
    index: Option<usize>,
    node: Node,
) -> Result<(), EditError> {
    if let Some(p) = parent {
        check_editable(p)?;
    }
    with_screen(project, screen_id, |screen| {
        fn has_id(nodes: &[Node], id: &str) -> bool {
            nodes.iter().any(|n| n.id == id || has_id(&n.children, id))
        }
        fn check_ids(n: &Node, screen: &[Node]) -> Result<(), EditError> {
            if has_id(screen, &n.id) {
                return Err(EditError::Invalid {
                    field: "id".into(),
                    reason: format!("`{}` is already used on this screen", n.id),
                });
            }
            n.children.iter().try_for_each(|c| check_ids(c, screen))
        }
        check_ids(&node, &screen.children)?;
        let siblings = match parent {
            None => &mut screen.children,
            Some(p) => {
                let parent =
                    find(&mut screen.children, p).ok_or_else(|| EditError::NoNode(p.to_owned()))?;
                if parent.kind != crate::model::NodeType::Frame {
                    return Err(EditError::Invalid {
                        field: "parent".into(),
                        reason: format!("`{p}` is not a frame"),
                    });
                }
                &mut parent.children
            }
        };
        let at = index.unwrap_or(siblings.len()).min(siblings.len());
        siblings.insert(at, node);
        Ok(())
    })
}

/// Removes a node and everything inside it.
pub fn remove_node(project: &mut Project, screen_id: &str, node_id: &str) -> Result<(), EditError> {
    check_editable(node_id)?;
    with_screen(project, screen_id, |screen| {
        fn remove(nodes: &mut Vec<Node>, id: &str) -> bool {
            if let Some(i) = nodes.iter().position(|n| n.id == id) {
                nodes.remove(i);
                return true;
            }
            nodes.iter_mut().any(|n| remove(&mut n.children, id))
        }
        if remove(&mut screen.children, node_id) {
            Ok(())
        } else {
            Err(EditError::NoNode(node_id.to_owned()))
        }
    })
}

/// Creates or replaces a whole screen.
pub fn write_screen(project: &mut Project, screen: Screen) -> Result<(), EditError> {
    if screen.id.is_empty()
        || !screen
            .id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(EditError::Invalid {
            field: "id".into(),
            reason: "use letters, digits, `-` and `_`".into(),
        });
    }
    let path = project.save_screen(&screen)?;
    let rel = path
        .strip_prefix(&project.root)
        .unwrap_or(&path)
        .to_string_lossy()
        .replace('\\', "/");
    project.screens.insert(
        screen.id.clone(),
        crate::project::Loaded {
            path: rel,
            doc: screen,
        },
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resolve::resolve_screen;
    use serde_json::json;

    fn project() -> (tempfile::TempDir, Project) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(
            root.join("screens.json"),
            json!({ "format": "screens/0", "name": "T" }).to_string(),
        )
        .unwrap();
        std::fs::create_dir_all(root.join("screens")).unwrap();
        let screen = json!({ "format": "screens/0", "id": "s", "name": "S", "width": 400, "height": 400, "children": [
            { "id": "box", "type": "rect", "x": 10, "y": 10, "width": 100, "height": 100, "fill": "#ff0000" },
            { "id": "stack", "type": "frame", "x": 200, "y": 0, "width": 100, "layout": { "direction": "column" }, "children": [
                { "id": "a", "type": "rect", "width": 100, "height": 50 }
            ] }
        ] });
        std::fs::write(root.join("screens/s.json"), screen.to_string()).unwrap();
        let p = Project::open(root).unwrap();
        (dir, p)
    }

    #[test]
    fn hit_test_finds_topmost() {
        let (_d, p) = project();
        let (s, _) = resolve_screen(&p, "s").unwrap();
        assert_eq!(hit_test(&s, 50.0, 50.0).as_deref(), Some("box"));
        assert_eq!(hit_test(&s, 250.0, 25.0).as_deref(), Some("a"));
        assert_eq!(hit_test(&s, 390.0, 390.0), None);
        assert_eq!(editable_id("btn/label"), "btn");
    }

    #[test]
    fn move_saves_canonical_file() {
        let (_d, mut p) = project();
        move_node(&mut p, "s", "box", 5.4, -3.0).unwrap();
        let reopened = Project::open(&p.root).unwrap();
        let node = &reopened.screens["s"].doc.children[0];
        assert_eq!(
            (node.x.clone(), node.y.clone()),
            (Some(NumValue::Num(15.0)), Some(NumValue::Num(7.0)))
        );
        let text = std::fs::read_to_string(p.root.join("screens/s.json")).unwrap();
        assert!(text.ends_with("}\n") && text.contains("\n  \"id\": \"s\""));
        assert!(matches!(
            move_node(&mut p, "s", "a", 1.0, 0.0),
            Err(EditError::InLayout(_))
        ));
    }

    #[test]
    fn set_field_validates_and_supports_paths() {
        let (_d, mut p) = project();
        set_field(&mut p, "s", "box", "fill", json!("{color.brand}")).unwrap();
        set_field(&mut p, "s", "box", "a11y.label", json!("Red box")).unwrap();
        let node = &p.screens["s"].doc.children[0];
        assert_eq!(node.fill.as_ref().unwrap().0, "{color.brand}");
        assert_eq!(
            node.a11y.as_ref().unwrap().label.as_deref(),
            Some("Red box")
        );
        assert!(set_field(&mut p, "s", "box", "colour", json!("red")).is_err());
        assert!(set_field(&mut p, "s", "box", "fill", json!("{oops")).is_err());
        set_field(&mut p, "s", "box", "fill", Json::Null).unwrap();
        assert!(p.screens["s"].doc.children[0].fill.is_none());
    }

    #[test]
    fn insert_remove_and_write() {
        let (_d, mut p) = project();
        let node: Node = serde_json::from_value(
            json!({ "id": "b", "type": "rect", "width": 100, "height": 20 }),
        )
        .unwrap();
        insert_node(&mut p, "s", Some("stack"), Some(0), node.clone()).unwrap();
        assert_eq!(p.screens["s"].doc.children[1].children[0].id, "b");
        assert!(
            insert_node(&mut p, "s", None, None, node).is_err(),
            "duplicate id"
        );
        remove_node(&mut p, "s", "stack").unwrap();
        assert_eq!(p.screens["s"].doc.children.len(), 1);

        let mut screen = p.screens["s"].doc.clone();
        screen.id = "copy".into();
        write_screen(&mut p, screen).unwrap();
        assert!(Project::open(&p.root).unwrap().screens.contains_key("copy"));
    }
}
