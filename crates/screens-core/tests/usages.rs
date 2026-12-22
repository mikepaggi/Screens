//! Where a component is used.

use screens_core::Project;
use screens_core::usages::component_usages;
use serde_json::{Value as Json, json};

/// A project with the breakpoints `md` and `lg`, and these files.
fn project(files: &[(&str, Json)]) -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let write = |rel: &str, v: &Json| {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, v.to_string()).unwrap();
    };
    write(
        "screens.json",
        &json!({ "format": "screens/0", "name": "T", "screens": ["z", "a"] }),
    );
    write(
        "tokens/base.tokens.json",
        &json!({ "breakpoint": { "$type": "dimension", "md": { "$value": 768 }, "lg": { "$value": 1024 } } }),
    );
    for (path, doc) in files {
        write(path, doc);
    }
    let project = Project::open(dir.path()).unwrap();
    assert!(
        project.load_diagnostics.is_empty(),
        "{:?}",
        project.load_diagnostics
    );
    (dir, project)
}

fn screen(id: &str, children: Json) -> Json {
    json!({ "format": "screens/0", "id": id, "name": id.to_uppercase(), "width": 390, "height": 800, "children": children })
}

fn component(id: &str, children: Json) -> Json {
    json!({ "format": "screens/0", "id": id, "name": id.to_uppercase(), "root": { "id": id, "type": "frame", "children": children } })
}

fn instance(id: &str, component: &str) -> Json {
    json!({ "id": id, "type": "instance", "component": component })
}

fn uses(project: &Project, component: &str) -> Json {
    serde_json::to_value(component_usages(project, component).unwrap()).unwrap()
}

#[test]
fn direct_and_through_other_components() {
    let (_dir, p) = project(&[
        ("components/button.json", component("button", json!([]))),
        (
            "components/card.json",
            component(
                "card",
                json!([instance("ok", "button"), instance("no", "button")]),
            ),
        ),
        (
            "components/panel.json",
            component("panel", json!([instance("c", "card")])),
        ),
        ("components/lonely.json", component("lonely", json!([]))),
        (
            "screens/a.json",
            screen(
                "a",
                json!([{ "id": "f", "type": "frame", "children": [
                    { "id": "go", "type": "instance", "name": "Go", "component": "button" }
                ]}]),
            ),
        ),
        (
            "screens/z.json",
            screen(
                "z",
                json!([
                    instance("p", "panel"),
                    instance("b", "button"),
                    instance("l", "lonely")
                ]),
            ),
        ),
        (
            "templates/t.json",
            screen("t", json!([instance("c", "card")])),
        ),
    ]);
    // Screens are in screen order, layers in layer order. A layer is listed
    // once, however many are inside it.
    assert_eq!(
        uses(&p, "button"),
        json!([
            { "in": "screen", "id": "z", "name": "Z", "layers": [{ "id": "p", "through": "panel" }, { "id": "b" }] },
            { "in": "screen", "id": "a", "name": "A", "layers": [{ "id": "go", "name": "Go" }] },
            { "in": "component", "id": "card", "name": "CARD", "layers": [{ "id": "ok" }, { "id": "no" }] },
            { "in": "component", "id": "panel", "name": "PANEL", "layers": [{ "id": "c", "through": "card" }] },
            { "in": "template", "id": "t", "name": "T", "layers": [{ "id": "c", "through": "card" }] },
        ])
    );
}

#[test]
fn unused_and_unknown() {
    let (_dir, p) = project(&[
        ("components/button.json", component("button", json!([]))),
        (
            "screens/a.json",
            screen("a", json!([instance("x", "ghost")])),
        ),
    ]);
    assert_eq!(uses(&p, "button"), json!([]));
    // Also when a layer still refers to it.
    assert_eq!(
        component_usages(&p, "ghost").unwrap_err().to_string(),
        "component `ghost` does not exist"
    );
}

