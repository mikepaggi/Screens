//! Token scopes: the `$extensions` key that says which fields a token is
//! offered for, how it inherits, and the checks on it.

use screens_core::project::Project;
use screens_core::tokens::{SCOPES_KEY, TokenSet};
use screens_core::validate::validate_project;
use serde_json::{Value, json};
use std::path::Path;

fn write(root: &Path, path: &str, doc: Value) {
    let file = root.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, doc.to_string()).unwrap();
}

fn px(v: f64) -> Value {
    json!({ "$value": { "value": v, "unit": "px" } })
}

fn scoped(scopes: &[&str]) -> Value {
    json!({ SCOPES_KEY: scopes })
}

fn tokens() -> Value {
    json!({
        "color": { "$type": "color", "ink": { "$value": "#000000" } },
        "radius": {
            "$type": "dimension",
            "$extensions": scoped(&["radius"]),
            "md": { "$value": "{size.2}" },
            "both": { "$value": { "value": 6, "unit": "px" }, "$extensions": scoped(&["radius", "gap"]) }
        },
        "space": { "$type": "dimension", "$extensions": scoped(&["gap", "padding"]), "md": px(16.0) },
        "size": { "$type": "dimension", "$extensions": scoped(&[]), "2": px(8.0) },
        "loose": { "$type": "dimension", "$value": { "value": 2, "unit": "px" } }
    })
}

fn set() -> TokenSet {
    let mut s = TokenSet::default();
    s.add_document(&tokens(), Path::new("t.tokens.json"))
        .unwrap();
    s
}

#[test]
fn scopes_inherit_from_groups_and_tokens_override_them() {
    let s = set();
    let scopes = |p: &str| s.get(p).unwrap().scopes.clone();
    assert_eq!(scopes("radius.md"), Some(vec!["radius".into()]));
    assert_eq!(
        scopes("radius.both"),
        Some(vec!["radius".into(), "gap".into()])
    );
    assert_eq!(scopes("size.2"), Some(vec![]));
    assert_eq!(scopes("loose"), None);
    assert_eq!(scopes("color.ink"), None);
}

#[test]
fn fields_follow_type_and_scope() {
    let s = set();
    assert_eq!(s.fields_for("radius.md"), ["radius"]);
    assert_eq!(s.fields_for("space.md"), ["layout.gap", "layout.padding"]);
    // An empty list hides the token everywhere; it is still an alias target.
    assert!(s.fields_for("size.2").is_empty());
    assert_eq!(s.dimension("radius.md").unwrap(), 8.0);
    // No scopes: every field of its type.
    assert_eq!(
        s.fields_for("loose"),
        [
            "radius",
            "strokeWidth",
            "outline.width",
            "layout.gap",
            "layout.padding",
            "width",
            "height",
            "style.fontSize"
        ]
    );
    assert_eq!(
        s.fields_for("color.ink"),
        ["fill", "stroke", "outline.color", "style.color"]
    );
    // Padding sides are padding.
    assert!(s.get("space.md").unwrap().fits("layout.padding.top"));
    // Fields with no scope take any token.
    assert!(s.get("size.2").unwrap().fits("x"));
}

#[test]
fn scopes_must_be_a_list_of_names() {
    let mut s = TokenSet::default();
    let doc =
        json!({ "a": { "$type": "number", "$value": 1, "$extensions": { SCOPES_KEY: "radius" } } });
    let e = s
        .add_document(&doc, Path::new("t.tokens.json"))
        .unwrap_err();
    assert!(e.to_string().contains("`a`"), "{e}");
}

fn project(children: Value) -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "screens.json",
        json!({ "format": "screens/0", "name": "T" }),
    );
    write(root, "tokens/base.tokens.json", tokens());
    write(
        root,
        "screens/s.json",
        json!({ "format": "screens/0", "id": "s", "name": "S", "width": 400, "height": 800,
            "children": children }),
    );
    let p = Project::open(root).unwrap();
    (dir, p)
}

