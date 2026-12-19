//! Auto layout, measured with the deterministic estimate measurer
//! (glyphs 0.55em wide, so 16pt text is 8.8pt per character and 20pt per line).

use screens_core::Project;
use screens_core::edit;
use screens_core::model::{Direction, NumValue};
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

/// A row with an icon and fill-width text, above a 10pt bar, in a 300pt column.
fn card(label: &str) -> Value {
    json!([{
        "id": "col", "type": "frame", "width": 300,
        "layout": { "direction": "column" },
        "children": [
            { "id": "row", "type": "frame", "width": "fill",
              "layout": { "direction": "row", "gap": 8 },
              "children": [
                { "id": "icon", "type": "rect", "width": 24, "height": 24 },
                { "id": "t", "type": "text", "text": label, "width": "fill" }
              ] },
            { "id": "below", "type": "rect", "width": 50, "height": 10 }
        ]
    }])
}

#[test]
fn text_wrapping_in_a_nested_row_pushes_siblings_down() {
    // 40 characters = 352pt, wrapped at 300 - 24 - 8 = 268pt is 2 lines.
    let (_d, p) = project_with(card("abcdefghijklmnopqrstuvwxyzabcdefghijklmn"));
    let r_ = rects(&p);
    assert_eq!(r_["t"], r(32.0, 0.0, 268.0, 40.0));
    assert_eq!(r_["row"], r(0.0, 0.0, 300.0, 40.0));
    assert_eq!(r_["below"], r(0.0, 40.0, 50.0, 10.0));
    assert_eq!(r_["col"].h, 50.0);
}

#[test]
fn edits_reflow_siblings_and_parents() {
    let (_d, mut p) = project_with(card("Short"));
    assert_eq!(rects(&p)["below"].y, 24.0);

    // Longer text wraps, so the row, the bar below it and the column move.
    let long = "abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyzabcdefghij";
    edit::set_field(&mut p, "s", "t", "text", json!(long)).unwrap();
    let r_ = rects(&p);
    assert_eq!(r_["t"].h, 60.0);
    assert_eq!(r_["below"].y, 60.0);
    assert_eq!(r_["col"].h, 70.0);

    // A taller icon grows the row.
    edit::set_field(&mut p, "s", "icon", "height", json!(80)).unwrap();
    assert_eq!(rects(&p)["below"].y, 80.0);

    // Added and removed layers move the ones after them.
    let extra = json!({ "id": "extra", "type": "rect", "width": 10, "height": 30 });
    edit::insert_node(
        &mut p,
        "s",
        Some("col"),
        Some(0),
        serde_json::from_value(extra).unwrap(),
    )
    .unwrap();
    let r_ = rects(&p);
    assert_eq!(r_["row"].y, 30.0);
    assert_eq!(r_["below"].y, 110.0);
    assert_eq!(r_["col"].h, 120.0);
    edit::remove_node(&mut p, "s", "row").unwrap();
    let r_ = rects(&p);
    assert_eq!(r_["below"].y, 30.0);
    assert_eq!(r_["col"].h, 40.0);
}

#[test]
fn hugging_rows_and_columns_measure_what_they_place() {
    // A column in a row, filling the row's width, holding wrapping text:
    // the row is as tall as the wrapped text, not one line.
    let (_d, p) = project_with(json!([{
        "id": "row", "type": "frame", "width": 200,
        "layout": { "direction": "row", "padding": 10 },
        "children": [{
            "id": "col", "type": "frame", "width": "fill",
            "layout": { "direction": "column" },
            "children": [ { "id": "t", "type": "text", "width": "fill", "text": "abcdefghijklmnopqrstuvwxyzabcd" } ]
        }]
    }]));
    let r_ = rects(&p);
    // 264pt of text wrapped at 180pt is 2 lines.
    assert_eq!(r_["t"], r(10.0, 10.0, 180.0, 40.0));
    assert_eq!(r_["row"].h, 60.0);
}

#[test]
fn adding_auto_layout_makes_a_frame_hug_its_layers() {
    let (_d, mut p) = project_with(json!([
        { "id": "box", "type": "frame", "width": 160, "height": 120,
          "children": [
            { "id": "a", "type": "rect", "x": 4, "y": 4, "width": 40, "height": 20 },
            { "id": "b", "type": "rect", "x": 4, "y": 40, "width": 60, "height": 20 }
          ] },
        { "id": "empty", "type": "frame", "y": 300, "width": 160, "height": 120 },
        { "id": "wide", "type": "frame", "y": 500, "width": "fill", "height": 100,
          "children": [ { "id": "c", "type": "rect", "width": 10, "height": 10 } ] }
    ]));
    edit::add_auto_layout_at(&mut p, "s", "box", Direction::Column, None).unwrap();
    edit::add_auto_layout_at(&mut p, "s", "empty", Direction::Row, None).unwrap();
    let r_ = rects(&p);
    assert_eq!(r_["box"], r(0.0, 0.0, 60.0, 40.0));
    assert_eq!(r_["b"], r(0.0, 20.0, 60.0, 20.0));
    // An empty frame keeps its size rather than collapsing.
    assert_eq!(r_["empty"], r(0.0, 300.0, 160.0, 120.0));

    // It keeps growing with its content.
    edit::set_field(&mut p, "s", "a", "height", json!(50)).unwrap();
    assert_eq!(rects(&p)["box"].h, 70.0);

    // Fill sizes stay; only fixed ones hug.
    edit::add_auto_layout_at(&mut p, "s", "wide", Direction::Row, None).unwrap();
    let doc = &p.screens["s"].doc.children[2];
    assert_eq!(doc.width, Some(NumValue::Ref("fill".into())));
    assert_eq!(doc.height, None);

    assert!(edit::add_auto_layout_at(&mut p, "s", "a", Direction::Row, None).is_err());
}
