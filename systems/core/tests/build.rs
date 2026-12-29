use serde_json::{Value, json};
use std::{fs, path::Path};
use systems_core::build::build;

fn library() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("tokens")).unwrap();
    fs::write(
        dir.path().join("tokens/base.tokens.json"),
        json!({
            "size":{"big":{"$type":"dimension","$value":12}},
            "alias":{"$value":"{size.big}"}
        })
        .to_string(),
    )
    .unwrap();
    dir
}

fn configure(root: &Path, targets: Value) {
    fs::write(
        root.join("systems.build.json"),
        json!({"version":1,"targets":targets}).to_string(),
    )
    .unwrap();
}

#[test]
fn default_build_resolves_and_repeat_build_skips_unchanged_files() {
    let dir = library();
    let root = dir.path();
    let preview = build(root, None, None, true).unwrap();
    assert!(!root.join("dist").exists());
    let written = build(root, None, None, false).unwrap();
    assert_eq!(written, preview);
    assert_eq!(written[0].file, "dist/tokens.json");
    assert_eq!(
        written[0].content,
        "{\n  \"alias\": 12,\n  \"size.big\": 12\n}\n"
    );
    assert_eq!(
        fs::read_to_string(root.join("dist/tokens.json")).unwrap(),
        written[0].content
    );
    assert!(!build(root, None, None, false).unwrap()[0].changed);
}

#[test]
fn ordered_inputs_override_discovery_and_transform_references() {
    let dir = library();
    let root = dir.path();
    fs::write(root.join("tokens/broken.resolver.json"), "invalid").unwrap();
    fs::write(
        root.join("tokens/a.tokens.json"),
        json!({"size":{"big":{"$type":"dimension","$value":16}}}).to_string(),
    )
    .unwrap();
    let cfg = json!({"version":1,"files":["tokens/base.tokens.json","tokens/a.tokens.json"],
    "targets":[
        {"name":"data","format":"json","file":"dist/a.json","naming":"snake","prefix":"app_","aliases":"preserve"},
        {"name":"web","format":"css","file":"dist/a.css","include":["alias"]}
    ]});
    fs::write(root.join("custom.json"), cfg.to_string()).unwrap();
    let outputs = build(root, Some("custom.json"), None, true).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&outputs[0].content).unwrap(),
        json!({"app_alias":"{app_size_big}","app_size_big":16})
    );
    assert_eq!(outputs[1].content, ":root {\n  --alias: 16px;\n}\n");
}

#[test]
fn errors_in_later_targets_never_write_earlier_outputs() {
    let dir = library();
    let root = dir.path();
    let first = json!({"name":"one","format":"json","file":"dist/a.json"});
    let second = json!({"name":"two","format":"css","file":"dist/b.css"});
    for (key, value) in [
        ("name", json!("one")),
        ("format", json!("xml")),
        ("file", json!("dist/../tokens/base.css")),
        ("file", json!("dist/sub/../../evil.css")),
        ("modes", json!({"theme":"dark"})),
        ("unknown", json!(true)),
        ("prefix", json!("bad!")),
        ("naming", json!("path")),
        ("include", json!(["missing"])),
        ("aliases", json!("other")),
    ] {
        let mut invalid = second.clone();
        invalid[key] = value;
        configure(root, json!([first, invalid]));
        assert!(build(root, None, Some("one"), false).is_err(), "{invalid}");
        assert!(!root.join("dist").exists());
    }
    for file in [
        "tokens/base.tokens.json",
        "dist/A.json",
        "../other.json",
        "systems.build.json",
    ] {
        configure(
            root,
            json!([first,{"name":"two","format":"json","file":file}]),
        );
        assert!(build(root, None, None, false).is_err());
        assert!(!root.join("dist").exists());
    }
    configure(root, json!([first, second]));
    assert!(build(root, None, Some("typo"), false).is_err());
    assert!(build(root, Some("../other.json"), None, false).is_err());
    assert!(build(root, Some("missing.json"), None, false).is_err());
    assert!(!root.join("dist").exists());
}

#[test]
fn transformed_collisions_and_dangling_aliases_are_errors() {
    let dir = library();
    let root = dir.path();
    configure(
        root,
        json!([{"name":"web","format":"css","file":"dist/a.css","include":["alias"],"aliases":"preserve"}]),
    );
    assert!(build(root, None, None, false).is_err());
    fs::write(
        root.join("tokens/other.tokens.json"),
        json!({"size-big":{"$type":"dimension","$value":18}}).to_string(),
    )
    .unwrap();
    configure(
        root,
        json!([{"name":"web","format":"css","file":"dist/a.css"}]),
    );
    assert!(build(root, None, None, false).is_err());
    assert!(!root.join("dist").exists());
}

#[cfg(unix)]
#[test]
fn linked_outputs_cannot_replace_inputs() {
    use std::os::unix::fs::symlink;
    let dir = library();
    let root = dir.path();
    symlink("tokens", root.join("dist")).unwrap();
    assert!(build(root, None, None, false).is_err());
    assert!(!root.join("tokens/tokens.json").exists());
    fs::remove_file(root.join("dist")).unwrap();
    fs::create_dir(root.join("dist")).unwrap();
    symlink("../tokens/base.tokens.json", root.join("dist/tokens.json")).unwrap();
    assert!(build(root, None, None, false).is_err());
}

#[test]
fn invalid_config_does_not_fall_back_to_the_default_build() {
    let dir = library();
    let root = dir.path();
    let cfg = json!({"version":1,"targets":[{"name":"one","format":"json","file":"dist/a.json"}]});
    for (key, value) in [
        ("version", json!(2)),
        ("targets", json!([])),
        ("files", json!([])),
        ("files", json!(["../base.tokens.json"])),
        ("resolver", json!("tokens/missing.resolver.json")),
        ("unexpected", json!(true)),
    ] {
        let mut invalid = cfg.clone();
        invalid[key] = value;
        fs::write(root.join("systems.build.json"), invalid.to_string()).unwrap();
        assert!(build(root, None, None, false).is_err(), "{invalid}");
        assert!(!root.join("dist").exists());
    }
    let mut mixed = cfg;
    mixed["files"] = json!(["tokens/base.tokens.json"]);
    mixed["resolver"] = json!("tokens/theme.resolver.json");
    fs::write(root.join("systems.build.json"), mixed.to_string()).unwrap();
    assert!(build(root, None, None, false).is_err());
    assert!(!root.join("dist").exists());
}