#[test]
fn using_a_token_outside_its_scope_warns() {
    let (_dir, p) = project(json!([
        { "id": "card", "type": "frame", "width": 100, "height": 100,
          "radius": "{space.md}",
          "layout": { "direction": "column", "gap": "{radius.both}", "padding": { "top": "{radius.md}" } } },
        { "id": "ok", "type": "rect", "width": 10, "height": 10, "radius": "{radius.md}", "x": 1 }
    ]));
    let d = validate_project(&p);
    let scope: Vec<_> = d.iter().filter(|d| d.code == "token-scope").collect();
    assert_eq!(scope.len(), 2, "{scope:#?}");
    assert!(
        scope
            .iter()
            .all(|d| d.severity == screens_core::Severity::Warning)
    );
    assert!(scope.iter().all(|d| d.node.as_deref() == Some("card")));
    assert!(
        scope
            .iter()
            .any(|d| d.message.contains("`radius` uses `space.md`"))
    );
    assert!(
        scope
            .iter()
            .any(|d| d.message.contains("`layout.padding.top` uses `radius.md`"))
    );
}

#[test]
fn unknown_scope_names_warn() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "screens.json",
        json!({ "format": "screens/0", "name": "T" }),
    );
    write(
        root,
        "tokens/base.tokens.json",
        json!({ "r": { "$type": "dimension", "$extensions": scoped(&["radii"]), "md": px(4.0) } }),
    );
    let d = validate_project(&Project::open(root).unwrap());
    let found = d
        .iter()
        .find(|d| d.code == "token-scope")
        .expect("a warning");
    assert!(
        found.message.contains("unknown scope `radii`"),
        "{}",
        found.message
    );
    assert_eq!(found.file.as_deref(), Some("tokens/base.tokens.json"));
}

#[test]
fn modes_keep_the_scopes_they_were_first_given() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "screens.json",
        json!({ "format": "screens/0", "name": "T" }),
    );
    write(root, "tokens/base.tokens.json", tokens());
    write(
        root,
        "tokens/density/compact.tokens.json",
        json!({
            "space": { "md": { "$value": { "value": 8, "unit": "px" } } },
            "radius": { "md": { "$value": { "value": 2, "unit": "px" }, "$extensions": scoped(&["gap"]) } }
        }),
    );
    write(
        root,
        "tokens/app.resolver.json",
        json!({
            "version": "2025.10",
            "sets": { "base": { "sources": [{ "$ref": "base.tokens.json" }] } },
            "modifiers": { "density": {
                "contexts": { "comfortable": [], "compact": [{ "$ref": "density/compact.tokens.json" }] },
                "default": "comfortable"
            } },
            "resolutionOrder": [{ "$ref": "#/sets/base" }, { "$ref": "#/modifiers/density" }]
        }),
    );
    let p = Project::open(root).unwrap();
    let compact = p.tokens_in(&[("density".to_owned(), "compact".to_owned())].into());
    // Left out: kept. Changed: kept too, and a warning.
    assert_eq!(
        compact.get("space.md").unwrap().scopes,
        Some(vec!["gap".into(), "padding".into()])
    );
    assert_eq!(
        compact.get("radius.md").unwrap().scopes,
        Some(vec!["radius".into()])
    );
    let d = validate_project(&p);
    let found = d
        .iter()
        .find(|d| d.code == "mode-scope")
        .expect("a warning");
    assert!(
        found.message.contains("`radius.md` keeps [radius]"),
        "{}",
        found.message
    );
    assert_eq!(
        d.iter().filter(|d| d.code == "mode-scope").count(),
        1,
        "{d:#?}"
    );
}

/// Token paths and sizes, with `-` for zero without a token.
fn steps(s: &TokenSet, field: &str, none: bool) -> Vec<(String, f64)> {
    let path = |t: Option<&screens_core::tokens::Token>| t.map_or("-".into(), |t| t.path.clone());
    let steps = s.steps(field, none).into_iter();
    steps.map(|s| (path(s.token), s.value)).collect()
}

