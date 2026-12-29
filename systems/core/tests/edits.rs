//! Only an explicitly applied, current, valid preview may change the library.
use serde_json::{Value, json};
use std::fs;
use systems_core::edit::{Change, Plan};
use systems_core::modes::{Modes, open_library};

const BASE: &str = "base.tokens.json";
const DARK: &str = "dark.tokens.json";
fn library() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("tokens")).unwrap();
    root
}

fn import(file: &str, document: Value) -> Change<'_> {
    Change::Import {
        file,
        document,
        overwrite: false,
    }
}

fn ink(value: &str) -> Value {
    json!({"color":{"$type":"color","ink":{"$description":"Text","$value":value}}})
}

fn set<'a>(file: &'a str, value: &str) -> Change<'a> {
    Change::Set {
        file,
        path: "color.ink",
        value: json!(value),
    }
}

#[test]
fn preview_then_apply_a_batch_with_forward_aliases() {
    let root = library();
    let dir = root.path().join("tokens");
    let plan = Plan::prepare(
        root.path(),
        [
            Change::Create {
                file: "alias.tokens.json",
                path: "color.label",
                kind: "color",
                value: json!("{color.ink}"),
            },
            import(BASE, ink("#111111")),
            set(BASE, "#123456"),
        ],
    )
    .unwrap();
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    assert_eq!(plan.changes().count(), 2);
    assert!(
        plan.changes()
            .all(|(_, before, after)| before.is_none() && after.ends_with(b"\n"))
    );
    plan.apply().unwrap();
    let tokens = open_library(root.path(), "breakpoint")
        .unwrap()
        .system
        .default_tokens();
    assert_eq!(tokens.color("color.label").unwrap().to_hex(), "#123456");
    let saved: Value = serde_json::from_slice(&fs::read(dir.join(BASE)).unwrap()).unwrap();
    assert_eq!(
        saved["color"]["ink"],
        json!({"$description":"Text","$value":"#123456"})
    );
}

#[test]
fn imports_need_overwrite_and_previews_expire_on_external_changes() {
    let root = library();
    let path = root.path().join("tokens").join(BASE);
    let before = ink("#111111").to_string();
    fs::write(&path, &before).unwrap();
    assert!(Plan::prepare(root.path(), [import(BASE, ink("#eeeeee"))]).is_err());
    let change = Change::Import {
        file: BASE,
        document: ink("#eeeeee"),
        overwrite: true,
    };
    let plan = Plan::prepare(root.path(), [change]).unwrap();
    assert_eq!(plan.changes().next().unwrap().1.unwrap(), before.as_bytes());
    fs::write(&path, "external changes").unwrap();
    assert!(plan.apply().is_err());
    assert_eq!(fs::read_to_string(path).unwrap(), "external changes");
}

#[test]
fn mode_changes_are_validated_and_apply_only_to_the_selected_file() {
    let root = library();
    let dir = root.path().join("tokens");
    fs::write(dir.join(BASE), ink("#111111").to_string()).unwrap();
    fs::write(dir.join(DARK), ink("#ffffff").to_string()).unwrap();
    let resolver = json!({
        "version":"2025.10",
        "sets":{"base":{"sources":[{"$ref":BASE}]}},
        "modifiers":{"theme":{"default":"light","contexts":{"light":[],"dark":[{"$ref":DARK}]}}},
        "resolutionOrder":[{"$ref":"#/sets/base"},{"$ref":"#/modifiers/theme"}]
    });
    fs::write(dir.join("theme.resolver.json"), resolver.to_string()).unwrap();
    for value in ["{color.ink}", "{missing}", "not a color"] {
        let why = Plan::prepare(root.path(), [set(DARK, value)]).unwrap_err();
        assert!(why.contains("dark"), "{why}");
    }
    assert!(Plan::prepare(root.path(), [import("unused.tokens.json", ink("#222222"))]).is_err());
    assert_eq!(
        fs::read_to_string(dir.join(DARK)).unwrap(),
        ink("#ffffff").to_string()
    );
    Plan::prepare(root.path(), [set(DARK, "#eeeeee")])
        .unwrap()
        .apply()
        .unwrap();
    let library = open_library(root.path(), "breakpoint").unwrap();
    let dark = Modes::from([("theme".into(), "dark".into())]);
    assert_eq!(
        library
            .system
            .tokens(&dark)
            .color("color.ink")
            .unwrap()
            .to_hex(),
        "#eeeeee"
    );
    assert_eq!(
        library
            .system
            .default_tokens()
            .color("color.ink")
            .unwrap()
            .to_hex(),
        "#111111"
    );
}

#[test]
fn reject_project_roots_and_nonlocal_targets() {
    let root = library();
    for file in [
        "../x.tokens.json",
        "/x.tokens.json",
        "..\\x.tokens.json",
        "screens.json",
    ] {
        assert!(Plan::prepare(root.path(), [import(file, ink("#123456"))]).is_err());
    }
    let plan = Plan::prepare(root.path(), [import(BASE, ink("#123456"))]).unwrap();
    fs::write(root.path().join("screens.json"), "{}").unwrap();
    assert!(plan.apply().is_err());
    assert!(Plan::prepare(root.path(), [import(BASE, ink("#123456"))]).is_err());
    assert!(!root.path().join("tokens").join(BASE).exists());
}

#[cfg(unix)]
#[test]
fn never_follow_a_linked_token_file() {
    let root = library();
    let target = root.path().join("other.json");
    fs::write(&target, ink("#111111").to_string()).unwrap();
    std::os::unix::fs::symlink(&target, root.path().join("tokens").join(BASE)).unwrap();
    assert!(Plan::prepare(root.path(), [set(BASE, "#222222")]).is_err());
}

#[test]
fn set_mode_can_add_an_override_but_cannot_change_a_shared_file() {
    let root = library();
    let dir = root.path().join("tokens");
    fs::write(dir.join(BASE), ink("#111111").to_string()).unwrap();
    fs::write(dir.join(DARK), "{}").unwrap();
    let mut resolver = json!({
        "version":"2025.10",
        "sets":{"base":{"sources":[{"$ref":BASE}]}},
        "modifiers":{"theme":{"default":"light","contexts":{"light":[],"dark":[{"$ref":DARK}]}}},
        "resolutionOrder":[{"$ref":"#/sets/base"},{"$ref":"#/modifiers/theme"}]
    });
    let file = dir.join("theme.resolver.json");
    fs::write(&file, resolver.to_string()).unwrap();
    let preview = || {
        Plan::prepare(
            root.path(),
            [Change::SetMode {
                file: DARK,
                collection: "theme",
                mode: "dark",
                path: "color.ink",
                value: json!("#abcdef"),
            }],
        )
    };
    preview().unwrap().apply().unwrap();
    let library = open_library(root.path(), "breakpoint").unwrap();
    assert_eq!(
        library
            .system
            .value_in("color.ink", "theme", "dark")
            .unwrap()
            .value,
        "#abcdef"
    );
    assert_eq!(
        library
            .system
            .default_tokens()
            .color("color.ink")
            .unwrap()
            .to_hex(),
        "#111111"
    );
    resolver["modifiers"]["theme"]["contexts"]["light"] = json!([{"$ref":DARK}]);
    fs::write(&file, resolver.to_string()).unwrap();
    assert!(preview().unwrap_err().contains("dedicated"));
}
