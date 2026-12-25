//! Auto layout, measured with the deterministic estimate measurer
//! (glyphs 0.55em wide, so 16pt text is 8.8pt per character and 20pt per line).

use screens_core::Project;
use screens_core::a11y::check_screen_in;
use screens_core::edit;
use screens_core::model::{Direction, Modes, NumValue};
use screens_core::resolve::{
    EstimateMeasurer, Rect, ResolvedNode, Spacing, resolve_screen, resolve_screen_locale,
    resolve_screen_scaled, text_scale,
};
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

// MARK: Wrapping

fn chip(id: &str, w: impl Into<Value>, h: impl Into<Value>) -> Value {
    json!({ "id": id, "type": "rect", "width": w.into(), "height": h.into() })
}

/// A frame at 0, 0 that wraps, with `fields` and `layout` merged in.
fn wrapping(direction: &str, fields: Value, layout: Value, children: Value) -> Value {
    let mut f = json!({ "id": "f", "type": "frame", "layout": { "direction": direction, "wrap": true, "gap": 10 }, "children": children });
    for (k, v) in layout.as_object().unwrap() {
        f["layout"][k] = v.clone();
    }
    for (k, v) in fields.as_object().unwrap() {
        f[k] = v.clone();
    }
    f
}

#[test]
fn a_row_wraps_and_hugs_its_lines() {
    let chips = json!([
        chip("a", 100, 20),
        chip("b", 100, 40),
        chip("c", 100, 30),
        chip("d", 50, 10)
    ]);
    let (_d, p) = project_with(json!([wrapping(
        "row",
        json!({ "width": 236 }),
        json!({ "padding": 8 }),
        chips
    )]));
    let r_ = rects(&p);
    // 220 wide inside: two chips and a gap are 210. The gap is also between lines.
    assert_eq!(r_["a"], r(8.0, 8.0, 100.0, 20.0));
    assert_eq!(r_["b"], r(118.0, 8.0, 100.0, 40.0));
    assert_eq!(r_["c"], r(8.0, 58.0, 100.0, 30.0));
    assert_eq!(r_["d"], r(118.0, 58.0, 50.0, 10.0));
    // 8 + 40 + 10 + 30 + 8 tall.
    assert_eq!(r_["f"], r(0.0, 0.0, 236.0, 96.0));
}

#[test]
fn children_that_fit_exactly_stay_on_one_line() {
    // Hugging, 0.1 + 0.2 style sums must not push the last one down.
    let (_d, p) = project_with(json!([wrapping(
        "row",
        json!({}),
        json!({ "gap": 0.1, "padding": 0.7 }),
        json!([
            chip("a", 33.3, 20),
            chip("b", 33.3, 20),
            chip("c", 33.3, 20)
        ])
    )]));
    let r_ = rects(&p);
    assert_eq!((r_["a"].y, r_["c"].y), (0.7, 0.7));
}

#[test]
fn align_and_justify_work_on_each_line() {
    let chips = json!([chip("a", 60, 20), chip("b", 60, 40), chip("c", 60, 20)]);
    let at = |layout: Value| {
        let (_d, p) = project_with(json!([wrapping(
            "row",
            json!({ "width": 150 }),
            layout,
            chips.clone()
        )]));
        let r_ = rects(&p);
        ["a", "b", "c"].map(|id| (r_[id].x, r_[id].y))
    };
    assert_eq!(
        at(json!({ "align": "center", "justify": "center" })),
        [(10.0, 10.0), (80.0, 0.0), (45.0, 50.0)]
    );
    assert_eq!(
        at(json!({ "align": "end", "justify": "end" })),
        [(20.0, 20.0), (90.0, 0.0), (90.0, 50.0)]
    );
    // A line with one child has nothing to space.
    assert_eq!(
        at(json!({ "justify": "space-between" })),
        [(0.0, 0.0), (90.0, 0.0), (0.0, 50.0)]
    );
}

/// A taller frame gives its lines equal shares of what is left, and children
/// that stretch take their line, not the frame (CSS `align-content: normal`).
#[test]
fn lines_share_spare_height_and_stretch_fills_the_line() {
    let chips = json!([
        chip("a", 60, 20),
        { "id": "b", "type": "rect", "width": 60, "height": "fill" },
        chip("c", 60, 10)
    ]);
    let (_d, p) = project_with(json!([wrapping(
        "row",
        json!({ "width": 150, "height": 100 }),
        json!({}),
        chips.clone()
    )]));
    let r_ = rects(&p);
    // 100 - 20 - 10 - 10 = 60 spare: lines are 50 and 40.
    assert_eq!(r_["b"], r(70.0, 0.0, 60.0, 50.0));
    assert_eq!(r_["c"], r(0.0, 60.0, 60.0, 10.0));
    // Hugging, the line is as tall as its tallest child.
    let (_d, p) = project_with(json!([wrapping(
        "row",
        json!({ "width": 150 }),
        json!({ "align": "stretch" }),
        chips
    )]));
    let r_ = rects(&p);
    assert_eq!((r_["b"].h, r_["f"].h), (20.0, 40.0));
}

