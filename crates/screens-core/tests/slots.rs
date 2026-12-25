//! Component slots: layers an instance puts inside its component.

use screens_core::a11y::accessibility_tree;
use screens_core::edit::{self, EditError};
use screens_core::model::Node;
use screens_core::resolve::{EstimateMeasurer, ResolvedNode, ResolvedScreen, resolve_screen_at};
use screens_core::usages::component_usages;
use screens_core::validate::{validate_component, validate_screen};
use screens_core::{Diagnostic, Direction, Project};
use serde_json::{Value as Json, json};

/// A card with two slots: `body`, a column with default content, and
/// `actions`, a row for up to two buttons. `panel` passes its own slot on to
/// the card's body, and `box` is a slot as a whole, without auto layout.
fn project(children: Json, breakpoints: Json) -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let write = |rel: &str, v: Json| {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, v.to_string()).unwrap();
    };
    write(
        "screens.json",
        json!({ "format": "screens/0", "name": "T" }),
    );
    write(
        "tokens/base.tokens.json",
        json!({ "breakpoint": { "$type": "dimension", "md": { "$value": 768 } } }),
    );
    let component = |id: &str, slots: Json, root: Json| json!({ "format": "screens/0", "id": id, "name": id, "slots": slots, "root": root });
    write(
        "components/button.json",
        json!({ "format": "screens/0", "id": "button", "name": "Button",
            "props": { "label": { "type": "string", "default": "Go" } },
            "root": { "id": "button", "type": "frame", "width": 80, "height": 44, "a11y": { "role": "button" },
                "children": [{ "id": "label", "type": "text", "text": "{props.label}" }] } }),
    );
    write(
        "components/card.json",
        component(
            "card",
            json!({
                "body": { "node": "content" },
                "actions": { "node": "actions", "allow": ["button"], "max": 2 },
            }),
            json!({ "id": "card", "type": "frame", "width": 300, "layout": { "direction": "column", "gap": 10, "padding": 20 }, "children": [
                { "id": "content", "type": "frame", "width": "fill", "layout": { "direction": "column" }, "children": [
                    { "id": "empty", "type": "text", "text": "Nothing here" }, instance("more", "button"),
                ] },
                { "id": "actions", "type": "frame", "layout": { "direction": "row", "gap": 8 } },
            ] }),
        ),
    );
    write(
        "components/panel.json",
        json!({ "format": "screens/0", "id": "panel", "name": "Panel",
            "props": { "title": { "type": "string", "default": "Hi" } },
            "slots": { "content": { "node": "inner" } },
            "root": { "id": "panel", "type": "frame", "layout": { "direction": "column" }, "children": [
                { "id": "c", "type": "instance", "component": "card", "children": [
                    { "id": "heading", "slot": "body", "type": "text", "text": "{props.title}" },
                    { "id": "inner", "slot": "body", "type": "frame", "layout": { "direction": "column" } },
                ] },
            ] } }),
    );
    write(
        "components/box.json",
        component(
            "box",
            json!({ "content": { "node": "box" } }),
            json!({ "id": "box", "type": "frame", "width": 200, "height": 200 }),
        ),
    );
    write(
        "screens/s.json",
        json!({ "format": "screens/0", "id": "s", "name": "S", "width": 400, "height": 600, "children": children, "breakpoints": breakpoints }),
    );
    let project = Project::open(dir.path()).unwrap();
    assert!(
        project.load_diagnostics.is_empty(),
        "{:?}",
        project.load_diagnostics
    );
    (dir, project)
}

fn instance(id: &str, component: &str) -> Json {
    json!({ "id": id, "type": "instance", "component": component })
}

fn text(id: &str, slot: &str) -> Json {
    json!({ "id": id, "slot": slot, "type": "text", "text": id })
}

fn button(id: &str) -> Json {
    json!({ "id": id, "slot": "actions", "type": "instance", "component": "button", "props": { "label": id } })
}

