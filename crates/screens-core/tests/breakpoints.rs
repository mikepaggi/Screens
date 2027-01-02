//! Breakpoints from the design system, per-screen overrides and their checks.

use screens_core::Project;
use screens_core::a11y::accessibility_tree;
use screens_core::breakpoints::{screen_at, system_breakpoints};
use screens_core::edit;
use screens_core::model::{Area, NodeType, Severity};
use screens_core::resolve::{EstimateMeasurer, ResolvedNode, ResolvedScreen, resolve_screen_at};
use screens_core::validate::validate_screen;
use serde_json::{Value, json};
use std::path::Path;

/// A project with `sm`, `md` and `lg` breakpoint tokens and one screen.
fn project(screen: Value) -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let write = |rel: &str, v: Value| {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, v.to_string()).unwrap();
    };
    write(
        "screens.json",
        json!({ "format": "screens/0", "name": "T" }),
    );
    write(
        "tokens/base.tokens.json",
        json!({
            "breakpoint": {
                "$type": "dimension",
                "lg": { "$value": { "value": 64, "unit": "rem" } },
                "md": { "$value": { "value": 768, "unit": "px" }, "$description": "Tablet" },
                "sm": { "$value": 600 }
            },
            "color": { "$type": "color", "ink": { "$value": "#111111" }, "paper": { "$value": "#ffffff" }, "faint": { "$value": "#eeeeee" } }
        }),
    );
    write("screens/s.json", screen);
    let p = Project::open(root).unwrap();
    (dir, p)
}

fn screen(breakpoints: Value) -> Value {
    json!({
        "format": "screens/0", "id": "s", "name": "S", "width": 390, "height": 800, "fill": "{color.paper}",
        "children": [
            { "id": "title", "type": "text", "text": "Hello", "x": 16, "y": 16, "style": { "color": "{color.ink}", "fontSize": 20 }, "a11y": { "role": "heading", "level": 1 } },
            { "id": "row", "type": "frame", "x": 16, "y": 100, "width": 358, "layout": { "direction": "column", "gap": 8 }, "children": [
                { "id": "a", "type": "rect", "width": "fill", "height": 50 },
                { "id": "b", "type": "rect", "width": "fill", "height": 50 }
            ] },
            { "id": "aside", "type": "rect", "x": 0, "y": 0, "width": 10, "height": 10, "visible": false }
        ],
        "breakpoints": breakpoints
    })
}

fn find<'a>(s: &'a ResolvedScreen, id: &str) -> Option<&'a ResolvedNode> {
    s.walk().into_iter().map(|(n, _)| n).find(|n| n.id == id)
}

fn at(p: &Project, bp: Option<&str>) -> ResolvedScreen {
    resolve_screen_at(p, "s", bp, &EstimateMeasurer).unwrap().0
}

#[test]
fn reads_breakpoints_from_tokens_in_width_order() {
    let (_d, p) = project(screen(json!({})));
    let (bps, diags) = system_breakpoints(&p);
    assert!(diags.is_empty(), "{diags:?}");
    let names: Vec<(&str, f64)> = bps.iter().map(|b| (b.name.as_str(), b.min_width)).collect();
    assert_eq!(names, [("sm", 600.0), ("md", 768.0), ("lg", 1024.0)]);
    assert_eq!(bps[1].description.as_deref(), Some("Tablet"));
}

#[test]
fn overrides_cascade_mobile_first() {
    let (_d, p) = project(screen(json!({
        "md": { "overrides": {
            "row": { "width": 700, "layout": { "direction": "row" } },
            "aside": { "visible": true }
        } },
        "lg": { "width": 1200, "height": 900, "overrides": { "title": { "text": "Welcome" } } }
    })));

    // Base: column, aside hidden.
    let base = at(&p, None);
    assert_eq!((base.width, base.breakpoint.as_deref()), (390.0, None));
    assert!(find(&base, "aside").is_none());
    let (a, b) = (
        find(&base, "a").unwrap().rect,
        find(&base, "b").unwrap().rect,
    );
    assert_eq!(a.x, b.x);

    // md: frame defaults to the breakpoint width; layout turns into a row.
    let md = at(&p, Some("md"));
    assert_eq!((md.width, md.height), (768.0, 800.0));
    let (a, b) = (find(&md, "a").unwrap().rect, find(&md, "b").unwrap().rect);
    assert_eq!(a.y, b.y);
    assert_eq!(
        a.w, 346.0,
        "fill children share the 700pt row minus the gap"
    );
    assert!(find(&md, "aside").is_some());
    // The nested merge keeps the gap from the base layout.
    assert_eq!(b.x - (a.x + a.w), 8.0);

    // lg inherits md and adds its own change.
    let lg = at(&p, Some("lg"));
    assert_eq!((lg.width, lg.height), (1200.0, 900.0));
    assert_eq!(
        find(&lg, "title").unwrap().text.as_ref().unwrap().content,
        "Welcome"
    );
    assert_eq!(
        find(&lg, "a").unwrap().rect.y,
        find(&lg, "b").unwrap().rect.y
    );

    // md does not see lg's change.
    assert_eq!(
        find(&md, "title").unwrap().text.as_ref().unwrap().content,
        "Hello"
    );

    let (doc, _) = screen_at(&p, "s", Some("lg")).unwrap();
    assert_eq!(doc.applied, ["md", "lg"]);
}

