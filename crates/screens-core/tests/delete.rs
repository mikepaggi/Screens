//! Deleting screens, components and tokens, and what stops it.

use screens_core::Project;
use screens_core::edit::{self, Deletable, SectionChange, create_tokens, set_tokens};
use screens_core::model::Area;
use screens_core::validate::validate_project;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::Path;

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let dest = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &dest);
        } else {
            std::fs::copy(entry.path(), dest).unwrap();
        }
    }
}

fn starter() -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let starter = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/starter.screens");
    copy_dir(&starter, dir.path());
    let project = Project::open(dir.path()).unwrap();
    (dir, project)
}

fn delete(project: &mut Project, kind: Deletable, ids: &[&str]) -> Result<(), String> {
    let ids: BTreeSet<String> = ids.iter().map(|s| s.to_string()).collect();
    edit::delete(project, kind, &ids).map_err(|e| e.to_string())
}

fn read(project: &Project, file: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(project.root.join(file)).unwrap()).unwrap()
}

fn write(project: &mut Project, file: &str, doc: &Value) {
    std::fs::write(project.root.join(file), doc.to_string()).unwrap();
    *project = Project::open(&project.root).unwrap();
}

fn refused(result: Result<(), String>, whys: &[&str]) {
    let e = result.unwrap_err();
    for why in whys {
        assert!(e.contains(why), "{why}: {e}");
    }
}

fn copy(project: &mut Project, id: &str, area: Area) {
    let doc = edit::screen_from_copy(project, "home", id, id, area, None, None).unwrap();
    edit::write_new_screen(project, doc, area).unwrap();
}

#[test]
fn a_screen_goes_with_its_places_in_sections_and_the_order() {
    let (_dir, mut project) = starter();
    copy(&mut project, "extra", Area::Production);
    project.manifest.screens = vec!["extra".into(), "home".into()];
    project.save_manifest().unwrap();
    let change = SectionChange {
        name: Some("Flow".into()),
        add: vec!["extra".into(), "home".into()],
        ..Default::default()
    };
    edit::new_section(&mut project, Some("flow"), &change).unwrap();
    delete(&mut project, Deletable::Screen, &["extra"]).unwrap();
    for project in [&project, &Project::open(&project.root).unwrap()] {
        assert!(project.screen("extra").is_none());
        assert_eq!(project.manifest.screens, ["home"]);
        assert_eq!(project.sections["flow"].doc.screens.len(), 1);
        assert!(validate_project(project).is_empty());
    }
    assert!(!project.root.join("screens/extra.json").exists());
    refused(
        delete(&mut project, Deletable::Screen, &["extra"]),
        &["does not exist"],
    );
}

#[test]
fn a_screen_that_others_lead_to_stays() {
    let (_dir, mut project) = starter();
    copy(&mut project, "extra", Area::Production);
    let doc = edit::screen_from_copy(
        &project,
        "extra",
        "extra-b",
        "Idea",
        Area::Exploration,
        None,
        None,
    )
    .unwrap();
    edit::write_new_screen(&mut project, doc, Area::Exploration).unwrap();
    let mut home = read(&project, "screens/home.json");
    home["states"]["gone"] = json!({ "when": "It is gone.", "screen": "extra" });
    let layer = home["children"][0]["id"].as_str().unwrap().to_owned();
    home["behavior"]["layers"][&layer] = json!({ "goesTo": "extra" });
    write(&mut project, "screens/home.json", &home);
    refused(
        delete(&mut project, Deletable::Screen, &["extra"]),
        &[
            "explorations/extra-b.json explores `extra`",
            "state `gone` in screens/home.json",
            &format!("`{layer}` in screens/home.json goes to"),
        ],
    );
    assert!(project.root.join("screens/extra.json").exists());

    // Nothing leads to the exploration, and those that lead to each other go together.
    delete(&mut project, Deletable::Screen, &["extra-b"]).unwrap();
    copy(&mut project, "other", Area::Production);
    let mut other = read(&project, "screens/other.json");
    other["behavior"]["layers"][&layer] = json!({ "goesTo": "extra" });
    write(&mut project, "screens/other.json", &other);
    home["states"].as_object_mut().unwrap().remove("gone");
    home["behavior"]["layers"]
        .as_object_mut()
        .unwrap()
        .remove(&layer);
    write(&mut project, "screens/home.json", &home);
    delete(&mut project, Deletable::Screen, &["extra", "other"]).unwrap();
}