/// With everything on one line, turning wrapping on changes nothing.
#[test]
fn one_line_is_the_same_with_and_without_wrap() {
    for (align, justify) in [
        ("start", "start"),
        ("center", "end"),
        ("end", "center"),
        ("stretch", "space-between"),
    ] {
        for direction in ["row", "column"] {
            let at = |wrap: bool| {
                let (_d, p) = project_with(json!([wrapping(
                    direction,
                    json!({ "width": 300, "height": 200 }),
                    json!({ "wrap": wrap, "align": align, "justify": justify, "padding": 5 }),
                    json!([
                        chip("a", 60, 20),
                        text("t", "Hello"),
                        chip("b", "fill", "fill")
                    ])
                )]));
                rects(&p)
            };
            let (on, off) = (at(true), at(false));
            for id in ["a", "t", "b"] {
                let (a, b) = (on[id], off[id]);
                // A rect that fills has no size of its own to grow from.
                let same = [(a.x, b.x), (a.y, b.y), (a.w, b.w), (a.h, b.h)];
                assert!(
                    same.iter().all(|(a, b)| (a - b).abs() < 0.001),
                    "{id} in a {direction}, {align} {justify}: {a:?} {b:?}"
                );
            }
        }
    }
}

#[test]
fn fill_children_count_at_their_own_size_then_grow() {
    let mut a = text("a", "ten chars!"); // 88 wide
    let mut b = text("b", "five!"); // 44 wide
    let mut c = text("c", "ten chars!");
    for t in [&mut a, &mut b, &mut c] {
        t["width"] = json!("fill");
    }
    let (_d, p) = project_with(json!([wrapping(
        "row",
        json!({ "width": 162 }),
        json!({}),
        json!([a, b, c])
    )]));
    let r_ = rects(&p);
    // 162 - 88 - 10 - 44 = 20 to share on the first line.
    assert_eq!(r_["a"], r(0.0, 0.0, 98.0, 20.0));
    assert_eq!(r_["b"], r(108.0, 0.0, 54.0, 20.0));
    assert_eq!(r_["c"], r(0.0, 30.0, 162.0, 20.0));
}

/// Text too long for a line gets one of its own and breaks there.
#[test]
fn a_child_wider_than_the_frame_gets_its_own_line() {
    let (_d, p) = project_with(json!([wrapping(
        "row",
        json!({ "width": 100 }),
        json!({}),
        json!([
            chip("a", 20, 20),
            text("t", "seventeen letters"),
            chip("b", 20, 20),
            chip("wide", 140, 20)
        ])
    )]));
    let r_ = rects(&p);
    assert_eq!(r_["t"], r(0.0, 30.0, 100.0, 40.0));
    assert_eq!(r_["b"], r(0.0, 80.0, 20.0, 20.0));
    // A fixed size is kept, and overflows as it does without wrapping.
    assert_eq!(r_["wide"], r(0.0, 110.0, 140.0, 20.0));
}

/// A frame that hugs is as wide as one line, up to the room its parent has.
#[test]
fn a_hugging_row_wraps_at_its_parents_width() {
    let chips = json!([chip("a", 80, 20), chip("b", 80, 20), chip("c", 80, 20)]);
    let inside = |width: u32| {
        let (_d, p) = project_with(json!([{
            "id": "col", "type": "frame", "width": width, "layout": { "direction": "column" },
            "children": [wrapping("row", json!({}), json!({}), chips.clone()), chip("after", 10, 10)]
        }]));
        let r_ = rects(&p);
        (r_["f"], r_["after"].y)
    };
    assert_eq!(inside(300), (r(0.0, 0.0, 260.0, 20.0), 20.0));
    assert_eq!(inside(200), (r(0.0, 0.0, 200.0, 50.0), 50.0));
    // Nothing limits a frame outside auto layout, so it stays one line.
    let (_d, p) = project_with(json!([wrapping("row", json!({}), json!({}), chips)]));
    assert_eq!(rects(&p)["f"], r(0.0, 0.0, 260.0, 20.0));
}

