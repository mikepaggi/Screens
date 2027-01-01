//! Props with a dot in their name, such as `icon.size`: a field such as
//! `props.icon.size` names that one prop, not `size` inside `icon`.

use screens_core::Project;
use screens_core::edit::{
    At, ComponentText, Look, extract_component_string, extract_string, replaced_reference,
    replaced_string, set_component_field, set_field, set_field_at, set_look_field,
};
use screens_core::validate::validate_project;
use serde_json::{Value, json};
use std::path::Path;

fn write(root: &Path, path: &str, doc: Value) {
    let file = root.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, doc.to_string()).unwrap();
}

fn read(project: &Project, path: &str) -> Value {
    let text = std::fs::read_to_string(project.root.join(path)).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn project() -> (tempfile::TempDir, Project) {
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
        json!({ "breakpoint": { "$type": "dimension", "wide": { "$value": 768 } } }),
    );
    write(
        root,
        "components/chip.json",
        json!({
            "format": "screens/0", "id": "chip", "name": "Chip",
            "props": {
                "icon.size": { "type": "number", "default": 16 },
                "label.text": { "type": "string", "default": "Chip" }
            },
            "root": { "id": "chip", "type": "text", "text": "{props.label.text}" }
        }),
    );
    write(
        root,
        "components/card.json",
        json!({
            "format": "screens/0", "id": "card", "name": "Card",
            "props": { "title": { "type": "string", "default": "Card" } },
            "root": { "id": "card", "type": "frame", "layout": { "direction": "column" }, "children": [
                { "id": "plain", "type": "instance", "component": "chip", "props": { "label.text": "Plain" } },
                { "id": "bound", "type": "instance", "component": "chip", "props": { "label.text": "{props.title}" } }
            ] }
        }),
    );
    write(
        root,
        "screens/home.json",
        json!({
            "format": "screens/0", "id": "home", "name": "Home", "width": 400, "height": 800,
            "children": [{ "id": "a", "type": "instance", "component": "chip", "x": 0, "y": 0 }],
            "states": { "busy": {} }
        }),
    );
    let project = Project::open(root).unwrap();
    (dir, project)
}

fn no_unknown_props(project: &Project) {
    let found = validate_project(project);
    assert!(found.iter().all(|d| d.code != "unknown-prop"), "{found:?}");
}

#[test]
fn a_screen_sets_and_removes_one() {
    let (_dir, mut p) = project();
    set_field(&mut p, "home", "a", "props.icon.size", json!(24)).unwrap();
    set_field(&mut p, "home", "a", "props.label.text", json!("Hi")).unwrap();
    let props = |p: &Project| read(p, "screens/home.json")["children"][0]["props"].clone();
    assert_eq!(props(&p), json!({ "icon.size": 24, "label.text": "Hi" }));
    no_unknown_props(&p);
    set_field(&mut p, "home", "a", "props.icon.size", Value::Null).unwrap();
    assert_eq!(props(&p), json!({ "label.text": "Hi" }));
}

#[test]
fn a_breakpoint_and_a_state_change_one() {
    for (at, place) in [
        (At::Breakpoint("wide"), "/breakpoints/wide"),
        (At::State("busy"), "/states/busy"),
    ] {
        let (_dir, mut p) = project();
        let mut set = |value| set_field_at(&mut p, "home", "a", "props.icon.size", value, at);
        set(json!(32)).unwrap();
        let change = format!("{place}/overrides/a");
        assert_eq!(
            read(&p, "screens/home.json").pointer(&change),
            Some(&json!({ "props": { "icon.size": 32 } }))
        );
        no_unknown_props(&p);
        set_field_at(&mut p, "home", "a", "props.icon.size", Value::Null, at).unwrap();
        assert_eq!(read(&p, "screens/home.json").pointer(&change), None);
    }
}

#[test]
fn a_component_and_its_looks_change_one() {
    let (_dir, mut p) = project();
    set_component_field(&mut p, "card", "plain", "props.icon.size", json!(20)).unwrap();
    let look = || Look {
        component: "card",
        name: "hover",
        variant: None,
    };
    set_look_field(&mut p, look(), "plain", "props.icon.size", Some(json!(28))).unwrap();
    let card = read(&p, "components/card.json");
    assert_eq!(card["root"]["children"][0]["props"]["icon.size"], 20);
    assert_eq!(
        card["states"]["hover"]["overrides"]["plain"],
        json!({ "props": { "icon.size": 28 } })
    );
    no_unknown_props(&p);
    set_look_field(&mut p, look(), "plain", "props.icon.size", None).unwrap();
    assert_eq!(read(&p, "components/card.json").get("states"), None);
}

#[test]
fn text_in_one_becomes_a_string() {
    let (_dir, mut p) = project();
    let field = "props.label.text";
    set_field(&mut p, "home", "a", field, json!("Hello")).unwrap();
    extract_string(&mut p, "home", "a", field, "home.hello", At::Base).unwrap();
    assert_eq!(
        read(&p, "screens/home.json")["children"][0]["props"],
        json!({ "label.text": "{strings.home.hello}" })
    );
    assert_eq!(
        replaced_string(&p, "home", "a", field, &json!("Typed"), At::Base).as_deref(),
        Some("{strings.home.hello}")
    );
    let layer = ComponentText::Layer {
        node: "plain",
        field,
    };
    extract_component_string(&mut p, "card", layer, "card.plain").unwrap();
    assert_eq!(
        read(&p, "components/card.json")["root"]["children"][0]["props"],
        json!({ "label.text": "{strings.card.plain}" })
    );
    assert_eq!(
        replaced_reference(&p, "card", "bound", field, &json!("Typed")).as_deref(),
        Some("{props.title}")
    );
}