#[test]
fn unknown_breakpoints_and_nodes_are_errors() {
    let (_d, p) = project(screen(json!({
        "xl": {},
        "md": { "overrides": { "ghost": { "x": 1 }, "title": { "id": "renamed" } } }
    })));
    let diags = validate_screen(&p, "s");
    let has = |code: &str, bp: &str| {
        diags.iter().any(|d| {
            d.code == code && d.breakpoint.as_deref() == Some(bp) && d.severity == Severity::Error
        })
    };
    assert!(has("unknown-breakpoint", "xl"), "{diags:#?}");
    assert!(has("breakpoint-node", "md"), "{diags:#?}");
    assert!(has("breakpoint-field", "md"), "{diags:#?}");
    assert!(resolve_screen_at(&p, "s", Some("xl"), &EstimateMeasurer).is_err());
    assert!(resolve_screen_at(&p, "s", Some("sm"), &EstimateMeasurer).is_err());
}

#[test]
fn accessibility_is_checked_at_every_breakpoint() {
    let (_d, p) = project(screen(json!({
        "lg": { "overrides": { "title": { "style": { "color": "{color.faint}" } } } }
    })));
    let diags = validate_screen(&p, "s");
    let contrast: Vec<_> = diags.iter().filter(|d| d.code == "a11y-contrast").collect();
    assert_eq!(contrast.len(), 1, "{diags:#?}");
    assert_eq!(contrast[0].breakpoint.as_deref(), Some("lg"));
    assert!(contrast[0].to_string().contains("@lg"));
}

#[test]
fn base_wider_than_a_breakpoint_warns() {
    let mut s = screen(json!({ "sm": {}, "lg": { "width": 900 } }));
    s["width"] = json!(700);
    let (_d, p) = project(s);
    let diags = validate_screen(&p, "s");
    let warned = |code: &str, bp: &str| {
        diags
            .iter()
            .any(|d| d.code == code && d.breakpoint.as_deref() == Some(bp))
    };
    assert!(warned("breakpoint-base", "sm"), "{diags:#?}");
    assert!(warned("breakpoint-width", "lg"), "{diags:#?}");
}