#[test]
fn a_component_stays_while_any_layout_or_slot_has_it() {
    let (_dir, mut project) = starter();
    refused(
        delete(&mut project, Deletable::Component, &["button"]),
        &["still in use", "is a `button`"],
    );
    let mut badge = read(&project, "components/button.json");
    badge["id"] = json!("badge");
    write(&mut project, "components/badge.json", &badge);
    // Used only where nothing is shown: at a breakpoint that doesn't exist.
    let before = read(&project, "screens/home.json");
    let mut home = before.clone();
    home["breakpoints"]["huge"] =
        json!({ "overrides": { "some-layer": { "component": "badge" } } });
    write(&mut project, "screens/home.json", &home);
    refused(
        delete(&mut project, Deletable::Component, &["badge"]),
        &["`some-layer` in screens/home.json is a `badge`"],
    );
    write(&mut project, "screens/home.json", &before);
    let group = read(&project, "components/list-group.json");
    let mut allows = group.clone();
    let slot = json!({ "node": group["root"]["id"], "allow": ["badge"] });
    allows["slots"] = json!({ "extra": slot });
    write(&mut project, "components/list-group.json", &allows);
    refused(
        delete(&mut project, Deletable::Component, &["badge"]),
        &["slot `extra` in components/list-group.json allows"],
    );
    write(&mut project, "components/list-group.json", &group);
    delete(&mut project, Deletable::Component, &["badge"]).unwrap();
    assert!(!project.root.join("components/badge.json").exists());
    assert!(!project.components.contains_key("badge"));
}

#[test]
fn a_file_that_cant_be_read_could_use_it() {
    let (_dir, mut project) = starter();
    copy(&mut project, "extra", Area::Production);
    std::fs::write(project.root.join("screens/broken.json"), "{").unwrap();
    project = Project::open(&project.root).unwrap();
    refused(
        delete(&mut project, Deletable::Screen, &["extra"]),
        &["can't be read", "broken.json"],
    );
}

#[test]
fn a_token_goes_from_every_mode_unless_it_is_used() {
    let (_dir, mut project) = starter();
    let base = "tokens/base.tokens.json";
    let dark = "tokens/color-mode/dark.tokens.json";
    let before = [base, dark].map(|f| std::fs::read(project.root.join(f)).unwrap());
    refused(
        delete(&mut project, Deletable::Token, &["color.text.primary"]),
        &[
            "still in use",
            "`style.color` of `title` in the screen `home`",
        ],
    );
    refused(
        delete(&mut project, Deletable::Token, &["color.blue.300"]),
        &["the token `color.accent.pressed` refers to"],
    );
    refused(
        delete(&mut project, Deletable::Token, &["color.gone"]),
        &["no token `color.gone`"],
    );
    let new = json!({ "color.note.surface": "{color.note.base}", "color.note.base": "#dcf5e4" });
    create_tokens(&mut project, &serde_json::from_value(new).unwrap()).unwrap();
    let values = json!({ "color.note.surface": "#14432a" });
    let values = serde_json::from_value(values).unwrap();
    edit::set_token_modes(&mut project, "color-mode", "dark", &values).unwrap();
    refused(
        delete(&mut project, Deletable::Token, &["color.note.base"]),
        &["the token `color.note.surface` refers to"],
    );
    let both = ["color.note.base", "color.note.surface"];
    delete(&mut project, Deletable::Token, &both).unwrap();
    // The files are as they were, so nothing moved and no empty group is left.
    for (file, before) in [base, dark].iter().zip(before) {
        let now = std::fs::read(project.root.join(file)).unwrap();
        assert_eq!(
            String::from_utf8(now).unwrap(),
            String::from_utf8(before).unwrap(),
            "{file}"
        );
    }
    assert!(validate_project(&project).is_empty());
}

