//! DTCG's `$root`: a group's own token, such as `color.text.$root` beside
//! `color.text.muted`.

use screens_core::Project;
use screens_core::breakpoints::system_breakpoints;
use screens_core::edit::{add_token, promote_to_token};
use screens_core::import::figma_scopes;
use screens_core::tokens::{SCOPES_KEY, TokenSet};
use screens_core::validate::validate_project;
use serde_json::{Value, json};
use std::path::Path;

fn tokens() -> Value {
    json!({
        "color": { "$type": "color",
            "page": { "$value": "#ffffff" },
            "text": {
                "$extensions": { SCOPES_KEY: ["text"] },
                "$root": { "$value": "#111111", "$description": "Body text" },
                "muted": { "$value": "#444444" }
            },
            "link": { "$value": "{color.text.$root}" }
        },
        "breakpoint": { "$type": "dimension",
            "$root": { "$value": { "value": 0, "unit": "px" } },
            "md": { "$value": { "value": 768, "unit": "px" } } }
    })
}

/// A project with a light and a dark mode, and a text layer in `color`.
fn project(color: &str) -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let write = |path: &str, doc: Value| {
        let file = dir.path().join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, doc.to_string()).unwrap();
    };
    write(
        "screens.json",
        json!({ "format": "screens/0", "name": "T" }),
    );
    write("tokens/base.tokens.json", tokens());
    write(
        "tokens/app.resolver.json",
        json!({
            "version": "2025.10",
            "sets": { "base": { "sources": [{ "$ref": "base.tokens.json" }] } },
            "modifiers": { "color-mode": { "default": "light", "contexts": {
                "light": [],
                "dark": [{ "color": {
                    "page": { "$value": "#000000" },
                    "text": { "$root": { "$value": "#eeeeee" }, "muted": { "$value": "#bbbbbb" } }
                } }]
            } } },
            "resolutionOrder": [{ "$ref": "#/sets/base" }, { "$ref": "#/modifiers/color-mode" }]
        }),
    );
    write(
        "screens/s.json",
        json!({ "format": "screens/0", "id": "s", "name": "S", "width": 400, "height": 800,
            "fill": "{color.page}", "children": [
                { "id": "t", "type": "text", "text": "Hello", "x": 20, "y": 20, "width": 300,
                  "a11y": { "role": "heading", "level": 1 }, "style": { "color": color, "fontSize": 16 } },
                { "id": "box", "type": "rect", "x": 20, "y": 80, "width": 40, "height": 40, "fill": "#123456",
                  "a11y": { "hidden": true } }
            ] }),
    );
    let project = Project::open(dir.path()).unwrap();
    assert!(
        project.load_diagnostics.is_empty(),
        "{:?}",
        project.load_diagnostics
    );
    (dir, project)
}

#[test]
fn a_root_token_takes_its_groups_type_and_scopes() {
    let mut set = TokenSet::default();
    assert_eq!(set.add_document(&tokens(), Path::new("t")).unwrap(), 6);
    let root = set.get("color.text.$root").unwrap();
    assert_eq!(root.kind.as_deref(), Some("color"));
    assert_eq!(root.scopes, Some(vec!["text".to_owned()]));
    assert_eq!(root.description.as_deref(), Some("Body text"));
    assert_eq!(set.color("color.link").unwrap().to_hex(), "#111111");
    // The group itself is still not a token.
    assert!(set.color("color.text").is_err());
}

#[test]
fn a_root_without_a_value_is_an_error() {
    for root in [
        json!({}),
        json!({ "nested": { "$value": 1 } }),
        json!("#111111"),
    ] {
        let doc = json!({ "color": { "$root": root } });
        let e = TokenSet::default()
            .add_document(&doc, Path::new("t"))
            .unwrap_err()
            .to_string();
        assert!(e.contains("`color.$root` must be a token"), "{e}");
    }
}

#[test]
fn a_layer_uses_a_root_token_in_every_mode() {
    let (_dir, p) = project("{color.text.$root}");
    let raw_only: Vec<_> = validate_project(&p)
        .into_iter()
        .filter(|d| d.code != "raw-value" && d.node.as_deref() != Some("box"))
        .collect();
    assert!(raw_only.is_empty(), "{raw_only:#?}");
    let dark = [("color-mode".to_owned(), "dark".to_owned())].into();
    assert_eq!(
        p.tokens_in(&dark).color("color.link").unwrap().to_hex(),
        "#eeeeee"
    );

    let (_dir, p) = project("{color.text}");
    assert!(
        validate_project(&p)
            .iter()
            .any(|d| d.node.as_deref() == Some("t") && d.message.contains("color.text")),
        "a reference to the group is an error"
    );
}

#[test]
fn a_breakpoint_groups_root_is_not_a_breakpoint() {
    let (_dir, p) = project("{color.link}");
    let (found, problems) = system_breakpoints(&p);
    assert_eq!(found.iter().map(|b| &b.name).collect::<Vec<_>>(), ["md"]);
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn a_group_can_be_given_a_root_token() {
    let (_dir, mut p) = project("{color.link}");
    let refused = add_token(&mut p, "breakpoint", "color", json!("#ff0000")).unwrap_err();
    assert!(
        refused.to_string().contains("`breakpoint.$root`"),
        "{refused}"
    );
    for bad in ["$root", "color.$root.x", "color.$other"] {
        assert!(
            add_token(&mut p, bad, "color", json!("#ff0000")).is_err(),
            "{bad}"
        );
    }
    promote_to_token(&mut p, "s", "box", "fill", "color.$root", None).unwrap();
    let reopened = Project::open(&p.root).unwrap();
    assert_eq!(
        reopened.tokens.color("color.$root").unwrap().to_hex(),
        "#123456"
    );
}

#[test]
fn figma_scopes_on_a_root_token_become_screens_scopes() {
    let mut doc = json!({ "text": { "$root": { "$type": "color", "$value": "#111111",
        "$extensions": { "com.figma.scopes": ["TEXT_FILL"] } } } });
    figma_scopes(&mut doc);
    assert_eq!(
        doc["text"]["$root"]["$extensions"][SCOPES_KEY],
        json!(["text"])
    );
}