#[test]
fn edits_at_a_breakpoint_write_overrides() {
    let (_d, mut p) = project(screen(json!({})));
    let root = p.root.clone();

    // Setting a field adds the breakpoint and stores only the change.
    edit::set_field_at(
        &mut p,
        "s",
        "row",
        "layout.direction",
        json!("row"),
        Some("md"),
    )
    .unwrap();
    let doc = &p.screens["s"].doc;
    assert_eq!(
        doc.children[1].layout.as_ref().unwrap().direction,
        screens_core::Direction::Column
    );
    assert_eq!(
        doc.breakpoints["md"].overrides["row"],
        json!({ "layout": { "direction": "row" } })
            .as_object()
            .unwrap()
            .clone()
    );

    // Moving at a breakpoint starts from where the node is there.
    edit::set_field_at(&mut p, "s", "title", "x", json!(100), Some("md")).unwrap();
    edit::move_node_at(&mut p, "s", "title", 5.0, 0.0, Some("lg")).unwrap();
    assert_eq!(
        p.screens["s"].doc.breakpoints["lg"].overrides["title"]["x"],
        json!(105.0)
    );
    assert!(matches!(
        edit::move_node_at(&mut p, "s", "a", 1.0, 0.0, Some("md")),
        Err(edit::EditError::InLayout(_))
    ));

    // So does resizing, which leaves a side that isn't given alone.
    edit::resize_node_at(&mut p, "s", "a", None, Some(30.0), Some("lg")).unwrap();
    assert_eq!(
        p.screens["s"].doc.breakpoints["lg"].overrides["a"],
        *json!({ "height": 30.0 }).as_object().unwrap()
    );
    for (width, height) in [
        (Some(10.0), Some(0.0)),
        (Some(f64::NAN), None),
        (None, None),
    ] {
        edit::resize_node_at(&mut p, "s", "a", width, height, Some("lg")).unwrap_err();
    }

    // Null removes the override, and empty overrides are dropped.
    edit::set_field_at(&mut p, "s", "title", "x", json!(null), Some("md")).unwrap();
    assert!(
        !p.screens["s"].doc.breakpoints["md"]
            .overrides
            .contains_key("title")
    );

    // Removing at a breakpoint hides; adding at one shows only from there up.
    edit::remove_node_at(&mut p, "s", "b", Some("lg")).unwrap();
    let node =
        serde_json::from_value(json!({ "id": "promo", "type": "rect", "width": 20, "height": 20 }))
            .unwrap();
    edit::insert_node_at(&mut p, "s", None, None, node, Some("md")).unwrap();
    assert!(find(&at(&p, Some("lg")), "b").is_none());
    assert!(find(&at(&p, Some("md")), "b").is_some());
    assert!(find(&at(&p, None), "promo").is_none());
    assert!(find(&at(&p, Some("md")), "promo").is_some());
    assert!(find(&at(&p, Some("lg")), "promo").is_some());

    // Invalid values and unknown breakpoints are refused.
    assert!(edit::set_field_at(&mut p, "s", "title", "opacity", json!("x"), Some("md")).is_err());
    assert!(edit::set_field_at(&mut p, "s", "title", "type", json!("rect"), Some("md")).is_err());
    assert!(edit::set_field_at(&mut p, "s", "title", "x", json!(1), Some("xl")).is_err());

    // Frame sizes, and removing a breakpoint.
    edit::add_breakpoint(&mut p, "s", "lg", Some(1440.0), None).unwrap();
    assert_eq!(at(&p, Some("lg")).width, 1440.0);
    edit::remove_breakpoint(&mut p, "s", "lg").unwrap();
    assert!(edit::remove_breakpoint(&mut p, "s", "lg").is_err());

    // Everything was saved in canonical form.
    let reopened = Project::open(&root).unwrap();
    assert_eq!(
        reopened.screens["s"]
            .doc
            .breakpoints
            .keys()
            .collect::<Vec<_>>(),
        ["md"]
    );
    let text = std::fs::read_to_string(Path::new(&root).join("screens/s.json")).unwrap();
    assert_eq!(
        text,
        screens_core::project::to_canonical_json(&reopened.screens["s"].doc)
    );
    assert_eq!(
        reopened.screens["s"].doc.children.last().unwrap().kind,
        NodeType::Rect
    );
}

#[test]
fn custom_token_group() {
    let (_d, mut p) = project(screen(json!({})));
    p.manifest.breakpoints = Some("{color}".into());
    let (bps, diags) = system_breakpoints(&p);
    assert!(bps.is_empty());
    assert_eq!(diags.len(), 3, "colors are not dimensions: {diags:?}");
}

#[test]
fn systems_without_breakpoints_get_defaults() {
    let (_d, mut p) = project(screen(json!({})));
    std::sync::Arc::make_mut(&mut p.tokens)
        .tokens
        .retain(|path, _| !path.starts_with("breakpoint."));
    let (bps, diags) = system_breakpoints(&p);
    assert!(diags.is_empty());
    let names: Vec<(&str, f64, bool)> = bps
        .iter()
        .map(|b| (b.name.as_str(), b.min_width, b.default))
        .collect();
    assert_eq!(
        names,
        [
            ("sm", 640.0, true),
            ("md", 768.0, true),
            ("lg", 1024.0, true),
            ("xl", 1280.0, true)
        ]
    );
    edit::add_breakpoint(&mut p, "s", "xl", None, None).unwrap();
    assert_eq!(at(&p, Some("xl")).width, 1280.0);
}

// MARK: Wrapping and child order

/// A column of `a`, `b`, `c` and `d` under a title, with md and lg to change it.
fn list(breakpoints: Value) -> Value {
    let item = |id: &str| json!({ "id": id, "type": "text", "text": id.to_uppercase(), "style": { "color": "{color.ink}" } });
    json!({
        "format": "screens/0", "id": "s", "name": "S", "width": 390, "height": 800, "fill": "{color.paper}",
        "children": [
            { "id": "title", "type": "text", "text": "Hello", "style": { "color": "{color.ink}" }, "a11y": { "role": "heading", "level": 1 } },
            { "id": "list", "type": "frame", "y": 100, "layout": { "direction": "column" },
              "children": [item("a"), item("b"), item("c"), item("d")] }
        ],
        "breakpoints": breakpoints
    })
}

/// The ids of a frame's children as drawn (`""` for the top level), joined.
fn order(p: &Project, parent: &str, bp: Option<&str>) -> String {
    let s = at(p, bp);
    let children = match parent {
        "" => &s.children,
        id => &find(&s, id).unwrap().children,
    };
    let ids: Vec<&str> = children.iter().map(|n| n.id.as_str()).collect();
    ids.join(" ")
}

