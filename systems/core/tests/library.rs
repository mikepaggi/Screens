//! Read libraries made of token files alone, without a Screens project.
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use systems_core::modes::{Modes, open_library};
use systems_core::tokens::TokenError;

fn write(root: &Path, name: &str, doc: Value) {
    let dir = root.join("tokens");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(name), doc.to_string()).unwrap();
}

fn base() -> Value {
    json!({"color": {"$type": "color",
        "ink": {"$value": "#111111"}, "label": {"$value": "{color.ink}"}
    }})
}

fn resolver() -> Value {
    json!({
        "version": "2025.10",
        "sets": {"base": {"sources": [{"$ref":"base.tokens.json"}]}},
        "modifiers": {
            "Theme": {"default":"Light", "contexts":{
                "Light":[], "Dark":[{"$ref":"dark.tokens.json"}]
            }}
        },
        "resolutionOrder": [{"$ref":"#/sets/base"}, {"$ref":"#/modifiers/Theme"}]
    })
}

#[test]
fn aliases_follow_the_selected_mode_and_unlisted_files_stay_out() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "base.tokens.json", base());
    write(
        root,
        "dark.tokens.json",
        json!({"color":{"ink":{"$value":"#eeeeee"}}}),
    );
    write(root, "unused.tokens.json", json!({"bad":{"$value":true}}));
    write(root, "theme.resolver.json", resolver());
    let loaded = open_library(root, "breakpoint").unwrap();
    let system = loaded.system;
    assert_eq!(system.file.as_deref(), Some("tokens/theme.resolver.json"));
    assert_eq!(
        system.sources,
        ["tokens/base.tokens.json", "tokens/dark.tokens.json"]
    );
    let dark = system
        .named(&Modes::from([("theme".into(), "dark".into())]))
        .unwrap();
    assert_eq!(dark["Theme"], "Dark");
    let tokens = system.tokens(&dark);
    assert_eq!(tokens.color("color.label").unwrap().to_hex(), "#eeeeee");
    assert!(tokens.get("bad").is_none());
    assert_eq!(
        system
            .default_tokens()
            .color("color.label")
            .unwrap()
            .to_hex(),
        "#111111"
    );
    let invalid = Modes::from([("Theme".into(), "Blue".into())]);
    assert!(system.named(&invalid).unwrap_err().contains("Blue"));
    assert!(!root.join("screens.json").exists());
}

#[test]
fn flat_files_load_in_order_and_bad_aliases_report_their_paths() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "z.tokens.json",
        json!({
            "color": {"ink":{"$type":"color", "$value":"#123456"}},
            "missing":{"$value":"{absent}"},
            "loop":{"$value":"{loop}"}
        }),
    );
    write(root, "a.tokens.json", base());
    let loaded = open_library(root, "breakpoint").unwrap();
    assert!(loaded.system.file.is_none());
    let tokens = loaded.system.default_tokens();
    assert_eq!(tokens.color("color.label").unwrap().to_hex(), "#123456");
    assert!(matches!(tokens.resolve("missing"), Err(TokenError::Missing(p)) if p == "absent"));
    assert!(matches!(tokens.resolve("loop"), Err(TokenError::Cycle(p)) if p == "loop"));
}

#[test]
fn broken_or_ambiguous_resolvers_do_not_fall_back_to_flat_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    assert!(open_library(root, "breakpoint").is_err());
    write(root, "base.tokens.json", base());
    write(root, "a.resolver.json", resolver());
    let problems = || open_library(root, "breakpoint").unwrap_err().join(" ");
    assert!(problems().contains("dark.tokens.json"));
    let mut cycle = resolver();
    cycle["sets"]["base"]["sources"] = json!([{"$ref":"#/sets/base"}]);
    write(root, "a.resolver.json", cycle);
    assert!(problems().contains("refers back to itself"));
    write(root, "b.resolver.json", resolver());
    let error = problems();
    assert!(error.contains("a.resolver.json") && error.contains("b.resolver.json"));
}