#[test]
fn a_token_gets_another_value_and_keeps_the_rest() {
    let (_dir, mut project) = starter();
    let set = |project: &mut Project, tokens: Value| {
        let tokens = serde_json::from_value(tokens).unwrap();
        set_tokens(project, &tokens)
            .map(|_| ())
            .map_err(|e| e.to_string())
    };
    let new = json!({
        "color.note": { "$type": "color", "$value": "{color.blue.600}", "$description": "A note" },
    });
    create_tokens(&mut project, &serde_json::from_value(new).unwrap()).unwrap();
    // A raw value in place of an alias, and a size.
    set(
        &mut project,
        json!({ "color.note": "#ff0000", "space.md": 18 }),
    )
    .unwrap();
    let tokens = &project.tokens;
    assert_eq!(
        &tokens.color("color.note").unwrap().to_hex()[..7],
        "#ff0000"
    );
    assert_eq!(
        tokens.kind_of("color.note").unwrap().as_deref(),
        Some("color")
    );
    let note = tokens.get("color.note").unwrap();
    assert_eq!(note.description.as_deref(), Some("A note"));
    assert_eq!(tokens.dimension("space.md").unwrap(), 18.0);
    // A mode with a value of its own keeps it.
    let compact = project.modes.value_in("space.md", "density", "compact");
    assert!(compact.unwrap().value.to_string().contains("12"));

    let described =
        json!({ "color.note": { "$value": "{color.blue.400}", "$description": "New" } });
    set(&mut project, described).unwrap();
    let note = project.tokens.get("color.note").unwrap();
    assert_eq!(
        (note.value.as_str(), note.description.as_deref()),
        (Some("{color.blue.400}"), Some("New"))
    );

    for (path, value, why) in [
        ("color.gone", json!("#fff"), "create it first"),
        ("color.note", json!("greenish"), "not a CSS color"),
        ("color.note", json!(4), "must be a CSS color"),
        (
            "color.note",
            json!("{space.md}"),
            "`space.md` is a dimension",
        ),
        ("color.note", json!("{color.gone}"), "no token `color.gone`"),
        (
            "color.note",
            json!({ "$type": "number", "$value": 1 }),
            "is a color",
        ),
        ("color.note", json!(null), "delete it"),
    ] {
        refused(set(&mut project, json!({ path: value })), &[why]);
    }
    let around = set(&mut project, json!({ "color.blue.400": "{color.note}" }));
    refused(around, &["refers to itself"]);
}

#[test]
fn the_librarys_own_stay_and_show_again() {
    let dir = tempfile::tempdir().unwrap();
    let starter = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/starter.screens");
    copy_dir(&starter, &dir.path().join("system"));
    let app = dir.path().join("app");
    for sub in ["tokens", "screens"] {
        std::fs::create_dir_all(app.join(sub)).unwrap();
    }
    let put = |file: &str, doc: Value| std::fs::write(app.join(file), doc.to_string()).unwrap();
    put(
        "screens.json",
        json!({ "format": "screens/0", "name": "App", "libraries": [{ "path": "../system" }] }),
    );
    put(
        "tokens/own.tokens.json",
        json!({ "space": { "md": { "$type": "dimension", "$value": { "value": 20, "unit": "px" } } } }),
    );
    let mut project = Project::open(&app).unwrap();
    assert_eq!(project.tokens.dimension("space.md").unwrap(), 20.0);
    refused(
        delete(&mut project, Deletable::Component, &["button"]),
        &["the library's"],
    );
    refused(
        delete(&mut project, Deletable::Token, &["space.xs"]),
        &["the library's"],
    );
    let values = serde_json::from_value(json!({ "space.xs": 2 })).unwrap();
    assert!(set_tokens(&mut project, &values).is_err());
    // The library's components use it, but get the library's value again.
    delete(&mut project, Deletable::Token, &["space.md"]).unwrap();
    assert_eq!(project.tokens.dimension("space.md").unwrap(), 16.0);
}