/// A card at 10, 10 with these layers in its slots.
fn card(children: Json) -> Json {
    json!([{ "id": "plan", "type": "instance", "component": "card", "x": 10, "y": 10, "children": children }])
}

fn node(v: Json) -> Node {
    serde_json::from_value(v).unwrap()
}

fn resolve(p: &Project, bp: Option<&str>) -> ResolvedScreen {
    resolve_screen_at(p, "s", bp, &EstimateMeasurer).unwrap().0
}

fn shown<'a>(s: &'a ResolvedScreen, id: &str) -> Option<&'a ResolvedNode> {
    s.walk().into_iter().map(|(n, _)| n).find(|n| n.id == id)
}

/// The ids of the layers directly in a resolved layer.
fn inside(p: &Project, bp: Option<&str>, id: &str) -> Vec<String> {
    let screen = resolve(p, bp);
    let node = shown(&screen, id).unwrap_or_else(|| panic!("no {id}"));
    node.children.iter().map(|c| c.id.clone()).collect()
}

fn stored(p: &Project) -> Vec<(String, Option<String>)> {
    let instance = &p.screens["s"].doc.children[0];
    let children = instance.children.iter();
    children.map(|c| (c.id.clone(), c.slot.clone())).collect()
}

/// What is wrong with the screen, apart from having no heading.
fn problems(p: &Project) -> Vec<Diagnostic> {
    let mut diags = validate_screen(p, "s");
    diags.retain(|d| d.code != "a11y-no-heading");
    diags
}

fn found(diags: &[Diagnostic]) -> Vec<(&str, Option<&str>)> {
    let ours = [
        "slot",
        "unknown-slot",
        "slot-limit",
        "missing-field",
        "bad-field",
        "children",
    ];
    let all = diags.iter().filter(|d| ours.contains(&d.code.as_str()));
    all.map(|d| (d.code.as_str(), d.node.as_deref())).collect()
}

#[test]
fn layers_go_in_their_slot_and_its_layout_places_them() {
    let (_dir, p) = project(
        card(json!([button("ok"), text("t", "body"), button("no")])),
        json!({}),
    );
    assert_eq!(problems(&p), []);
    assert_eq!(inside(&p, None, "plan"), ["plan/content", "plan/actions"]);
    assert_eq!(
        inside(&p, None, "plan/content"),
        ["t"],
        "instead of the default"
    );
    assert_eq!(inside(&p, None, "plan/actions"), ["ok", "no"]);
    let s = resolve(&p, None);
    let rect = |id: &str| shown(&s, id).unwrap().rect;
    assert_eq!((rect("t").x, rect("t").y), (30.0, 30.0));
    assert_eq!(rect("no").x, rect("ok").x + 80.0 + 8.0);
    assert_eq!(rect("ok").y, rect("t").y + rect("t").h + 10.0);
    // The card grows with what is in it.
    assert_eq!(rect("plan").h, 20.0 + rect("t").h + 10.0 + 44.0 + 20.0);
    assert_eq!(
        shown(&s, "plan/actions")
            .unwrap()
            .slot
            .as_ref()
            .map(|s| s.name.as_str()),
        Some("actions")
    );
    assert_eq!(shown(&s, "ok").unwrap().slot, None);
}

#[test]
fn an_unfilled_slot_shows_its_default_and_is_not_read_when_empty() {
    let (_dir, p) = project(card(json!([])), json!({}));
    assert_eq!(problems(&p), []);
    assert_eq!(
        inside(&p, None, "plan/content"),
        ["plan/empty", "plan/more"]
    );
    assert_eq!(inside(&p, None, "plan/actions"), [""; 0]);
    let read: Vec<String> = accessibility_tree(&resolve(&p, None))
        .into_iter()
        .map(|e| e.name)
        .collect();
    assert_eq!(read, ["Nothing here", "Go"]);
}

