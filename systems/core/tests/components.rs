use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};
use systems_core::{
    components::{Component, read},
    modes::open_library,
};

fn sample() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/cards")
}

#[test]
fn standalone_contract_keeps_raw_references_and_binding_names() {
    let root = sample();
    assert!(!root.join("screens.json").exists());
    let library = read(&root).unwrap();
    let card = &library["card"].component;
    assert_eq!(card.root["children"][0]["component"], "icon");
    assert_eq!(card.root["children"][0]["props"]["file"], "{props.icon}");
    assert_eq!(library["icon"].component.root["src"], "{props.file}");
    assert_eq!(card.root["fill"], "{color.surface}");
    let tokens = open_library(&root, "breakpoint")
        .unwrap()
        .system
        .default_tokens();
    assert_eq!(tokens.color("color.surface").unwrap().to_hex(), "#14532d");
    assert_eq!(card.variants["size"]["compact"]["surface"]["height"], 48);
    assert_eq!(card.states["hover"].overrides["surface"]["radius"], 12);
    assert_eq!(card.code["react"].props["icon"], "iconSrc");
    for item in library.values() {
        let original: Value =
            serde_json::from_slice(&fs::read(root.join(&item.file)).unwrap()).unwrap();
        assert_eq!(serde_json::to_value(&item.component).unwrap(), original);
    }
}

#[test]
fn a_component_only_library_needs_no_project_or_image_decoder() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join("components")).unwrap();
    let file = root.join("components/icon.json");
    let original = fs::read(sample().join("components/icon.json")).unwrap();
    fs::write(&file, &original).unwrap();
    for _ in 0..2 {
        let library = read(root).unwrap();
        let icon = &library["icon"].component;
        let props = icon.given_props(None);
        let image = props["file"].as_str().unwrap();
        assert_eq!(image, "assets/mark.svg");
        assert!(!root.join(image).exists());
        assert_eq!(fs::read(&file).unwrap(), original);
        assert_eq!(fs::read_dir(root).unwrap().count(), 1);
    }
}

#[test]
fn wrong_types_unknown_names_and_missing_required_values_are_distinct() {
    let definition = json!({"format":"screens/0","id":"sample","name":"Sample",
        "root":{"id":"frame","type":"frame"},
        "props":{"label":{"type":"string"},"active":{"type":"boolean","default":false},
                 "count":{"type":"number","default":1}}});
    let comp: Component = serde_json::from_value(definition).unwrap();
    let input = json!({"active":"yes","count":false,"other":2});
    let issues = comp.check_props(input.as_object());
    assert_eq!(
        issues
            .iter()
            .map(|i| (i.code, i.prop.as_str()))
            .collect::<Vec<_>>(),
        [
            ("bad-prop", "active"),
            ("bad-prop", "count"),
            ("unknown-prop", "other"),
            ("missing-prop", "label")
        ]
    );
    let good = json!({"label":"Save","count":2});
    assert!(comp.check_props(good.as_object()).is_empty());
    assert_eq!(
        comp.given_props(good.as_object()),
        json!({"label":"Save","count":2,"active":false})
            .as_object()
            .unwrap()
            .clone()
    );
}

#[test]
fn invalid_documents_and_duplicate_ids_identify_source_files() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir(root.join("components")).unwrap();
    let file = root.join("components/other.json");
    fs::write(&file, "{").unwrap();
    assert!(read(root).unwrap_err().to_string().contains("other.json"));
    let mut card: Value =
        serde_json::from_slice(&fs::read(sample().join("components/card.json")).unwrap()).unwrap();
    card["props"]["size"]["default"] = json!("giant");
    fs::write(&file, card.to_string()).unwrap();
    let message = read(root).unwrap_err().to_string();
    assert!(
        message.contains("invalid default") && message.contains("size"),
        "{message}"
    );
    fs::copy(sample().join("components/icon.json"), &file).unwrap();
    fs::copy(&file, root.join("components/icon.json")).unwrap();
    let message = read(root).unwrap_err().to_string();
    for word in ["duplicate", "icon.json", "other.json"] {
        assert!(message.contains(word), "{message}");
    }
}