fn stored(p: &Project, bp: &str) -> Value {
    serde_json::to_value(&p.screens["s"].doc.breakpoints[bp]).unwrap()
}

fn node(id: &str) -> screens_core::model::Node {
    serde_json::from_value(
        json!({ "id": id, "type": "text", "text": id, "style": { "color": "{color.ink}" } }),
    )
    .unwrap()
}

#[test]
fn wrap_changes_per_breakpoint() {
    let mut s = screen(json!({
        "md": { "overrides": { "row": { "layout": { "wrap": false } } } }
    }));
    s["children"][1]["layout"] = json!({ "direction": "row", "wrap": true });
    for i in 0..2 {
        s["children"][1]["children"][i]["width"] = json!(200);
    }
    let (_d, mut p) = project(s);
    let y = |p: &Project, bp| find(&at(p, bp), "b").unwrap().rect.y;
    assert_eq!((y(&p, None), y(&p, Some("md"))), (150.0, 100.0));
    edit::set_field_at(&mut p, "s", "row", "layout.wrap", Value::Null, Some("md")).unwrap();
    assert_eq!(y(&p, Some("md")), 150.0);
    assert!(stored(&p, "md").get("overrides").is_none());
}

#[test]
fn child_order_cascades_and_leaves_narrower_layouts_alone() {
    let (_d, p) = project(list(json!({
        "md": { "childOrder": ["list", "title"], "overrides": { "list": { "childOrder": ["c", "a", "b", "d"] } } },
        "lg": {}
    })));
    assert!(
        validate_screen(&p, "s")
            .iter()
            .all(|d| d.code != "breakpoint-order")
    );
    assert_eq!(order(&p, "list", None), "a b c d");
    assert_eq!(order(&p, "", None), "title list");
    for bp in ["md", "lg"] {
        assert_eq!(order(&p, "list", Some(bp)), "c a b d");
        assert_eq!(order(&p, "", Some(bp)), "list title");
    }
    // It is the auto layout and reading order too.
    let md = at(&p, Some("md"));
    assert!(find(&md, "c").unwrap().rect.y < find(&md, "a").unwrap().rect.y);
    let read: Vec<String> = accessibility_tree(&md)
        .into_iter()
        .map(|e| e.node)
        .collect();
    assert_eq!(read, ["c", "a", "b", "d", "title"]);
    // The stored document is untouched.
    let (shown, _) = screen_at(&p, "s", Some("md")).unwrap();
    assert_eq!(shown.screen.children[0].id, "list");
    assert_eq!(p.screens["s"].doc.children[0].id, "title");
}

#[test]
fn reordering_at_a_breakpoint_stores_only_what_differs() {
    let (_d, mut p) = project(list(json!({ "md": {}, "lg": {} })));
    let mv = |p: &mut Project, id: &str, to: Option<usize>, bp| {
        edit::reorder_node_at(p, "s", id, to, bp).unwrap();
    };
    mv(&mut p, "c", Some(0), Some("md"));
    assert_eq!(
        stored(&p, "md"),
        json!({ "overrides": { "list": { "childOrder": ["c", "a", "b", "d"] } } })
    );
    assert_eq!(order(&p, "list", None), "a b c d");
    assert_eq!(order(&p, "list", Some("lg")), "c a b d");

    // `index` counts in the order shown there, and wider keeps its own.
    mv(&mut p, "d", Some(1), Some("lg"));
    assert_eq!(order(&p, "list", Some("lg")), "c d a b");
    assert_eq!(order(&p, "list", Some("md")), "c a b d");

    // Moving it back leaves nothing in the file.
    mv(&mut p, "c", Some(2), Some("md"));
    assert_eq!(stored(&p, "md"), json!({}));
    assert_eq!(order(&p, "list", Some("lg")), "c d a b");
    // So does a reset.
    mv(&mut p, "a", None, Some("lg"));
    assert_eq!(stored(&p, "lg"), json!({}));

    // Top-level layers have no frame to hold their order.
    mv(&mut p, "list", Some(0), Some("md"));
    assert_eq!(stored(&p, "md"), json!({ "childOrder": ["list", "title"] }));
    assert_eq!(order(&p, "", Some("md")), "list title");
    mv(&mut p, "list", None, Some("md"));
    assert_eq!(stored(&p, "md"), json!({}));
    assert_eq!(order(&p, "", Some("md")), "title list");

    // In the base it is the base that changes.
    mv(&mut p, "d", Some(0), None);
    assert_eq!(order(&p, "list", None), "d a b c");
    assert_eq!(order(&p, "list", Some("md")), "d a b c");
    assert!(edit::reorder_node_at(&mut p, "s", "a", None, None).is_err());
    assert!(edit::reorder_node_at(&mut p, "s", "a", Some(0), Some("huge")).is_err());

    let before = std::fs::read(p.root.join("screens/s.json")).unwrap();
    let again = Project::open(&p.root).unwrap();
    again
        .save_screen(&again.screens["s"].doc, Area::Production)
        .unwrap();
    assert_eq!(
        before,
        std::fs::read(p.root.join("screens/s.json")).unwrap()
    );
}