#[test]
fn content_is_read_where_it_is_shown() {
    // Stored the other way around.
    let (_dir, p) = project(card(json!([button("ok"), text("t", "body")])), json!({}));
    let read = accessibility_tree(&resolve(&p, None));
    let read: Vec<&str> = read.iter().map(|e| e.node.as_str()).collect();
    assert_eq!(read, ["t", "ok"]);
}

#[test]
fn a_component_can_fill_slots_and_pass_its_own_on() {
    let (_dir, p) = project(
        json!([{ "id": "p", "type": "instance", "component": "panel", "props": { "title": "Plans" },
            "children": [{ "id": "t", "slot": "content", "type": "text", "text": "Mine" }] }]),
        json!({}),
    );
    assert_eq!(problems(&p), []);
    assert_eq!(validate_component(&p, "panel"), []);
    assert_eq!(inside(&p, None, "p/c/content"), ["p/heading", "p/inner"]);
    assert_eq!(inside(&p, None, "p/inner"), ["t"]);
    let s = resolve(&p, None);
    // Props are those of the component the layer is written in.
    assert_eq!(
        shown(&s, "p/heading")
            .unwrap()
            .text
            .as_ref()
            .unwrap()
            .content,
        "Plans"
    );
    assert_eq!(
        shown(&s, "p/inner")
            .unwrap()
            .slot
            .as_ref()
            .map(|s| s.name.as_str()),
        Some("content")
    );
    // The card is in the panel, so this screen can't fill it.
    assert_eq!(shown(&s, "p/c/actions").unwrap().slot, None);
}

#[test]
fn breakpoints_change_layers_in_slots() {
    let (_dir, p) = project(
        card(json!([button("ok"), button("no"), text("t", "body")])),
        json!({ "md": { "overrides": {
            "plan": { "childOrder": ["no", "ok", "t"] }, "t": { "visible": false }, "ok": { "props": { "label": "Yes" } } } } }),
    );
    assert_eq!(problems(&p), []);
    let md = Some("md");
    assert_eq!(inside(&p, md, "plan/actions"), ["no", "ok"]);
    assert_eq!(
        inside(&p, md, "plan/content"),
        [""; 0],
        "hidden, but still not the default"
    );
    assert_eq!(inside(&p, None, "plan/actions"), ["ok", "no"]);
    let label = resolve(&p, md);
    let label = shown(&label, "ok/label").unwrap().text.as_ref().unwrap();
    assert_eq!(label.content, "Yes");
}

#[test]
fn reading_order_is_checked_within_a_slot() {
    let ordered = |id: &str, slot: &str, order: i32| {
        let mut n = text(id, slot);
        n["a11y"] = json!({ "order": order });
        n
    };
    let warned = |children: Json, order: Json| {
        let (_dir, p) = project(
            card(children),
            json!({ "md": { "overrides": { "plan": { "childOrder": order } } } }),
        );
        let diags = validate_screen(&p, "s");
        diags.iter().any(|d| d.code == "a11y-reading-order")
    };
    let same = json!([ordered("a", "body", 1), ordered("b", "body", 2)]);
    assert!(warned(same, json!(["b", "a"])));
    // The order across slots shows nowhere.
    let apart = json!([ordered("a", "body", 1), ordered("b", "actions", 2)]);
    assert!(!warned(apart, json!(["b", "a"])));
}

