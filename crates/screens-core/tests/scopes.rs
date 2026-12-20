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
            "layout.gap",
            "layout.padding",
            "width",
            "height",
            "style.fontSize"
        ]
    );
    assert_eq!(s.fields_for("color.ink"), ["fill", "stroke", "style.color"]);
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