#[test]
fn child_order_is_set_like_a_field() {
    let (_d, mut p) = project(list(json!({})));
    let set = |p: &mut Project, node: &str, v: Value, bp: Option<&str>| {
        edit::set_field_at(p, "s", node, "childOrder", v, bp).map_err(|e| e.to_string())
    };
    // Only some of them: the rest keep their place, and all are written.
    set(&mut p, "list", json!(["c", "b"]), Some("md")).unwrap();
    assert_eq!(
        stored(&p, "md")["overrides"]["list"]["childOrder"],
        json!(["a", "c", "b", "d"])
    );
    // Other fields of the same frame still work beside it.
    edit::set_field_at(&mut p, "s", "list", "layout.gap", json!(4), Some("md")).unwrap();
    assert_eq!(order(&p, "list", Some("md")), "a c b d");
    set(&mut p, "list", Value::Null, Some("md")).unwrap();
    assert_eq!(order(&p, "list", Some("md")), "a b c d");

    for (node, value, why) in [
        ("list", json!(["title"]), "not directly in"),
        ("list", json!(["a", "a"]), "twice"),
        ("list", json!("a"), "must be a list"),
        ("title", json!([]), "not a frame"),
    ] {
        let e = set(&mut p, node, value, Some("md")).unwrap_err();
        assert!(e.contains(why), "{e}");
    }
    let e = set(&mut p, "list", json!(["b", "a"]), None).unwrap_err();
    assert!(e.contains("only breakpoints have it"), "{e}");
}

/// A list from before layers came and went still makes sense.
#[test]
fn an_order_that_is_out_of_date() {
    let mut s = list(json!({
        "md": { "overrides": { "list": { "childOrder": ["c", "gone", "a", "b"] } } }
    }));
    // d is at the end in the base, and stays there. New layers follow the
    // sibling they follow in the base.
    let item = |id: &str| json!({ "id": id, "type": "text", "text": id });
    let items = s["children"][1]["children"].as_array_mut().unwrap();
    items.insert(1, item("after-a"));
    items.insert(0, item("first"));
    let (_d, p) = project(s);
    assert_eq!(order(&p, "list", None), "first a after-a b c d");
    assert_eq!(order(&p, "list", Some("md")), "first c a after-a b d");
    let diags = validate_screen(&p, "s");
    let d = diags.iter().find(|d| d.code == "breakpoint-order").unwrap();
    assert_eq!(d.severity, Severity::Warning);
    assert_eq!(
        (d.node.as_deref(), d.breakpoint.as_deref()),
        (Some("list"), Some("md"))
    );
    assert!(d.message.contains("`gone`"), "{}", d.message);
}

#[test]
fn bad_orders_are_errors() {
    let (_d, p) = project(list(json!({
        "md": { "overrides": { "list": { "childOrder": "c" }, "title": { "children": [] } } }
    })));
    let diags = validate_screen(&p, "s");
    let d = diags.iter().find(|d| d.code == "breakpoint-order").unwrap();
    assert_eq!(d.severity, Severity::Error);
    let d = diags.iter().find(|d| d.code == "breakpoint-field").unwrap();
    assert!(d.message.contains("childOrder"), "{}", d.message);
    // Not a field of the base design or of nothing else.
    let mut s = list(json!({}));
    s["children"][1]["childOrder"] = json!(["b", "a"]);
    let (_d, p) = project(s);
    assert!(p.load_diagnostics.iter().any(|d| d.code == "parse"));
}