#[test]
fn problems_with_content() {
    let (_dir, p) = project(
        card(
            json!([text("lost", "footer"), { "id": "none", "type": "text", "text": "x" }, text("t", "actions"), button("a"), button("b")]),
        ),
        json!({}),
    );
    let diags = validate_screen(&p, "s");
    assert_eq!(
        found(&diags),
        [
            ("unknown-slot", Some("lost")),
            ("missing-field", Some("none")),
            ("slot-limit", Some("t")),
            ("slot-limit", Some("plan")),
        ]
    );
    let lost = diags.iter().find(|d| d.code == "unknown-slot").unwrap();
    assert_eq!(
        lost.message,
        "`card` has no slot `footer`, so this layer is not shown; it has `actions`, `body`"
    );
    assert!(
        diags
            .iter()
            .filter(|d| d.code == "slot-limit")
            .all(|d| d.severity == screens_core::Severity::Warning)
    );

    let (_dir, p) = project(
        json!([
            text("top", "body"),
            { "id": "f", "type": "frame", "children": [text("in", "body")] },
            { "id": "b", "type": "instance", "component": "button", "children": [text("x", "body")] },
            { "id": "t", "type": "text", "text": "", "children": [{ "id": "y", "type": "text", "text": "" }] },
        ]),
        json!({ "md": { "overrides": { "in": { "slot": "actions" } } } }),
    );
    let diags = validate_screen(&p, "s");
    assert_eq!(
        found(&diags),
        [
            ("bad-field", Some("top")),
            ("bad-field", Some("in")),
            ("unknown-slot", Some("x")),
            ("children", Some("t")),
        ]
    );
    assert!(
        diags
            .iter()
            .any(|d| d.code == "breakpoint-field" && d.message.contains("`slot`"))
    );
}

#[test]
fn problems_with_the_slots_of_a_component() {
    let (dir, _) = project(json!([]), json!({}));
    let doc = json!({ "format": "screens/0", "id": "bad", "name": "Bad",
        "slots": {
            "a": { "node": "outer" }, "b": { "node": "inner", "max": 0 }, "c": { "node": "inner", "allow": ["nope"] },
            "d": { "node": "gone" }, "e": { "node": "label" },
        },
        "code": { "react": { "name": "Bad", "slots": { "a": "children", "z": "footer" } } },
        "root": { "id": "bad", "type": "frame", "children": [
            { "id": "outer", "type": "frame", "children": [{ "id": "inner", "type": "frame" }] },
            { "id": "label", "type": "text", "text": "x" },
        ] } });
    std::fs::write(dir.path().join("components/bad.json"), doc.to_string()).unwrap();
    let p = Project::open(dir.path()).unwrap();
    let diags = validate_component(&p, "bad");
    let mut messages: Vec<&str> = diags.iter().map(|d| d.message.as_str()).collect();
    messages.sort_unstable();
    assert_eq!(
        messages,
        [
            "`code.react.slots` maps unknown slot `z`",
            "`max` of slot `b` must be at least 1",
            "slot `b` is in the default content of slot `a`, so filling `a` would remove it",
            "slot `c` allows component `nope`, which does not exist",
            "slot `c` is in the default content of slot `a`, so filling `a` would remove it",
            "slot `d` is at unknown node `gone`",
            "slot `e` must be at a frame; `label` is not one",
            "slots `b` and `c` are both at `inner`",
        ]
    );
}

#[test]
fn inserting_picks_the_slot_and_counts_within_it() {
    let (_dir, mut p) = project(card(json!([button("ok"), text("t", "body")])), json!({}));
    let mut add = |parent: Option<&str>, index, n: Json| {
        edit::insert_node_at(&mut p, "s", parent, index, node(n), None).map_err(|e| e.to_string())
    };
    add(Some("plan"), Some(0), text("first", "body")).unwrap();
    add(Some("plan"), None, button("no")).unwrap();
    let plain = json!({ "id": "x", "type": "text", "text": "x" });
    let e = add(Some("plan"), None, plain.clone()).unwrap_err();
    assert!(
        e.contains("more than one slot; set `slot` to one of `actions`, `body`"),
        "{e}"
    );
    let e = add(Some("plan"), None, text("x", "nope")).unwrap_err();
    assert!(
        e.contains("no slot `nope`; it has `actions`, `body`"),
        "{e}"
    );
    let e = add(Some("ok"), None, plain).unwrap_err();
    assert!(
        e.contains("instance of `button`, which has no slots"),
        "{e}"
    );
    let e = add(None, None, text("x", "body")).unwrap_err();
    assert!(e.contains("only layers in an instance"), "{e}");
    assert_eq!(inside(&p, None, "plan/content"), ["first", "t"]);
    assert_eq!(inside(&p, None, "plan/actions"), ["ok", "no"]);

    // One slot needs no name.
    let (_dir, mut p) = project(json!([instance("b", "box")]), json!({}));
    let plain = node(json!({ "id": "x", "type": "text", "text": "x" }));
    edit::insert_node_at(&mut p, "s", Some("b"), None, plain, None).unwrap();
    assert_eq!(stored(&p), [("x".into(), Some("content".into()))]);
}

