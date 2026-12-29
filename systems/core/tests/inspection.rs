use serde_json::{Value, json};
use std::{fs, path::Path};
use systems_core::components::{Contract, inspect};

fn sample() -> tempfile::TempDir {
    let temp = tempfile::tempdir().unwrap();
    for dir in ["components", "assets", "tokens"] {
        let out = temp.path().join(dir);
        fs::create_dir(&out).unwrap();
        for item in fs::read_dir(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../examples/cards")
                .join(dir),
        )
        .unwrap()
        {
            let file = item.unwrap();
            fs::copy(file.path(), out.join(file.file_name())).unwrap();
        }
    }
    temp
}

fn card() -> Value {
    serde_json::from_str(include_str!("../../examples/cards/components/card.json")).unwrap()
}

fn write(root: &Path, path: &str, value: &Value) {
    fs::write(root.join(path), value.to_string()).unwrap();
}

fn contract(root: &Path) -> Value {
    serde_json::to_value(inspect(root).unwrap().contract().unwrap()).unwrap()
}

#[test]
fn stable_public_contract_does_not_publish_private_layout_or_file_locations() {
    let dir = sample();
    let root = dir.path();
    let original = contract(root);
    assert_eq!(
        original,
        serde_json::from_str::<Value>(include_str!("../../examples/cards/contract.json")).unwrap()
    );
    assert_eq!(
        Contract::schema(),
        serde_json::from_str::<Value>(include_str!("../../contract.schema.json")).unwrap()
    );
    let _: Contract = serde_json::from_value(original.clone()).unwrap();
    let mut unknown = original.clone();
    unknown["version"] = json!("2");
    assert!(serde_json::from_value::<Contract>(unknown).is_err());
    let mut doc = card();
    doc["root"]["width"] = json!(900);
    doc["root"]["children"][0]["id"] = json!("new-private-id");
    doc["states"]["hover"]["overrides"]["surface"]["radius"] = json!(18);
    doc["code"]["react"]["source"] = json!("private/path.tsx");
    doc["props"]["size"]["options"] = json!(["compact", "regular"]);
    write(root, "components/card.json", &doc);
    assert_eq!(contract(root), original);
    let baseline: Contract = serde_json::from_value(original.clone()).unwrap();
    let proposed = inspect(root).unwrap().contract().unwrap();
    assert!(baseline.compare(&proposed).unwrap().changes.is_empty());
    for text in [
        "badge",
        "surface",
        "mark.svg",
        "private",
        "children",
        "overrides",
    ] {
        assert!(!original.to_string().contains(text));
    }
    assert_eq!(
        original["components"]["card"]["props"]["icon"],
        json!({"type":"string","image":true,"required":false,"options":[]})
    );
}

#[test]
fn library_dependencies_and_consumer_requirements_are_distinct() {
    let dir = sample();
    let root = dir.path();
    let mut doc = card();
    doc["slots"] = json!({"actions":{"node":"surface","max":2,"allow":["icon"]}});
    doc["props"]["title"] = json!({"type":"string","default":null});
    doc["root"]["fill"] = json!("{color.project}");
    doc["root"]["a11y"] = json!({"label":"{strings.checkout}"});
    write(root, "components/card.json", &doc);
    write(
        root,
        "components/page.json",
        &json!({"format":"screens/0","id":"page","name":"Page","root":{"id":"item","type":"instance","component":"card","props":{"title":"A"}}}),
    );
    fs::write(root.join("assets/Test.otf"), []).unwrap();
    let report = inspect(root).unwrap();
    assert!(report.valid, "{:?}", report.diagnostics);
    assert_eq!(report.diagnostics.len(), 2);
    assert!(
        report
            .diagnostics
            .iter()
            .all(|d| d.severity == "consumer" && d.component == "card")
    );
    assert!(report.fonts.contains("assets/Test.otf"));
    assert!(report.components["icon"].used_by.contains("page"));
    assert!(report.components["page"].dependencies.contains("icon"));
    assert!(!report.components["page"].uses.contains("icon"));
    let public = contract(root);
    let c = &public["components"]["card"];
    assert_eq!(c["slots"]["actions"], json!({"allow":["icon"],"max":2}));
    assert_eq!(c["props"]["title"]["required"], true);
    assert!(c["props"]["title"].get("default").is_none());
}