#[test]
fn breakpoints_hide_and_swap() {
    let mut a = screen(
        "a",
        json!([
            instance("swapped", "button"),
            { "id": "bar", "type": "frame", "visible": false, "children": [instance("wide", "button")] },
            instance("always", "button"),
        ]),
    );
    a["breakpoints"] = json!({
        "lg": { "overrides": { "swapped": { "component": "card" } } },
        "md": { "overrides": { "swapped": { "component": "link" }, "bar": { "visible": true } } },
        // Not in the design system, so never shown.
        "huge": { "overrides": { "always": { "visible": false } } },
    });
    let (_dir, p) = project(&[
        ("components/button.json", component("button", json!([]))),
        ("components/link.json", component("link", json!([]))),
        (
            "components/card.json",
            component("card", json!([instance("ok", "button")])),
        ),
        ("templates/t.json", {
            let mut t = a.clone();
            t["id"] = json!("t");
            t
        }),
        ("screens/a.json", a),
    ]);
    let layers = json!([
        { "id": "swapped", "at": [null] },
        { "id": "swapped", "through": "card", "at": ["lg"] },
        { "id": "wide", "hiddenAt": [null] },
        { "id": "always" },
    ]);
    let found = uses(&p, "button");
    assert_eq!(found[0]["layers"], layers);
    assert_eq!(found[2]["in"], "template");
    assert_eq!(found[2]["layers"], layers);
    assert_eq!(
        uses(&p, "link")[0]["layers"],
        json!([{ "id": "swapped", "at": ["md"] }])
    );
}

#[test]
fn variants_and_props_hide_and_swap() {
    let mut card = component(
        "card",
        json!([
            instance("action", "button"),
            instance("icon", "{props.icon}")
        ]),
    );
    card["props"] = json!({
        "kind": { "type": "enum", "default": "full", "options": ["full", "plain", "linked"] },
        "icon": { "type": "enum", "default": "star", "options": ["star", "moon"] },
    });
    card["variants"] = json!({ "kind": {
        "plain": { "action": { "visible": false } },
        "linked": { "action": { "component": "link" } },
    }});
    let placed = |id: &str, props: Json| json!({ "id": id, "type": "instance", "component": "card", "props": props });
    let (_dir, p) = project(&[
        ("components/button.json", component("button", json!([]))),
        ("components/link.json", component("link", json!([]))),
        ("components/moon.json", component("moon", json!([]))),
        ("components/star.json", component("star", json!([]))),
        ("components/card.json", card),
        (
            "screens/a.json",
            screen(
                "a",
                json!([
                    placed("full", json!({})),
                    placed("plain", json!({ "kind": "plain" })),
                    placed("linked", json!({ "kind": "linked", "icon": "moon" })),
                ]),
            ),
        ),
    ]);
    // Each instance counts with the props it has.
    let found = uses(&p, "button");
    assert_eq!(
        found[0]["layers"],
        json!([
            { "id": "full", "through": "card" },
            { "id": "plain", "through": "card", "hiddenAt": [null] },
        ])
    );
    assert_eq!(
        found[1]["layers"],
        json!([{ "id": "action", "at": [null, "icon=moon", "kind=plain"], "hiddenAt": ["kind=plain"] }])
    );
    let found = uses(&p, "moon");
    assert_eq!(
        found[0]["layers"],
        json!([{ "id": "linked", "through": "card" }])
    );
    assert_eq!(
        found[1]["layers"],
        json!([{ "id": "icon", "at": ["icon=moon"] }])
    );
}

/// An instance's own `visible` replaces its component's.
#[test]
fn a_component_can_hide_itself() {
    let mut tip = component("tip", json!([]));
    tip["root"]["visible"] = json!(false);
    let mut shown = instance("shown", "tip");
    shown["visible"] = json!(true);
    let (_dir, p) = project(&[
        ("components/tip.json", tip),
        (
            "screens/a.json",
            screen("a", json!([instance("gone", "tip"), shown])),
        ),
    ]);
    assert_eq!(
        uses(&p, "tip")[0]["layers"],
        json!([{ "id": "gone", "hiddenAt": [null] }, { "id": "shown" }])
    );
}

#[test]
fn components_that_use_each_other() {
    let (_dir, p) = project(&[
        (
            "components/a.json",
            component("a", json!([instance("b1", "b"), instance("b2", "b")])),
        ),
        (
            "components/b.json",
            component("b", json!([instance("a1", "a"), instance("a2", "a")])),
        ),
        (
            "components/me.json",
            component("me", json!([instance("again", "me")])),
        ),
        ("components/other.json", component("other", json!([]))),
        ("screens/a.json", screen("a", json!([instance("x", "b")]))),
    ]);
    assert_eq!(
        uses(&p, "a"),
        json!([
            { "in": "screen", "id": "a", "name": "A", "layers": [{ "id": "x", "through": "b" }] },
            { "in": "component", "id": "a", "name": "A", "layers": [{ "id": "b1", "through": "b" }, { "id": "b2", "through": "b" }] },
            { "in": "component", "id": "b", "name": "B", "layers": [{ "id": "a1" }, { "id": "a2" }] },
        ])
    );
    assert_eq!(uses(&p, "me")[0]["layers"], json!([{ "id": "again" }]));
    // Looking for something that is not in the circle ends too.
    assert_eq!(uses(&p, "other"), json!([]));
}