#[test]
fn layers_added_and_removed_keep_breakpoint_orders() {
    let (_d, mut p) = project(list(json!({
        "md": { "overrides": { "list": { "childOrder": ["d", "c", "b", "a"], "fill": "{color.paper}" }, "c": { "x": 1 } } },
        "lg": { "overrides": { "list": { "childOrder": ["a", "d", "c", "b"] } } }
    })));
    // In the base: breakpoints show it after the same sibling, with no edit.
    let before = stored(&p, "md");
    edit::insert_node(&mut p, "s", Some("list"), Some(2), node("new")).unwrap();
    assert_eq!(order(&p, "list", None), "a b new c d");
    assert_eq!(order(&p, "list", Some("md")), "d c b new a");
    assert_eq!(stored(&p, "md"), before);

    // At a breakpoint: where it was put there, after the same sibling below.
    edit::insert_node_at(&mut p, "s", Some("list"), Some(1), node("wide"), Some("md")).unwrap();
    assert_eq!(order(&p, "list", Some("md")), "d wide c b new a");
    let base: Vec<&str> = p.screens["s"].doc.children[1]
        .children
        .iter()
        .map(|n| n.id.as_str())
        .collect();
    assert_eq!(base, ["a", "b", "new", "c", "d", "wide"]);
    edit::insert_node_at(&mut p, "s", Some("list"), None, node("last"), Some("md")).unwrap();
    assert!(order(&p, "list", Some("md")).ends_with(" a last"));

    // Removing a layer takes it out of every order, with its overrides.
    for id in ["wide", "new", "last", "c"] {
        edit::remove_node(&mut p, "s", id).unwrap();
    }
    assert_eq!(order(&p, "list", Some("md")), "d b a");
    let errors: Vec<_> = validate_screen(&p, "s")
        .into_iter()
        .filter(|d| d.code.starts_with("breakpoint"))
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
    // With d gone too, md's order is b a and lg's a b.
    edit::remove_node(&mut p, "s", "d").unwrap();
    assert_eq!(order(&p, "list", Some("md")), "b a");
    assert_eq!(order(&p, "list", Some("lg")), "a b");
    // Alone, a layer needs no order.
    edit::remove_node(&mut p, "s", "b").unwrap();
    assert_eq!(
        stored(&p, "md")["overrides"]["list"],
        json!({ "fill": "{color.paper}" })
    );
    assert_eq!(stored(&p, "lg"), json!({}));
    // The frame goes with all that changes on it.
    edit::remove_node(&mut p, "s", "list").unwrap();
    assert_eq!(stored(&p, "md"), json!({}));
}

#[test]
fn grouping_keeps_breakpoint_orders() {
    let (_d, mut p) = project(list(json!({
        "md": { "overrides": { "list": { "childOrder": ["c", "d", "b", "a"] } } },
        "lg": { "overrides": { "list": { "childOrder": ["b", "a", "c", "d"] } } }
    })));
    let base = at(&p, None);
    edit::group_nodes(&mut p, "s", &base, &["b".into(), "c".into()], "g", None).unwrap();
    assert_eq!(
        (order(&p, "list", None), order(&p, "g", None)),
        ("a g d".into(), "b c".into())
    );
    let shown = |p: &Project, bp| (order(p, "list", Some(bp)), order(p, "g", Some(bp)));
    assert_eq!(shown(&p, "md"), ("g d a".into(), "c b".into()));
    assert_eq!(shown(&p, "lg"), ("g a d".into(), "b c".into()));
    assert!(
        validate_screen(&p, "s")
            .iter()
            .all(|d| !d.code.starts_with("breakpoint"))
    );

    let base = at(&p, None);
    edit::ungroup_node(&mut p, "s", &base, "g").unwrap();
    assert_eq!(order(&p, "list", None), "a b c d");
    assert_eq!(order(&p, "list", Some("md")), "c b d a");
    assert_eq!(order(&p, "list", Some("lg")), "b c a d");
    assert!(
        validate_screen(&p, "s")
            .iter()
            .all(|d| !d.code.starts_with("breakpoint"))
    );

    // A component's layers have one order.
    let e = edit::create_component(&mut p, "s", "list", "comp", "Comp").unwrap_err();
    assert!(e.to_string().contains("breakpoint"), "{e}");
}

/// `a11y.order` from the base would keep the old reading order.
#[test]
fn a11y_order_that_contradicts_a_reorder_is_reported() {
    let with = |order_at_md: Value| {
        let mut s = list(json!({
            "md": { "overrides": { "list": { "childOrder": ["c", "a", "b", "d"] } } },
            "lg": {}
        }));
        for (i, o) in [(0, 1), (2, 2)] {
            s["children"][1]["children"][i]["a11y"] = json!({ "order": o });
        }
        if !order_at_md.is_null() {
            s["breakpoints"]["md"]["overrides"]["c"] = json!({ "a11y": { "order": order_at_md } });
        }
        let (_d, p) = project(s);
        validate_screen(&p, "s")
            .into_iter()
            .filter(|d| d.code == "a11y-reading-order")
            .collect::<Vec<_>>()
    };
    let diags = with(Value::Null);
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert_eq!(diags[0].severity, Severity::Warning);
    assert_eq!(
        (diags[0].node.as_deref(), diags[0].breakpoint.as_deref()),
        (Some("list"), Some("md"))
    );
    // Set at the breakpoint, it is meant, whichever way it reads.
    assert!(with(json!(0)).is_empty());
    assert!(with(json!(5)).is_empty());
}