#[test]
fn sizes_snap_to_the_tokens_scoped_to_the_field() {
    let mut s = set();
    let more = json!({ "space": {
        "$type": "dimension", "$extensions": scoped(&["gap", "padding"]),
        "sm": px(8.0), "md": px(16.0), "lg": { "$value": { "value": 1.5, "unit": "rem" } },
        "same": { "$value": "{space.sm}" }, "less": px(-4.0)
    } });
    s.add_document(&more, Path::new("t.tokens.json")).unwrap();
    // `radius.both` is for gaps too; `loose` has no scopes, so it is left out.
    // One token for each size, and no negative ones.
    assert_eq!(
        steps(&s, "layout.gap", false),
        [
            ("radius.both".into(), 6.0),
            ("space.same".into(), 8.0),
            ("space.md".into(), 16.0),
            ("space.lg".into(), 24.0)
        ]
    );
    assert_eq!(
        steps(&s, "layout.padding.top", true)[0],
        ("-".into(), 0.0),
        "zero, by leaving the field out"
    );
    let near = |v, none| s.nearest_step("layout.padding", v, none).unwrap().value;
    assert_eq!(near(13.0, false), 16.0);
    assert_eq!(near(12.0, false), 8.0, "the smaller of two as close");
    assert_eq!(near(900.0, false), 24.0);
    assert_eq!((near(1.0, false), near(1.0, true)), (8.0, 0.0));

    let next = |v, up| {
        let step = s.next_step("layout.padding", v, up, true);
        step.map(|s| s.value)
    };
    assert_eq!(next(8.0, true), Some(16.0));
    assert_eq!(next(10.0, true), Some(16.0), "from a raw size");
    assert_eq!(next(10.0, false), Some(8.0));
    assert_eq!(next(8.0, false), Some(0.0));
    assert_eq!((next(24.0, true), next(0.0, false)), (None, None));
}

#[test]
fn sticky_steps_leave_raw_sizes_between_tokens() {
    let mut s = TokenSet::default();
    let doc = json!({ "$type": "dimension", "s": px(8.0), "m": px(16.0), "l": px(32.0) });
    s.add_document(&doc, Path::new("t.tokens.json")).unwrap();
    let at = |v, reach| {
        let step = s.sticky_step("layout.gap", v, true, reach);
        (step.token.map(|t| t.path.as_str()), step.value)
    };
    assert_eq!(at(17.9, 4.0), (Some("m"), 16.0));
    assert_eq!(
        at(19.0, 4.0),
        (Some("m"), 16.0),
        "more room above than below"
    );
    assert_eq!(at(20.2, 4.0), (None, 20.0));
    assert_eq!(at(14.5, 4.0), (Some("m"), 16.0));
    assert_eq!(at(13.6, 4.0), (None, 14.0), "a quarter of the way to 8");
    // Zoomed in, the reach is short and every whole size can be had.
    assert_eq!(at(17.0, 0.5), (None, 17.0));
    assert_eq!(
        at(16.4, 0.1),
        (Some("m"), 16.0),
        "never a raw copy of a token"
    );
    // Zero sticks as well, and past the largest there is only the reach.
    assert_eq!(at(1.0, 4.0), (None, 0.0));
    assert_eq!(
        (at(35.0, 4.0), at(37.0, 4.0)),
        ((Some("l"), 32.0), (None, 37.0))
    );
    // With no sizes at all, whole numbers.
    let empty = TokenSet::default();
    assert_eq!(empty.sticky_step("layout.gap", 7.4, true, 4.0).value, 7.0);
}

#[test]
fn without_scopes_every_size_is_a_step() {
    let mut s = TokenSet::default();
    let doc = json!({ "$type": "dimension", "zero": px(0.0), "b": px(4.0), "a": px(12.0) });
    s.add_document(&doc, Path::new("t.tokens.json")).unwrap();
    // A token that is zero is used before leaving the field out.
    assert_eq!(
        steps(&s, "layout.gap", true),
        [("zero".into(), 0.0), ("b".into(), 4.0), ("a".into(), 12.0)]
    );
    // Nothing to snap to, so nothing to say zero in either.
    assert!(TokenSet::default().steps("layout.gap", true).is_empty());
    assert!(s.steps("fill", true).is_empty());
}
