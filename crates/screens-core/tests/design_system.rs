//! What a design system is made of, and where a token is used.

use screens_core::Project;
use screens_core::design_system::{design_system, token_at, token_modes, token_usages};
use serde_json::{Value as Json, json};
use std::path::Path;

fn project(files: &[(&str, Json)]) -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let manifest = json!({ "format": "screens/0", "name": "T" });
    for (path, doc) in [("screens.json", &manifest)]
        .into_iter()
        .chain(files.iter().map(|(p, d)| (*p, d)))
    {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, doc.to_string()).unwrap();
    }
    let project = Project::open(dir.path()).unwrap();
    assert!(
        project.load_diagnostics.is_empty(),
        "{:?}",
        project.load_diagnostics
    );
    (dir, project)
}

fn example(name: &str) -> Project {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    Project::open(dir.join(name)).unwrap()
}

fn usages(project: &Project, token: &str) -> Json {
    serde_json::to_value(token_usages(project, token)).unwrap()
}

fn base() -> Json {
    json!({
        "color": { "$type": "color",
            "ink": { "$value": "#111111" },
            "text": { "$value": "{color.ink}" } },
        "space": { "$type": "dimension", "md": { "$value": { "value": 1, "unit": "rem" } } },
        "font": { "$type": "fontFamily", "body": { "$value": "Inter" } },
        "type": { "$type": "typography", "body": { "$value": {
            "fontFamily": "{font.body}", "fontSize": 17, "fontWeight": "semi-bold", "lineHeight": 1.4 } } },
        "breakpoint": { "$type": "dimension", "md": { "$value": 768 } }
    })
}

#[test]
fn says_where_the_tokens_come_from() {
    let (_dir, p) = project(&[
        ("tokens/a.tokens.json", base()),
        (
            "tokens/b.tokens.json",
            json!({ "radius": { "$type": "dimension", "md": { "$value": 8 } } }),
        ),
    ]);
    assert_eq!(
        serde_json::to_value(design_system(&p)).unwrap(),
        json!({ "files": [
            { "file": "tokens/a.tokens.json", "tokens": 6 },
            { "file": "tokens/b.tokens.json", "tokens": 1 }
        ], "tokens": 7 })
    );
    let (_dir, none) = project(&[]);
    assert_eq!(
        serde_json::to_value(design_system(&none)).unwrap(),
        json!({ "files": [], "tokens": 0 })
    );
}

#[test]
fn a_resolver_file_can_name_it() {
    let p = example("multi-brand.screens");
    let system = design_system(&p);
    assert_eq!(system.name.as_deref(), Some("Harbor and Ember"));
    assert_eq!(
        system.resolver.as_deref(),
        Some("tokens/multi-brand.resolver.json")
    );
    let files: Vec<&str> = system.files.iter().map(|f| f.file.as_str()).collect();
    assert!(
        files.contains(&"tokens/brand/ember.tokens.json"),
        "{files:?}"
    );
    assert!(system.files.iter().all(|f| f.tokens > 0), "{system:?}");
    assert_eq!(system.tokens, p.tokens.tokens.len());
}

#[test]
fn values_read_as_people_write_them() {
    let (_dir, p) = project(&[("tokens/a.tokens.json", base())]);
    let text = |path| token_at(&p, &p.tokens, path).unwrap().text.unwrap();
    assert_eq!(text("color.text"), "#111111");
    assert_eq!(text("space.md"), "16 pt");
    assert_eq!(
        text("type.body"),
        "Inter, 17 pt, weight 600, line height 1.4"
    );
    let at = token_at(&p, &p.tokens, "color.text").unwrap();
    assert_eq!(at.alias.as_deref(), Some("color.ink"));
    assert_eq!(at.file, "tokens/a.tokens.json");
    assert_eq!(token_at(&p, &p.tokens, "color.nope"), None);
}

#[test]
fn a_broken_token_says_why() {
    let (_dir, p) = project(&[(
        "tokens/a.tokens.json",
        json!({ "a": { "$type": "color", "$value": "{gone}" } }),
    )]);
    let at = token_at(&p, &p.tokens, "a").unwrap();
    assert_eq!(at.text, None);
    assert_eq!(at.problem.as_deref(), Some("token `gone` does not exist"));
}

#[test]
fn modes_count_through_aliases_and_parts() {
    let p = example("multi-brand.screens");
    let names = |path: &str| -> Vec<String> {
        token_modes(&p, path, &p.modes.defaults())
            .into_iter()
            .map(|(name, _)| name)
            .collect()
    };
    // Dark mode sets it, and a brand sets the palette it refers to.
    assert_eq!(names("color.accent.default"), ["brand", "color-mode"]);
    // Only a part of it, the font, is the brand's.
    assert_eq!(names("typography.body"), ["brand"]);
    assert!(names("color.neutral.900").is_empty());
}

#[test]
fn finds_layers_fields_and_where_they_are_set() {
    let screen = json!({ "format": "screens/0", "id": "home", "name": "Home", "width": 390, "height": 800,
        "fill": "{color.text}",
        "children": [
            { "id": "box", "type": "frame", "name": "Box",
              "layout": { "direction": "column", "gap": "{space.md}", "padding": { "top": "{space.md}" } },
              "children": [
                { "id": "words", "type": "text", "text": "{color.text}", "style": { "color": "{color.text}" } } ] },
            { "id": "line", "type": "rect" }
        ],
        "breakpoints": { "md": { "overrides": {
            "line": { "fill": "{color.text}" },
            "words": { "style": { "color": "{color.text}" } },
            "gone": { "fill": "{color.text}" } } } } });
    let button = json!({ "format": "screens/0", "id": "button", "name": "Button",
        "props": { "kind": { "type": "enum", "default": "a", "options": ["a", "b"] } },
        "variants": { "kind": { "b": { "button": { "fill": "{color.text}" } } } },
        "root": { "id": "button", "type": "frame" } });
    let (_dir, p) = project(&[
        ("tokens/a.tokens.json", base()),
        ("screens/home.json", screen),
        ("components/button.json", button),
    ]);
    assert_eq!(
        usages(&p, "color.text"),
        json!({ "tokens": [], "uses": [
            { "in": "screen", "id": "home", "name": "Home", "layers": [
                { "field": "fill" },
                // Text shows braces as they are, so only its color counts.
                { "id": "words", "field": "style.color" },
                { "id": "line", "field": "fill", "at": ["md"] } ] },
            { "in": "component", "id": "button", "name": "Button", "layers": [
                { "id": "button", "field": "fill", "at": ["kind=b"] } ] }
        ] })
    );
    let space = usages(&p, "space.md");
    let fields: Vec<&str> = space["uses"][0]["layers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["field"].as_str().unwrap())
        .collect();
    assert_eq!(fields, ["layout.gap", "layout.padding.top"]);
}

#[test]
fn tokens_that_refer_to_it_and_breakpoints_count() {
    let (_dir, p) = project(&[("tokens/a.tokens.json", base())]);
    assert_eq!(usages(&p, "color.ink")["tokens"], json!(["color.text"]));
    assert_eq!(usages(&p, "font.body")["tokens"], json!(["type.body"]));
    assert_eq!(usages(&p, "breakpoint.md")["breakpoint"], "md");
    // Only dark mode refers to it.
    let p = example("starter.screens");
    let tokens = usages(&p, "color.neutral.50")["tokens"].clone();
    assert!(
        tokens
            .as_array()
            .unwrap()
            .contains(&json!("color.text.primary")),
        "{tokens}"
    );
}