#[test]
fn inserting_at_a_breakpoint_counts_within_the_slot() {
    let (_dir, mut p) = project(
        card(json!([button("a"), text("t", "body"), button("b")])),
        json!({ "md": { "overrides": { "plan": { "childOrder": ["b", "a", "t"] } } } }),
    );
    let md = Some("md");
    edit::insert_node_at(&mut p, "s", Some("plan"), Some(1), node(button("c")), md).unwrap();
    assert_eq!(inside(&p, md, "plan/actions"), ["b", "c", "a"]);
    assert_eq!(inside(&p, None, "plan/actions"), ["a", "b"]);
    assert_eq!(
        validate_screen(&p, "s")
            .iter()
            .filter(|d| d.severity == screens_core::Severity::Error)
            .count(),
        0
    );
}

#[test]
fn reordering_stays_in_the_slot() {
    let (_dir, mut p) = project(
        card(json!([
            button("a"),
            text("t", "body"),
            button("b"),
            button("c")
        ])),
        json!({}),
    );
    edit::reorder_node_at(&mut p, "s", "c", Some(1), None).unwrap();
    assert_eq!(inside(&p, None, "plan/actions"), ["a", "c", "b"]);
    edit::reorder_node_at(&mut p, "s", "a", Some(2), Some("md")).unwrap();
    assert_eq!(inside(&p, Some("md"), "plan/actions"), ["c", "b", "a"]);
    assert_eq!(inside(&p, None, "plan/actions"), ["a", "c", "b"]);
    assert_eq!(inside(&p, None, "plan/content"), ["t"]);
}

#[test]
fn moving_in_between_and_out_of_slots() {
    let mut layers = card(json!([button("a"), text("t", "body")]));
    layers
        .as_array_mut()
        .unwrap()
        .push(json!({ "id": "free", "type": "text", "text": "Free", "x": 50, "y": 400 }));
    layers
        .as_array_mut()
        .unwrap()
        .push(json!({ "id": "b", "type": "instance", "component": "box", "x": 100, "y": 300 }));
    let (_dir, mut p) = project(layers, json!({}));
    let mut go = |id: &str, parent: Option<&str>, slot: Option<&str>, index| {
        let base = resolve(&p, None);
        edit::move_into(&mut p, "s", &base, id, parent, slot, index, None)?;
        Ok::<_, EditError>((resolve(&p, None), p.screens["s"].doc.clone()))
    };
    // In: the slot's layout places it.
    let (_, doc) = go("free", Some("plan"), Some("body"), Some(0)).unwrap();
    let free = doc.children[0]
        .children
        .iter()
        .find(|c| c.id == "free")
        .unwrap();
    assert_eq!(
        (free.slot.as_deref(), &free.x, &free.y),
        (Some("body"), &None, &None)
    );
    // To another slot of the same instance.
    let (s, _) = go("t", Some("plan"), Some("actions"), Some(0)).unwrap();
    let row = &shown(&s, "plan/actions").unwrap().children;
    assert_eq!(
        row.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(),
        ["t", "a"]
    );
    // Out, and into a slot with no layout: it keeps where it is drawn.
    let before = shown(&s, "free").unwrap().rect;
    let (s, doc) = go("free", None, None, None).unwrap();
    assert_eq!(shown(&s, "free").unwrap().rect, before);
    assert_eq!(doc.children.last().unwrap().slot, None);
    let (s, _) = go("free", Some("b"), None, None).unwrap();
    assert_eq!(shown(&s, "free").unwrap().rect, before);
    assert_eq!(shown(&s, "b").unwrap().children[0].id, "free");

    assert!(go("t", Some("plan"), None, None).is_err(), "which slot?");
    assert!(
        go("plan", Some("plan"), Some("body"), None).is_err(),
        "in itself"
    );
}