#[test]
fn one_padding_side_changes_on_its_own() {
    let (_dir, mut p) = project(screen(json!({})));
    let mut set = |field: &str, value: Value, bp: Option<&str>| {
        edit::set_field_at(&mut p, "s", "row", field, value, bp).unwrap();
        let stored = |bp| {
            let (at, _) = screen_at(&p, "s", bp).unwrap();
            serde_json::to_value(&at.screen.children[1].layout).unwrap()["padding"].clone()
        };
        (stored(None), bp.map(|b| stored(Some(b))))
    };
    set("layout.padding", json!(8), None);
    // The base design has one value: at a breakpoint the other sides keep it.
    let (base, md) = set("layout.padding.top", json!(16), Some("md"));
    assert_eq!(base, json!(8.0));
    let four = json!({ "top": 16.0, "right": 8.0, "bottom": 8.0, "left": 8.0 });
    assert_eq!(md, Some(four));
    let (_, md) = set("layout.padding.left", json!(4), Some("md"));
    let four = json!({ "top": 16.0, "right": 8.0, "bottom": 8.0, "left": 4.0 });
    assert_eq!(md, Some(four));
    // The same in the base design, where a side can also be left out.
    let (base, _) = set("layout.padding.left", json!(2), None);
    let four = json!({ "top": 8.0, "right": 8.0, "bottom": 8.0, "left": 2.0 });
    assert_eq!(base, four);
    set("layout.padding", json!(8), None);
    let (base, _) = set("layout.padding.top", Value::Null, None);
    assert_eq!(base, json!({ "right": 8.0, "bottom": 8.0, "left": 8.0 }));
}

