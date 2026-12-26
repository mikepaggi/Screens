//! Importing tokens that the project already has a dark value for.

use screens_core::import::{ImportReport, Replace, import_sources, read_sources};
use screens_core::project::Project;
use screens_core::validate::validate_project;
use serde_json::{Value as Json, json};
use std::path::{Path, PathBuf};

fn put(root: &Path, file: &str, text: &str) -> PathBuf {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, text).unwrap();
    path
}

/// A project with a light and a dark value for `ink`, `page` and `line`.
fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let theme = |ink: &str, page: &str, line: &str| json!({ "$type": "color", "ink": { "$value": ink }, "page": { "$value": page }, "line": { "$value": line } });
    let resolver = json!({
        "version": "2025.10",
        "sets": { "base": { "sources": [{ "$ref": "base.tokens.json" }] } },
        "modifiers": { "color-mode": {
            "contexts": { "light": [], "dark": [{ "$ref": "color-mode/dark.tokens.json" }] },
            "default": "light"
        } },
        "resolutionOrder": [{ "$ref": "#/sets/base" }, { "$ref": "#/modifiers/color-mode" }]
    });
    for (file, doc) in [
        (
            "screens.json",
            json!({ "format": "screens/0", "name": "T" }),
        ),
        (
            "tokens/base.tokens.json",
            theme("#111111", "#ffffff", "#cccccc"),
        ),
        (
            "tokens/color-mode/dark.tokens.json",
            theme("#eeeeee", "#000000", "#333333"),
        ),
        ("tokens/t.resolver.json", resolver),
    ] {
        put(dir.path(), file, &doc.to_string());
    }
    dir
}

fn import(root: &Path, light: &[PathBuf], dark: &[PathBuf]) -> ImportReport {
    let sources = read_sources(light, dark).unwrap();
    import_sources("acme", &sources, root, Replace::Safely).unwrap()
}

fn color(root: &Path, mode: &str, path: &str) -> String {
    let project = Project::open(root).unwrap();
    let modes = [("color-mode".to_owned(), mode.to_owned())];
    let tokens = project.tokens_in(&modes.into_iter().collect());
    tokens.color(path).unwrap().to_hex()
}

fn saved(root: &Path) -> Vec<Json> {
    let files = [
        "acme.tokens.json",
        "color-mode/acme-dark.tokens.json",
        "t.resolver.json",
    ];
    let read = |f| std::fs::read_to_string(root.join("tokens").join(f)).unwrap();
    files
        .map(|f| serde_json::from_str(&read(f)).unwrap())
        .into()
}

/// `ink` and `soft` are the same in both themes, and `page` isn't. The project
/// has no `soft`.
fn check(light: &[PathBuf], dark: &[PathBuf], root: &Path) {
    let r = import(root, light, dark);
    assert_eq!(r.skipped, [""; 0]);
    assert_eq!(r.dark.unwrap().tokens, 2);
    for (path, day, night) in [
        ("ink", "#123456", "#123456"),
        ("page", "#fafafa", "#0a0a0a"),
        ("soft", "#808080", "#808080"),
        ("line", "#cccccc", "#333333"),
    ] {
        assert_eq!(color(root, "light", path), day, "{path}");
        assert_eq!(color(root, "dark", path), night, "{path}");
    }
    let before = saved(root);
    assert!(before[1].get("ink").is_some());
    assert!(before[1].get("soft").is_none(), "{}", before[1]);
    let found = validate_project(&Project::open(root).unwrap());
    assert!(found.is_empty(), "{found:?}");

    let r = import(root, light, dark);
    assert!(r.changes.unwrap().is_empty());
    assert_eq!(saved(root), before);
}

#[test]
fn css_with_the_same_value_in_both_themes_replaces_a_dark_value() {
    let dir = project();
    let root = dir.path();
    let css = ":root { --ink: #123456; --page: #fafafa; --soft: #808080 }
        .dark { --ink: #123456; --page: #0a0a0a; --soft: #808080 }";
    check(&[put(root, "src/acme.css", css)], &[], root);
}

#[test]
fn json_with_the_same_value_in_both_themes_replaces_a_dark_value() {
    let dir = project();
    let root = dir.path();
    let theme = |page: &str| {
        json!({ "$type": "color", "ink": { "$value": "#123456" }, "page": { "$value": page }, "soft": { "$value": "#808080" } })
            .to_string()
    };
    let light = put(root, "src/light.json", &theme("#fafafa"));
    let dark = put(root, "src/dark.json", &theme("#0a0a0a"));
    check(&[light], &[dark], root);
}

#[test]
fn a_dark_theme_that_changes_nothing_still_replaces_dark_values() {
    let dir = project();
    let root = dir.path();
    let doc = json!({ "ink": { "$type": "color", "$value": "#123456" } }).to_string();
    let json = [
        put(root, "src/light.json", &doc),
        put(root, "src/dark.json", &doc),
    ];
    let r = import(root, &json[..1], &json[1..]);
    assert_eq!((r.skipped, r.dark.unwrap().tokens), (vec![], 1));
    assert_eq!(color(root, "dark", "ink"), "#123456");
    for css in [
        ":root{--ink:#123456} .dark{--ink:#123456}",
        ":root{--ink:light-dark(#123456, #123456)}",
        ":root{--ink:#123456} .light{--ink:#123456}",
    ] {
        let dir = project();
        let r = import(dir.path(), &[put(dir.path(), "src/a.css", css)], &[]);
        assert_eq!(r.dark.unwrap().tokens, 1, "{css}");
        assert_eq!(color(dir.path(), "dark", "ink"), "#123456", "{css}");
    }
}