#[test]
fn rejects_ambiguous_mappings_invalid_slots_and_patches() {
    let dir = sample();
    let mut doc = card();
    doc["code"]["react"]["props"]["icon"] = json!("size");
    doc["slots"] = json!({"actions":{"node":"badge","max":0}});
    doc["variants"]["size"]["huge"] = json!({"missing":{"fill":"#ffffff"}});
    doc["root"]["children"][0]["props"]["unknown"] = json!("x");
    write(dir.path(), "components/card.json", &doc);
    let report = inspect(dir.path()).unwrap();
    for code in [
        "code-binding",
        "slot",
        "patch-target",
        "variant",
        "unknown-prop",
    ] {
        assert!(
            report.diagnostics.iter().any(|d| d.code == code),
            "{code}: {:?}",
            report.diagnostics
        );
    }
    assert!(!report.valid);
    assert!(report.contract().is_err());
}

#[test]
fn cycles_unknown_components_and_duplicate_nodes_terminate_with_findings() {
    let dir = sample();
    let mut doc = card();
    doc["root"]["children"] = json!([{"id":"a","type":"instance","component":"card"},{"id":"a","type":"instance","component":"missing"}]);
    write(dir.path(), "components/card.json", &doc);
    let report = inspect(dir.path()).unwrap();
    for code in ["node-id", "component-cycle", "unknown-component"] {
        assert!(report.diagnostics.iter().any(|d| d.code == code));
    }
}

#[test]
fn tracks_images_in_overrides_forwarded_props_and_mode_specific_tokens() {
    let dir = sample();
    let root = dir.path();
    let mut doc = card();
    doc["states"]["hover"]["overrides"]["badge"] = json!({"props":{"file":"assets/hover.svg"}});
    doc["variants"]["size"]["compact"]["badge"] = json!({"props":{"file":"assets/compact.svg"}});
    doc["props"]["icon"]["default"] = json!("{image.logo}");
    write(root, "components/card.json", &doc);
    write(
        root,
        "tokens/theme.resolver.json",
        &serde_json::from_str(include_str!(
            "../../examples/acme/tokens/theme.resolver.json"
        ))
        .unwrap(),
    );
    write(
        root,
        "tokens/base.tokens.json",
        &json!({"image":{"logo":{"$type":"file","$value":"assets/mark.svg"}}}),
    );
    write(
        root,
        "tokens/dark.tokens.json",
        &json!({"image":{"logo":{"$type":"file","$value":"assets/dark.svg"}}}),
    );
    let report = inspect(root).unwrap();
    for name in ["dark", "hover", "compact"] {
        assert!(
            report.diagnostics.iter().any(|d| d.code == "image-missing"
                && d.component == "card"
                && d.message.contains(name)),
            "{:?}",
            report.diagnostics
        );
    }
    assert!(
        report.components["card"]
            .references
            .iter()
            .any(|r| r.field == "props.icon.default" && r.value == "assets/mark.svg")
    );
}

#[cfg(unix)]
#[test]
fn consumer_assets_cannot_satisfy_library_paths_through_links() {
    let dir = sample();
    let app = tempfile::tempdir().unwrap();
    fs::create_dir(app.path().join("assets")).unwrap();
    let mark = dir.path().join("assets/mark.svg");
    let external = app.path().join("assets/mark.svg");
    fs::copy(&mark, &external).unwrap();
    fs::remove_file(&mark).unwrap();
    std::os::unix::fs::symlink(&external, &mark).unwrap();
    assert!(!inspect(dir.path()).unwrap().valid);
    std::os::unix::fs::symlink(&external, dir.path().join("tokens/external.tokens.json")).unwrap();
    assert!(inspect(dir.path()).is_err());
}