#[test]
fn padding_sides_are_stored_in_the_formats_order() {
    let (_dir, mut p) = project(screen(json!({})));
    let mixed: Value =
        serde_json::from_str(r#"{ "left": 1, "bottom": 2, "top": 3, "right": 4 }"#).unwrap();
    edit::set_field_at(&mut p, "s", "row", "layout.padding", mixed, Some("md")).unwrap();
    let stored = &p.screen("s").unwrap().doc.breakpoints["md"].overrides["row"]["layout"];
    let sides: Vec<&String> = stored["padding"].as_object().unwrap().keys().collect();
    assert_eq!(sides, ["top", "right", "bottom", "left"]);
}

#[test]
fn moving_into_a_frame_lets_its_layout_place_the_layer() {
    let (_d, mut p) = project(screen(json!({
        "md": { "overrides": { "title": { "x": 40, "visible": false } } }
    })));
    let base = at(&p, None);
    edit::move_into(
        &mut p,
        "s",
        &base,
        "title",
        Some("row"),
        None,
        Some(1),
        None,
    )
    .unwrap();
    assert_eq!(order(&p, "row", None), "a title b");
    assert_eq!(order(&p, "", None), "row");
    let title = &p.screens["s"].doc.children[0].children[1];
    assert_eq!((title.x.as_ref(), title.y.as_ref()), (None, None));
    // The x was measured from the top of the screen; the rest still holds.
    assert_eq!(
        stored(&p, "md")["overrides"]["title"],
        json!({ "visible": false })
    );
    assert!(
        validate_screen(&p, "s")
            .iter()
            .all(|d| d.severity != Severity::Error)
    );
}

#[test]
fn moving_out_of_auto_layout_keeps_where_and_how_big_the_layer_is() {
    let (_d, mut p) = project(screen(json!({})));
    let base = at(&p, None);
    let drawn = find(&base, "a").unwrap().rect;
    edit::move_into(&mut p, "s", &base, "a", None, None, None, None).unwrap();
    assert_eq!(order(&p, "", None), "title row a");
    let after = at(&p, None);
    let rect = find(&after, "a").unwrap().rect;
    assert_eq!(
        (rect.x, rect.y, rect.w, rect.h),
        (drawn.x, drawn.y, drawn.w, drawn.h)
    );
    let a = serde_json::to_value(&p.screens["s"].doc.children[3]).unwrap();
    assert_eq!(
        (a["width"].clone(), a["height"].clone()),
        (json!(358.0), json!(50.0))
    );
    // `fill` outside auto layout would have been a warning.
    assert!(validate_screen(&p, "s").iter().all(|d| d.code != "layout"));
}

#[test]
fn moving_into_a_frame_keeps_the_tree_whole() {
    let (_d, mut p) = project(screen(json!({})));
    let inner: screens_core::model::Node = serde_json::from_value(
        json!({ "id": "inner", "type": "frame", "width": 10, "height": 10 }),
    )
    .unwrap();
    edit::insert_node(&mut p, "s", Some("row"), None, inner).unwrap();
    let base = at(&p, None);
    for (node, parent, why) in [
        ("row", "row", "itself"),
        ("row", "inner", "inside `row`"),
        ("title", "a", "not a frame"),
    ] {
        let e =
            edit::move_into(&mut p, "s", &base, node, Some(parent), None, None, None).unwrap_err();
        assert!(e.to_string().contains(why), "{node} into {parent}: {e}");
    }
    let e =
        edit::move_into(&mut p, "s", &base, "title", Some("nope"), None, None, None).unwrap_err();
    assert!(matches!(e, edit::EditError::NoNode(_)), "{e}");
    // Within its own frame, it is a reorder.
    edit::move_into(&mut p, "s", &base, "b", Some("row"), None, Some(0), None).unwrap();
    assert_eq!(order(&p, "row", None), "b a inner");
}

#[test]
fn moving_a_layer_out_takes_it_from_breakpoint_orders() {
    let (_d, mut p) = project(list(json!({
        "md": { "overrides": { "list": { "childOrder": ["c", "d", "b", "a"] } } },
        "lg": { "overrides": { "list": { "childOrder": ["a", "b", "c", "d"] } } }
    })));
    let base = at(&p, None);
    edit::move_into(&mut p, "s", &base, "b", None, None, Some(1), None).unwrap();
    assert_eq!(order(&p, "", None), "title b list");
    assert_eq!(order(&p, "list", Some("md")), "c d a");
    assert_eq!(
        stored(&p, "md")["overrides"]["list"]["childOrder"],
        json!(["c", "d", "a"])
    );
    assert_eq!(order(&p, "list", Some("lg")), "a c d");
    assert!(
        validate_screen(&p, "s")
            .iter()
            .all(|d| !d.code.starts_with("breakpoint"))
    );
}

#[test]
fn moving_in_at_a_breakpoint_places_the_layer_in_the_order_shown_there() {
    let (_d, mut p) = project(list(json!({
        "md": { "overrides": { "list": { "childOrder": ["d", "c", "b", "a"] } } },
        "lg": {}
    })));
    let base = at(&p, None);
    edit::move_into(
        &mut p,
        "s",
        &base,
        "title",
        Some("list"),
        None,
        Some(1),
        Some("md"),
    )
    .unwrap();
    assert_eq!(order(&p, "list", Some("md")), "d title c b a");
    assert_eq!(order(&p, "list", Some("lg")), "d title c b a");
    // Before the same layer in the base design, where md's order is not used.
    assert_eq!(order(&p, "list", None), "a b title c d");
    // No order is stored where the base one already does.
    let (_d, mut p) = project(list(json!({})));
    let base = at(&p, None);
    edit::move_into(
        &mut p,
        "s",
        &base,
        "title",
        Some("list"),
        None,
        Some(2),
        Some("md"),
    )
    .unwrap();
    assert_eq!(order(&p, "list", None), "a b title c d");
    assert_eq!(
        p.screens["s"]
            .doc
            .breakpoints
            .get("md")
            .map(|e| e.overrides.len())
            .unwrap_or(0),
        0
    );
}

#[test]
fn wrapping_in_auto_layout_keeps_how_layers_look() {
    use screens_core::model::Direction;
    let (_d, mut p) = project(screen(json!({})));
    let before = at(&p, None);
    // A layer that filled its auto layout frame: the stack fills it instead.
    edit::group_nodes(
        &mut p,
        "s",
        &before,
        &["a".into()],
        "g",
        Some(Direction::Row),
    )
    .unwrap();
    // A layer placed freely: the stack takes its place.
    edit::group_nodes(
        &mut p,
        "s",
        &before,
        &["title".into()],
        "h",
        Some(Direction::Column),
    )
    .unwrap();
    let after = at(&p, None);
    for id in ["a", "b", "title"] {
        let (was, now) = (
            find(&before, id).unwrap().rect,
            find(&after, id).unwrap().rect,
        );
        assert_eq!(
            (now.x, now.y, now.w, now.h),
            (was.x, was.y, was.w, was.h),
            "{id}"
        );
    }
    let doc = serde_json::to_value(&p.screens["s"].doc).unwrap();
    let (h, g) = (&doc["children"][0], &doc["children"][1]["children"][0]);
    assert_eq!(
        (g["name"].clone(), g["width"].clone()),
        (json!("Stack"), json!("fill"))
    );
    assert_eq!(g["layout"], json!({ "direction": "row" }));
    assert_eq!(g["children"][0].get("x"), None);
    assert_eq!(
        (h["x"].clone(), h["y"].clone(), h.get("width")),
        (json!(16.0), json!(16.0), None)
    );
    assert_eq!(h["children"][0].get("x"), None);
    assert!(
        validate_screen(&p, "s")
            .iter()
            .all(|d| d.severity != Severity::Error)
    );
}