#[test]
fn a_column_wraps_at_its_height() {
    let chips = json!([chip("a", 40, 50), chip("b", 60, 50), chip("c", 30, 50)]);
    let (_d, p) = project_with(json!([wrapping(
        "column",
        json!({ "height": 120 }),
        json!({}),
        chips.clone()
    )]));
    let r_ = rects(&p);
    assert_eq!(r_["b"], r(0.0, 60.0, 60.0, 50.0));
    assert_eq!(r_["c"], r(70.0, 0.0, 30.0, 50.0));
    assert_eq!(r_["f"], r(0.0, 0.0, 100.0, 120.0));
    // With no height set there is nothing to run out of.
    let (_d, p) = project_with(json!([wrapping("column", json!({}), json!({}), chips)]));
    assert_eq!(rects(&p)["f"], r(0.0, 0.0, 60.0, 170.0));
}

#[test]
fn absolute_children_stay_out_of_the_lines() {
    let (_d, p) = project_with(json!([wrapping(
        "row",
        json!({ "width": 100 }),
        json!({}),
        json!([
            chip("a", 60, 20),
            { "id": "badge", "type": "rect", "absolute": true, "x": 90, "y": 5, "width": 60, "height": 60 },
            chip("b", 60, 20)
        ])
    )]));
    let r_ = rects(&p);
    assert_eq!(r_["badge"], r(90.0, 5.0, 60.0, 60.0));
    assert_eq!(r_["b"], r(0.0, 30.0, 60.0, 20.0));
    assert_eq!(r_["f"].h, 50.0);
}

#[test]
fn wrap_is_set_like_any_field() {
    let (_d, mut p) = project_with(json!([wrapping(
        "row",
        json!({ "width": 100 }),
        json!({ "wrap": false }),
        json!([chip("a", 60, 20), chip("b", 60, 20)])
    )]));
    assert_eq!(rects(&p)["b"].y, 0.0);
    edit::set_field(&mut p, "s", "f", "layout.wrap", json!(true)).unwrap();
    assert_eq!(rects(&p)["b"].y, 30.0);
    let text = std::fs::read_to_string(p.root.join("screens/s.json")).unwrap();
    assert!(
        text.contains("\"direction\": \"row\",\n        \"wrap\": true,\n        \"gap\": 10"),
        "{text}"
    );
    assert!(edit::set_field(&mut p, "s", "f", "layout.wrap", json!("yes")).is_err());
}

fn spacing(project: &Project, id: &str) -> Option<Spacing> {
    let (screen, _) = resolve_screen(project, "s").unwrap();
    let node = screen.walk().into_iter().find(|(n, _)| n.id == id);
    node.unwrap().0.spacing.clone()
}

fn boxes(n: usize) -> Vec<Value> {
    let one = |i| json!({ "id": format!("b{i}"), "type": "rect", "width": 40, "height": 20 });
    (0..n).map(one).collect()
}

#[test]
fn spacing_says_where_the_gaps_are() {
    let mut children = boxes(3);
    children
        .push(json!({ "id": "pin", "type": "rect", "absolute": true, "width": 5, "height": 5 }));
    let (_d, p) = project_with(json!([
        { "id": "row", "type": "frame", "x": 10, "y": 20, "height": 100, "children": children,
          "layout": { "direction": "row", "gap": "{space.md}", "padding": { "top": 4, "left": 8 } } },
        { "id": "plain", "type": "frame", "width": 10, "height": 10 }
    ]));
    let s = spacing(&p, "row").unwrap();
    assert_eq!(s.gap, 16.0);
    let pad = s.padding;
    assert_eq!(
        (pad.top, pad.right, pad.bottom, pad.left),
        (4.0, 0.0, 0.0, 8.0)
    );
    // As tall as the space inside the padding. Absolute layers have no gap.
    let rects: Vec<Rect> = s.gaps.iter().map(|g| g.rect).collect();
    assert_eq!(
        rects,
        [r(58.0, 24.0, 16.0, 96.0), r(114.0, 24.0, 16.0, 96.0)]
    );
    assert!(s.gaps.iter().all(|g| g.horizontal));
    assert_eq!(spacing(&p, "plain"), None);
}

