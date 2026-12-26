//! What the Mac app needs of screen states: a state shown at any width, edited
//! there, given another name, and shared with agents.

use screens_ffi::Session;
use serde_json::{Value, json};
use std::path::Path;

/// A copy of the multi-brand example, whose Rooms screen has states.
fn rooms() -> (tempfile::TempDir, Session) {
    fn copy(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap().flatten() {
            let to = to.join(e.file_name());
            if e.path().is_dir() {
                copy(&e.path(), &to);
            } else {
                std::fs::copy(e.path(), to).unwrap();
            }
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let from = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/multi-brand.screens"
    );
    copy(Path::new(from), &dir.path().join("p"));
    let mut s = Session::open(&dir.path().join("p")).unwrap();
    s.set_state_dir(Some(dir.path().join("state")));
    (dir, s)
}

fn run(s: &mut Session, req: Value) -> Value {
    let r = s.handle(&req);
    assert_eq!(r["ok"], true, "{req}: {r}");
    r
}

fn at(cmd: &str, state: &str, bp: Option<&str>, more: Value) -> Value {
    let mut req = json!({ "cmd": cmd, "screen": "rooms", "state": state, "breakpoint": bp });
    req.as_object_mut()
        .unwrap()
        .extend(more.as_object().unwrap().clone());
    req
}

fn breakpoint(s: &mut Session) -> String {
    let r = run(s, json!({ "cmd": "board", "screen": "rooms" }));
    let last = r["frames"].as_array().unwrap().last().unwrap().clone();
    last["breakpoint"].as_str().unwrap().to_owned()
}

#[test]
fn an_edit_to_a_state_shown_at_a_breakpoint_goes_to_the_state() {
    let (_dir, mut s) = rooms();
    let bp = breakpoint(&mut s);
    let shown = run(&mut s, at("screen", "error", Some(&bp), json!({})));
    let node = shown["overrides"]
        .as_object()
        .unwrap()
        .keys()
        .next()
        .unwrap()
        .clone();
    let hide = json!({ "node": node, "field": "opacity", "value": 0.99 });
    // Someone who says both without knowing gets told.
    let refused = s.handle(&at("set", "error", Some(&bp), hide.clone()));
    assert_eq!(refused["ok"], false);
    let mut both = hide;
    both["asShown"] = json!(true);
    let preview = run(&mut s, at("preview", "error", Some(&bp), both.clone()));
    assert_eq!(
        preview["breakpoint"]["name"],
        json!(bp),
        "it stays at the width shown"
    );
    run(&mut s, json!({ "cmd": "end_preview" }));
    run(&mut s, at("set", "error", Some(&bp), both));
    let base = run(&mut s, at("screen", "error", None, json!({})));
    assert_eq!(base["overrides"][&node]["opacity"], 0.99);
    assert!(base["document"]["breakpoints"][&bp]["overrides"][&node]["opacity"].is_null());
}

#[test]
fn a_state_gets_another_name_as_one_step() {
    let (_dir, mut s) = rooms();
    run(
        &mut s,
        json!({ "cmd": "rename_state", "screen": "rooms", "name": "error", "to": "offline" }),
    );
    let states =
        |s: &mut Session| run(s, json!({ "cmd": "screen", "screen": "rooms" }))["states"].clone();
    let now = states(&mut s);
    assert_eq!(
        (&now["offline"], &now["error"]),
        (&json!("designed"), &json!("notMentioned"))
    );
    run(&mut s, json!({ "cmd": "undo" }));
    assert_eq!(states(&mut s)["error"], "designed");
}

#[test]
fn agents_learn_which_state_is_shown() {
    let (_dir, mut s) = rooms();
    let shown = run(&mut s, at("screen", "error", None, json!({})));
    // A layer that only the state shows is one the designer can select.
    let overrides = shown["overrides"].as_object().unwrap();
    let (node, _) = overrides
        .iter()
        .find(|(_, f)| f["visible"] == true)
        .unwrap();
    let node = node.clone();
    run(
        &mut s,
        at(
            "publish_state",
            "error",
            None,
            json!({ "selection": [node], "active": true }),
        ),
    );
    let r = s.app_state_reply();
    assert_eq!(r["state"], "error");
    assert_eq!(r["selection"][0]["id"], json!(node), "{r}");
    // One with no look yet looks like the normal design, and is still said.
    run(
        &mut s,
        at("publish_state", "offline", None, json!({ "selection": [] })),
    );
    assert_eq!(s.app_state_reply()["state"], "offline");
}

/// The first edit to a state gives it a look; until then it can be shown and
/// edited like the normal design it starts from.
#[test]
fn a_state_with_no_look_yet_can_be_shown_and_edited() {
    let (_dir, mut s) = rooms();
    let req = |cmd: &str, more: Value| {
        let mut req = at(cmd, "offline", None, more);
        req["asShown"] = json!(true);
        req
    };
    let shown = run(&mut s, req("screen", json!({})));
    assert_eq!(
        (&shown["state"], &shown["overrides"]),
        (&json!(null), &json!({}))
    );
    let node = shown["document"]["children"][0]["id"].clone();
    let change = json!({ "node": node, "field": "opacity", "value": 0.95 });
    let preview = run(&mut s, req("preview", change.clone()));
    assert_eq!(preview["state"], "offline");
    run(&mut s, req("set", change));
    let shown = run(&mut s, req("screen", json!({})));
    assert_eq!(shown["states"]["offline"], "designed");
    assert_eq!(shown["overrides"][node.as_str().unwrap()]["opacity"], 0.95);
    // Anyone else still hears that there is nothing to show.
    assert_eq!(
        s.handle(&at("screen", "partial", None, json!({})))["ok"],
        false
    );
}

/// The looks of a component, such as focused, on one of its instances.
#[test]
fn an_instance_shows_the_states_of_its_component() {
    let (_d, mut s) = rooms();
    let component = run(&mut s, json!({ "cmd": "component", "component": "button" }));
    let order = json!(["hover", "pressed", "disabled", "focus"]);
    assert_eq!(component["stateOrder"], order);
    let project = run(&mut s, json!({ "cmd": "project" }));
    let all = project["components"].as_array().unwrap();
    let button = all.iter().find(|c| c["id"] == "button").unwrap();
    assert_eq!(button["states"], order);

    let preview = run(
        &mut s,
        json!({ "cmd": "component_preview", "component": "button" }),
    );
    let marks = preview["marks"].as_array().unwrap();
    assert!(marks.iter().any(|m| m["label"] == "state:focus"));

    run(
        &mut s,
        json!({ "cmd": "add_node", "screen": "rooms", "node": { "id": "go", "type": "instance", "component": "button", "props": { "label": "Go" } } }),
    );
    let set = json!({ "node": "go", "field": "states", "value": ["disabled"] });
    run(&mut s, at("set", "loading", None, set));
    let shown = |s: &mut Session, state: Option<&str>| {
        let tree = run(
            s,
            json!({ "cmd": "a11y", "screen": "rooms", "state": state }),
        );
        let order = tree["readingOrder"].as_array().unwrap().clone();
        let go = order.into_iter().find(|e| e["name"] == "Go").unwrap();
        go["states"].clone()
    };
    assert_eq!(shown(&mut s, Some("loading")), json!(["disabled"]));
    assert_eq!(shown(&mut s, None), Value::Null);
}

/// How the Mac app edits a component's looks: read, change one field, undo.
#[test]
fn a_look_of_a_component_is_edited_a_field_at_a_time() {
    let (_d, mut s) = rooms();
    let look = json!({ "cmd": "component_look", "component": "button", "name": "focus", "prop": "variant", "option": "secondary" });
    let edit = |value: Option<Value>| {
        let mut req = json!({ "cmd": "set_component_look", "component": "button", "name": "focus", "prop": "variant", "option": "secondary", "node": "button", "field": "opacity" });
        if let Some(value) = value {
            req["value"] = value;
        }
        req
    };
    let before = run(&mut s, look.clone());
    assert_eq!(before["exists"], true);
    run(&mut s, edit(Some(json!(0.95))));
    let after = run(&mut s, look.clone());
    assert_eq!(after["layers"][0]["shown"]["opacity"], 0.95);
    assert_eq!(after["layers"][0]["changed"], json!(["opacity"]));
    run(&mut s, edit(None));
    assert_eq!(run(&mut s, look.clone()), before);
    run(&mut s, json!({ "cmd": "undo" }));
    assert_eq!(run(&mut s, look.clone()), after);
    run(&mut s, json!({ "cmd": "undo" }));
    assert_eq!(run(&mut s, look.clone()), before);

    // One that can't be read is refused, and the file stays as it was.
    let mut faint = edit(Some(json!("{color.surface.default}")));
    faint["node"] = json!("label");
    faint["field"] = json!("style.color");
    let r = s.handle(&faint);
    assert_eq!(r["ok"], false, "{r}");
    assert!(r.to_string().contains("a11y-contrast"), "{r}");
    assert_eq!(run(&mut s, look), before);
    // Half a variant is not every variant.
    let mut half = edit(Some(json!(0.5)));
    half.as_object_mut().unwrap().remove("option");
    assert_eq!(s.handle(&half)["ok"], false);

    let of_state = json!({ "cmd": "component_preview", "component": "button", "look": "focus" });
    let marks = run(&mut s, of_state)["marks"].as_array().unwrap().clone();
    assert!(
        marks
            .iter()
            .any(|m| m["label"] == "variant=secondary" && m["state"] == "focus")
    );
}
