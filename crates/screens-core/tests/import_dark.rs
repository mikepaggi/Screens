//! Dark values in imported CSS become a mode.

use screens_core::import::{css_to_dtcg, import_text};
use screens_core::project::Project;
use screens_core::validate::validate_project;
use serde_json::{Value as Json, json};
use std::path::Path;

fn write(root: &Path, file: &str, doc: Json) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, doc.to_string()).unwrap();
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "screens.json",
        json!({ "format": "screens/0", "name": "T" }),
    );
    dir
}

fn color(root: &Path, mode: &str, path: &str) -> String {
    let project = Project::open(root).unwrap();
    let mut modes = project.modes.defaults();
    let c = project
        .modes
        .collections
        .iter()
        .find(|c| c.modes.iter().any(|m| m == mode));
    modes.insert(c.unwrap().name.clone(), mode.into());
    project.tokens_in(&modes).color(path).unwrap().to_hex()
}

fn errors(root: &Path) -> Vec<String> {
    let found = validate_project(&Project::open(root).unwrap());
    found.iter().map(|d| d.to_string()).collect()
}

const CSS: &str = "
.card { --ink: #ff0000; --card-gap: 4px }
:root { --ink: #111111; --page: #ffffff; --link: var(--ink); --same: #808080; --line: light-dark(#dddddd, #333333) }
.dark { --ink: #eeeeee; --ink-soft: #cccccc; --same: #808080 }
@media (prefers-color-scheme: dark) { :root { --page: #000000 } }
[data-theme=sepia] { --page: #f4ecd8 }
";

#[test]
fn dark_values_are_a_mode_of_a_new_collection() {
    let dir = project();
    let root = dir.path();
    write(
        root,
        "tokens/own.tokens.json",
        json!({ "own": { "$type": "color", "$value": "#123456" } }),
    );
    let r = import_text("acme.css", CSS, root).unwrap();
    let dark = r.dark.unwrap();
    assert_eq!(
        (dark.collection.as_str(), dark.mode.as_str(), dark.tokens),
        ("color-mode", "dark", 4)
    );
    assert_eq!(
        dark.from,
        [
            ".dark",
            "@media (prefers-color-scheme: dark)",
            "light-dark()"
        ]
    );
    assert_eq!(r.listed_in, Some(root.join("tokens/tokens.resolver.json")));
    for (path, light, night) in [
        ("ink.$root", "#111111", "#eeeeee"),
        ("page", "#ffffff", "#000000"),
        ("link", "#111111", "#eeeeee"),
        ("line", "#dddddd", "#333333"),
        ("own", "#123456", "#123456"),
    ] {
        assert_eq!(color(root, "light", path), light, "{path}");
        assert_eq!(color(root, "dark", path), night, "{path}");
    }
    assert_eq!(
        r.skipped,
        [
            "--ink: #ff0000 (only for `.card`)",
            "--page: #f4ecd8 (only for `[data-theme=sepia]`)",
        ]
    );
    // Only the token that is in the dark theme alone.
    let found = errors(root);
    assert!(
        found.len() == 1 && found[0].contains("mode-missing"),
        "{found:?}"
    );

    // Again: the same files, and nothing listed twice.
    let resolver = || std::fs::read_to_string(root.join("tokens/tokens.resolver.json")).unwrap();
    let before = resolver();
    let r = import_text("acme.css", CSS, root).unwrap();
    assert_eq!((resolver(), r.listed_in), (before, None));
    // And without dark values, there are none left.
    let r = import_text("acme.css", ":root { --page: #ffffff }", root).unwrap();
    assert!(r.dark.is_none());
    assert_eq!(color(root, "dark", "page"), "#ffffff");
    assert!(errors(root).is_empty());
}

#[test]
fn a_collection_for_light_and_dark_is_used_and_others_stay() {
    let dir = project();
    let root = dir.path();
    write(
        root,
        "tokens/base.tokens.json",
        json!({ "a": { "$type": "color", "$value": "#010101" } }),
    );
    let contexts = json!({ "Light": [], "Dim": [], "Dark": [{ "$ref": "a.dark.json" }] });
    write(
        root,
        "tokens/a.dark.json",
        json!({ "a": { "$value": "#020202" } }),
    );
    let resolver = json!({
        "version": "2025.10",
        "sets": { "base": { "sources": [{ "$ref": "base.tokens.json" }] } },
        "modifiers": {
            "brand": { "contexts": { "one": [], "two": [] }, "default": "one" },
            "Look & feel": { "contexts": contexts, "default": "Light" }
        },
        "resolutionOrder": [{ "$ref": "#/sets/base" }, { "$ref": "#/modifiers/brand" }, { "$ref": "#/modifiers/Look & feel" }]
    });
    write(root, "tokens/ds.resolver.json", resolver.clone());
    let r = import_text("acme.css", CSS, root).unwrap();
    let dark = r.dark.unwrap();
    assert_eq!(
        (dark.collection.as_str(), dark.mode.as_str()),
        ("Look & feel", "Dark")
    );
    assert_eq!(
        dark.written,
        root.join("tokens/color-mode/acme-dark.tokens.json")
    );
    assert_eq!(color(root, "Dark", "page"), "#000000");
    assert_eq!(color(root, "Dim", "page"), "#ffffff");
    assert_eq!(color(root, "Dark", "a"), "#020202");
    let text = std::fs::read_to_string(root.join("tokens/ds.resolver.json")).unwrap();
    let mut after: Json = serde_json::from_str(&text).unwrap();
    let modes = &mut after["modifiers"]["Look & feel"]["contexts"]["Dark"];
    assert_eq!(
        modes.as_array_mut().unwrap().pop().unwrap(),
        json!({ "$ref": "color-mode/acme-dark.tokens.json" })
    );
    after["sets"]["base"]["sources"]
        .as_array_mut()
        .unwrap()
        .pop();
    assert_eq!(after, resolver);
}

#[test]
fn a_new_collection_goes_before_the_ones_there_are() {
    let dir = project();
    let root = dir.path();
    write(
        root,
        "tokens/base.tokens.json",
        json!({ "a": { "$type": "color", "$value": "#010101" } }),
    );
    write(
        root,
        "tokens/ds.resolver.json",
        json!({
            "version": "2025.10",
            "sets": { "base": { "sources": [{ "$ref": "base.tokens.json" }] } },
            "modifiers": { "brand": { "contexts": { "one": [], "two": [] }, "default": "one" } },
            "resolutionOrder": [{ "$ref": "#/sets/base" }, { "$ref": "#/modifiers/brand" }]
        }),
    );
    import_text("acme.css", CSS, root).unwrap();
    let names: Vec<_> = Project::open(root)
        .unwrap()
        .modes
        .collections
        .into_iter()
        .map(|c| c.name)
        .collect();
    assert_eq!(names, ["color-mode", "brand"]);
}

#[test]
fn dark_values_with_nowhere_to_go_are_reported() {
    let dir = project();
    let root = dir.path();
    write(root, "tokens/acme.tokens.json", json!({}));
    write(
        root,
        "screens.json",
        json!({ "format": "screens/0", "name": "T", "tokens": ["tokens/acme.tokens.json"] }),
    );
    let r = import_text("acme.css", CSS, root).unwrap();
    assert!(r.dark.is_none());
    let last = r.skipped.last().unwrap();
    assert!(
        last.starts_with("dark values of 4 tokens: `screens.json` lists"),
        "{last}"
    );
    assert!(!root.join("tokens/tokens.resolver.json").exists());
}

#[test]
fn light_values_can_be_the_exception() {
    let found = css_to_dtcg(":root { --page: #000 } .light { --page: #fff }");
    assert_eq!(found.doc["page"]["$value"]["hex"], "#ffffff");
    assert_eq!(found.dark.unwrap()["page"]["$value"]["hex"], "#000000");
    assert_eq!(found.dark_from, [":root"]);
    // A file for the dark theme alone.
    let found = css_to_dtcg("[data-theme=\"dark\"] { --page: #000 }");
    assert_eq!(found.doc["page"]["$value"]["hex"], "#000000");
    assert!(found.dark.is_none() && found.skipped.is_empty());
}

#[test]
fn a_dark_value_that_cannot_be_used_is_skipped() {
    let found = css_to_dtcg(
        ":root { --a: #fff; --b: 1px 2px; --c: #fff } .dark { --a: 4px; --b: #000; --c: red blue }",
    );
    assert!(found.dark.is_none());
    assert_eq!(
        found.skipped,
        [
            "--a (dark): is a dimension, and a color in the light theme",
            "--b: 1px 2px (unsupported value)",
            "--c (dark): red blue (unsupported value)",
        ]
    );
}