#[test]
fn spacing_between_wrapped_lines() {
    let (_d, p) = project_with(json!([
        { "id": "row", "type": "frame", "width": 100, "children": boxes(3),
          "layout": { "direction": "row", "wrap": true, "gap": 10 } }
    ]));
    let gaps = spacing(&p, "row").unwrap().gaps;
    assert_eq!(gaps.len(), 2);
    assert_eq!(gaps[0].rect, r(40.0, 0.0, 10.0, 20.0));
    // Between the lines, the gap is a height.
    assert_eq!(gaps[1].rect, r(0.0, 20.0, 100.0, 10.0));
    assert!(gaps[0].horizontal && !gaps[1].horizontal);
}

#[test]
fn space_between_gaps_only_count_when_gap_sizes_them() {
    let between = |height: Value| {
        let (_d, p) = project_with(json!([
            { "id": "col", "type": "frame", "height": height, "children": boxes(2),
              "layout": { "direction": "column", "gap": 10, "justify": "space-between" } }
        ]));
        spacing(&p, "col").unwrap().gaps.len()
    };
    assert_eq!(between(json!(200)), 0);
    assert_eq!(between(json!("hug")), 1);
}

/// Estimated widths are too rough to say whether text fits.
#[test]
fn the_estimate_measurer_never_warns_about_text_that_does_not_fit() {
    let (_d, p) = project_with(json!([{
        "id": "box", "type": "frame", "width": 20, "height": 20,
        "children": [
            text("wide", "Far too wide for its frame"),
            { "id": "word", "type": "text", "text": "Unbreakable", "width": 20, "height": 20 }
        ]
    }, { "id": "below", "type": "text", "text": "Below", "y": 900 }]));
    let found = validate_screen(&p, "s");
    assert!(
        !found
            .iter()
            .any(|d| d.code.starts_with("text-") || d.code == "screen-overflow"),
        "{found:#?}"
    );
}

/// A box of a fixed size.
fn block(id: &str, w: f64) -> Value {
    json!({ "id": id, "type": "rect", "width": w, "height": 20 })
}

/// Where everything is right to left, and the space in the first layer.
fn mirrored(p: &Project) -> (std::collections::HashMap<String, Rect>, Spacing) {
    let at = resolve_screen_locale(
        p,
        "s",
        None,
        &Modes::new(),
        Some("ar-XB"),
        &EstimateMeasurer,
    );
    let (screen, _) = at.unwrap();
    let spacing = screen.children[0].spacing.clone().unwrap();
    let nodes = screen.walk().into_iter();
    (
        nodes.map(|(n, _)| (n.id.clone(), n.rect)).collect(),
        spacing,
    )
}

#[test]
fn right_to_left_mirrors_a_row() {
    let (_d, p) = project_with(json!([{
        "id": "row", "type": "frame", "x": 10, "y": 0, "width": 200, "height": 40,
        "layout": { "direction": "row", "gap": 8, "padding": { "left": 32, "right": 4 } },
        "children": [
            block("a", 30.0), block("b", 50.0),
            { "id": "badge", "type": "rect", "absolute": true, "x": 5, "y": 6, "width": 10, "height": 10 }
        ]
    }]));
    let (at, spacing) = mirrored(&p);
    // The frame itself, and what is outside its flow, stay.
    assert_eq!(at["row"], r(10.0, 0.0, 200.0, 40.0));
    assert_eq!(at["badge"], r(15.0, 6.0, 10.0, 10.0));
    // The first layer is 32 in from the right edge, at 210.
    assert_eq!(at["a"], r(148.0, 0.0, 30.0, 20.0));
    assert_eq!(at["b"], r(90.0, 0.0, 50.0, 20.0));
    assert!(spacing.right_to_left);
    assert_eq!((spacing.padding.left, spacing.padding.right), (32.0, 4.0));
    assert_eq!(spacing.gaps[0].rect, r(140.0, 0.0, 8.0, 40.0));
    // The source is as it was.
    assert_eq!(rects(&p)["a"], r(42.0, 0.0, 30.0, 20.0));
}

#[test]
fn right_to_left_mirrors_alignment_wrapping_and_overflow() {
    let column = |align: &str| {
        let (_d, p) = project_with(json!([{
            "id": "col", "type": "frame", "width": 100, "height": 60,
            "layout": { "direction": "column", "align": align }, "children": [block("a", 30.0)]
        }]));
        mirrored(&p).0["a"].x
    };
    assert_eq!(
        [column("start"), column("center"), column("end")],
        [70.0, 35.0, 0.0]
    );

    let row = |wrap: bool| {
        let (_d, p) = project_with(json!([{
            "id": "row", "type": "frame", "width": 100, "height": 40,
            "layout": { "direction": "row", "wrap": wrap },
            "children": [block("a", 60.0), block("b", 60.0)]
        }]));
        let at = mirrored(&p).0;
        (at["a"], at["b"])
    };
    // Each line starts at the right, and what doesn't fit goes past the left.
    assert_eq!(
        row(true),
        (r(40.0, 0.0, 60.0, 20.0), r(40.0, 20.0, 60.0, 20.0))
    );
    assert_eq!(
        row(false),
        (r(40.0, 0.0, 60.0, 20.0), r(-20.0, 0.0, 60.0, 20.0))
    );
}

