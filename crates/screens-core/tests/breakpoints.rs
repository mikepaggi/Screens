//! Breakpoints from the design system, per-screen overrides and their checks.

use screens_core::Project;
use screens_core::breakpoints::{screen_at, system_breakpoints};
use screens_core::edit;
use screens_core::model::{NodeType, Severity};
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
    p.tokens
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
