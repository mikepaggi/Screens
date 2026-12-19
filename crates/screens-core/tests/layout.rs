//! Auto layout, measured with the deterministic estimate measurer
//! (glyphs 0.55em wide, so 16pt text is 8.8pt per character and 20pt per line).

use screens_core::Project;
use screens_core::resolve::{Rect, ResolvedNode, resolve_screen};
use screens_core::validate::validate_screen;
use serde_json::{Value, json};

fn project_with(children: Value) -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(
        root.join("screens.json"),
        json!({ "format": "screens/0", "name": "T" }).to_string(),
    )
    .unwrap();
    std::fs::create_dir_all(root.join("tokens")).unwrap();
    std::fs::write(
        root.join("tokens/t.tokens.json"),
        json!({ "space": { "$type": "dimension", "md": { "$value": { "value": 16, "unit": "px" } } } }).to_string(),
    )
    .unwrap();
    std::fs::create_dir_all(root.join("screens")).unwrap();
    let screen = json!({ "format": "screens/0", "id": "s", "name": "S", "width": 400, "height": 800, "children": children });
    std::fs::write(root.join("screens/s.json"), screen.to_string()).unwrap();
    let project = Project::open(root).unwrap();
    (dir, project)
}

fn rects(project: &Project) -> std::collections::HashMap<String, Rect> {
    let (screen, diags) = resolve_screen(project, "s").unwrap();
    assert!(diags.is_empty(), "{diags:#?}");
    screen
        .walk()
        .into_iter()
        .map(|(n, _): (&ResolvedNode, usize)| (n.id.clone(), n.rect))
        .collect()
}

fn r(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { x, y, w, h }
}

fn text(id: &str, s: &str) -> Value {
    json!({ "id": id, "type": "text", "text": s })
}

#[test]
fn column_hugs_its_children() {
    let (_d, p) = project_with(json!([{
        "id": "col", "type": "frame", "x": 10, "y": 20,
        "layout": { "direction": "column", "gap": "{space.md}", "padding": 8 },
        "children": [ text("a", "Hi"), { "id": "b", "type": "rect", "width": 100, "height": 30 } ]
    }]));
    let r_ = rects(&p);
    assert_eq!(r_["a"], r(18.0, 28.0, 17.6, 20.0));
    assert_eq!(r_["b"], r(18.0, 64.0, 100.0, 30.0));
    // 8 + 20 + 16 + 30 + 8 tall, 8 + 100 + 8 wide.
    assert_eq!(r_["col"], r(10.0, 20.0, 116.0, 82.0));
}

#[test]
fn row_shares_space_between_fill_children() {
    let (_d, p) = project_with(json!([{
        "id": "row", "type": "frame", "width": 300, "height": 40,
        "layout": { "direction": "row", "gap": 10 },
        "children": [
            { "id": "a", "type": "rect", "width": 80, "height": 20 },
            { "id": "b", "type": "rect", "width": "fill", "height": 20 },
            { "id": "c", "type": "rect", "width": "fill", "height": "fill" }
        ]
    }]));
    let r_ = rects(&p);
    // (300 - 80 - 2 * 10) / 2 = 100 each; `fill` height stretches across the row.
    assert_eq!(r_["a"], r(0.0, 0.0, 80.0, 20.0));
    assert_eq!(r_["b"], r(90.0, 0.0, 100.0, 20.0));
    assert_eq!(r_["c"], r(200.0, 0.0, 100.0, 40.0));
}

#[test]
fn justify_and_align() {
    let (_d, p) = project_with(json!([
        {
            "id": "center", "type": "frame", "width": 200, "height": 100,
            "layout": { "direction": "row", "justify": "center", "align": "center" },
            "children": [ { "id": "a", "type": "rect", "width": 50, "height": 20 } ]
        },
        {
            "id": "between", "type": "frame", "y": 100, "width": 200, "height": 100,
            "layout": { "direction": "row", "justify": "space-between", "align": "end" },
            "children": [
                { "id": "b", "type": "rect", "width": 50, "height": 20 },
                { "id": "c", "type": "rect", "width": 50, "height": 30 }
            ]
        }
    ]));
    let r_ = rects(&p);
    assert_eq!(r_["a"], r(75.0, 40.0, 50.0, 20.0));
    assert_eq!(r_["b"], r(0.0, 180.0, 50.0, 20.0));
    assert_eq!(r_["c"], r(150.0, 170.0, 50.0, 30.0));
}

#[test]
fn fill_width_text_wraps_and_grows_the_column() {
    // 30 characters at 8.8pt = 264pt, wrapped at 100pt = 3 lines of 20pt.
    let (_d, p) = project_with(json!([{
        "id": "col", "type": "frame", "width": 100,
        "layout": { "direction": "column" },
        "children": [ { "id": "t", "type": "text", "width": "fill", "text": "abcdefghijklmnopqrstuvwxyzabcd" } ]
    }]));
    let r_ = rects(&p);
    assert_eq!(r_["t"], r(0.0, 0.0, 100.0, 60.0));
    assert_eq!(r_["col"].h, 60.0);
    let (screen, _) = resolve_screen(&p, "s").unwrap();
    assert!(screen.children[0].children[0].text.as_ref().unwrap().wrap);
}

#[test]
fn stretch_and_absolute_children() {
    let (_d, p) = project_with(json!([{
        "id": "col", "type": "frame", "width": 200, "height": 200,
        "layout": { "direction": "column", "align": "stretch", "padding": { "left": 10, "right": 10 } },
        "children": [
            { "id": "a", "type": "frame", "height": 40 },
            { "id": "badge", "type": "rect", "absolute": true, "x": 180, "y": -5, "width": 10, "height": 10 }
        ]
    }]));
    let r_ = rects(&p);
    assert_eq!(r_["a"], r(10.0, 0.0, 180.0, 40.0));
    assert_eq!(r_["badge"], r(180.0, -5.0, 10.0, 10.0));
}

#[test]
fn layout_misuse_is_reported() {
    let (_d, p) = project_with(json!([
        { "id": "a", "type": "rect", "width": "fill", "height": 10 },
        { "id": "b", "type": "rect", "width": "hug", "height": 10 },
        { "id": "c", "type": "text", "text": "x", "layout": { "direction": "row" } }
    ]));
    let diags = validate_screen(&p, "s");
    let found = |code: &str, node: &str| {
        diags
            .iter()
            .any(|d| d.code == code && d.node.as_deref() == Some(node))
    };
    assert!(found("layout", "a"), "{diags:#?}");
    assert!(found("bad-value", "b"), "{diags:#?}");
    assert!(found("layout", "c"), "{diags:#?}");
}