#[test]
fn larger_text_reflows_and_fixed_sizes_stay() {
    let label = |id: &str| {
        let mut t = text(id, "0123456789");
        t["style"] = json!({ "lineHeight": 1.5 });
        t
    };
    let (_d, p) = project_with(json!([{
        "id": "col", "type": "frame", "width": 100,
        "layout": { "direction": "column" },
        "children": [
            { "id": "wraps", "type": "text", "text": "0123456789", "width": "fill" },
            { "id": "box", "type": "rect", "width": 100, "height": 30 },
            { "id": "fixed", "type": "frame", "width": 60, "height": 20, "children": [label("inside")] }
        ]
    }]));
    let at = |scale: f64| {
        let (screen, _) =
            resolve_screen_scaled(&p, "s", None, &Modes::new(), None, scale, &EstimateMeasurer)
                .unwrap();
        let nodes = screen.walk().into_iter();
        let rects: std::collections::HashMap<String, Rect> =
            nodes.map(|(n, _)| (n.id.clone(), n.rect)).collect();
        (screen, rects)
    };
    // 88 wide on one line of 20; at 200%, 176 wide on two lines of 40.
    let (screen, normal) = at(1.0);
    assert_eq!(normal["wraps"], r(0.0, 0.0, 100.0, 20.0));
    assert_eq!(normal["box"].y, 20.0);
    let json = serde_json::to_value(&screen).unwrap();
    assert!(json.get("textScale").is_none());

    let (screen, large) = at(2.0);
    assert_eq!(large["wraps"], r(0.0, 0.0, 100.0, 80.0));
    assert_eq!(large["box"], r(0.0, 80.0, 100.0, 30.0));
    assert_eq!(large["fixed"], r(0.0, 110.0, 60.0, 20.0));
    // The line height, a multiple of the font size, grows with it.
    assert_eq!(large["inside"].h, 2.0 * normal["inside"].h);
    assert_eq!(large["inside"].h, 48.0);
    assert_eq!((screen.width, screen.height), (400.0, 800.0));
    assert_eq!(serde_json::to_value(&screen).unwrap()["textScale"], 2.0);
}

#[test]
fn larger_text_does_not_hide_accessibility_issues() {
    // 3.5:1, enough for large text only, and too small.
    let mut t = text("t", "Hello");
    t["style"] = json!({ "color": "#888888", "fontSize": 10 });
    let (_d, p) = project_with(json!([t]));
    let codes = |scale: f64| -> Vec<String> {
        let (screen, _) =
            resolve_screen_scaled(&p, "s", None, &Modes::new(), None, scale, &EstimateMeasurer)
                .unwrap();
        let found = check_screen_in(&p, &screen);
        found.into_iter().map(|d| d.message).collect()
    };
    assert!(codes(1.0).iter().any(|m| m.contains("contrast")));
    assert!(codes(1.0).iter().any(|m| m.contains("text is 10pt")));
    assert_eq!(codes(3.0), codes(1.0));

    // The smallest size allowed is still that size after any scale.
    let mut t = text("t", "Hello");
    t["style"] = json!({ "color": "#000000", "fontSize": 12 });
    let (_d, p) = project_with(json!([t]));
    for percent in 50..=400 {
        let scale = f64::from(percent) / 100.0;
        let (screen, _) =
            resolve_screen_scaled(&p, "s", None, &Modes::new(), None, scale, &EstimateMeasurer)
                .unwrap();
        let found = check_screen_in(&p, &screen);
        assert!(
            found.iter().all(|d| d.code != "a11y-font-size"),
            "{percent}%: {found:?}"
        );
    }
}

#[test]
fn text_scales_are_whole_percents_in_range() {
    assert_eq!(text_scale(2.0), Ok(2.0));
    assert_eq!(text_scale(1.3529), Ok(1.35));
    for bad in [0.0, 0.49, 4.1, -2.0, f64::NAN, f64::INFINITY] {
        assert!(text_scale(bad).is_err(), "{bad}");
    }
}