#[test]
fn moving_by_a_delta_follows_the_slot() {
    let mut layers = card(json!([text("t", "body")]));
    layers.as_array_mut().unwrap().push(json!({ "id": "b", "type": "instance", "component": "box",
        "children": [{ "id": "free", "slot": "content", "type": "text", "text": "Free", "x": 5 }] }));
    let (_dir, mut p) = project(layers, json!({}));
    let e = edit::move_node_at(&mut p, "s", "t", 1.0, 0.0, None).unwrap_err();
    assert!(matches!(e, EditError::InLayout(_)), "{e}");
    edit::move_node_at(&mut p, "s", "free", 7.0, 0.0, None).unwrap();
    assert_eq!(shown(&resolve(&p, None), "free").unwrap().rect.x, 12.0);
}

#[test]
fn grouping_and_ungrouping_in_a_slot() {
    let (_dir, mut p) = project(
        card(json!([button("a"), text("t", "body"), button("b")])),
        json!({}),
    );
    let base = resolve(&p, None);
    let ids = |ids: [&str; 2]| ids.map(str::to_owned);
    let row = Some(Direction::Row);
    let e = edit::group_nodes(&mut p, "s", &base, &ids(["a", "t"]), "g", row).unwrap_err();
    assert!(e.to_string().contains("same frame"), "{e}");
    edit::group_nodes(&mut p, "s", &base, &ids(["a", "b"]), "g", row).unwrap();
    assert_eq!(inside(&p, None, "plan/actions"), ["g"]);
    assert_eq!(inside(&p, None, "g"), ["a", "b"]);
    assert_eq!(
        found(&validate_screen(&p, "s")),
        [("slot-limit", Some("g"))]
    );
    let base = resolve(&p, None);
    edit::ungroup_node(&mut p, "s", &base, "g").unwrap();
    assert_eq!(inside(&p, None, "plan/actions"), ["a", "b"]);
    assert_eq!(problems(&p), []);
}

#[test]
fn a_layer_in_a_slot_can_become_a_component() {
    let (_dir, mut p) = project(card(json!([text("t", "body")])), json!({}));
    edit::create_component(&mut p, "s", "t", "note", "Note").unwrap();
    assert_eq!(p.components["note"].doc.root.slot, None);
    assert_eq!(stored(&p), [("t".into(), Some("body".into()))]);
    assert_eq!(problems(&p), []);
}

#[test]
fn usages_count_what_is_in_slots() {
    // The default content has a button, which filling the slot takes away.
    let layers = |id: &str, children: Json| json!({ "id": id, "type": "instance", "component": "card", "children": children });
    let (_dir, p) = project(
        json!([
            layers("plain", json!([])),
            layers("full", json!([text("t", "body"), button("ok")]))
        ]),
        json!({}),
    );
    let uses = component_usages(&p, "button").unwrap();
    let on_screen = uses.iter().find(|u| u.id == "s").unwrap();
    let ids: Vec<_> = on_screen
        .layers
        .iter()
        .map(|l| (l.id.as_str(), l.through.as_deref()))
        .collect();
    assert_eq!(ids, [("plain", Some("card")), ("ok", None)]);
}
