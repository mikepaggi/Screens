//! Screen states and behavior: how a state looks, and what is checked, edited
//! and merged.

use screens_core::breakpoints::{BreakpointError, screen_in_state};
use screens_core::edit::At;
use screens_core::merge::{Choices, DOCUMENT, Side, Versions, merge};
use screens_core::model::{NodeType, Severity};
use screens_core::resolve::{EstimateMeasurer, ResolvedScreen, View, resolve_screen, resolve_view};
use screens_core::validate::{validate_project, validate_screen};
use screens_core::{Diagnostic, Project, design_system, edit, states, strings, usages};
use serde_json::{Value, json};

fn project_with(rules: Value, screen: Value) -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let write = |rel: &str, v: Value| {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, v.to_string()).unwrap();
    };
    write(
        "screens.json",
        json!({ "format": "screens/0", "name": "T", "rules": rules }),
    );
    write(
        "tokens/base.tokens.json",
        json!({
            "breakpoint": { "$type": "dimension", "md": { "$value": 768 } },
            "color": { "$type": "color", "ink": { "$value": "#111111" }, "paper": { "$value": "#ffffff" }, "faint": { "$value": "#eeeeee" } }
        }),
    );
    write(
        "strings/en.arb",
        json!({ "@@locale": "en", "none": "No rooms" }),
    );
    write(
        "components/button.json",
        json!({
            "format": "screens/0", "id": "button", "name": "Button",
            "root": { "id": "button", "type": "frame", "width": 120, "height": 48, "fill": "{color.ink}", "a11y": { "role": "button", "label": "Go" },
                "children": [{ "id": "label", "type": "text", "text": "Go", "x": 10, "y": 10, "style": { "color": "{color.paper}", "fontSize": 16 } }] }
        }),
    );
    write("screens/s.json", screen);
    write(
        "screens/next.json",
        json!({ "format": "screens/0", "id": "next", "name": "Next", "width": 390, "height": 800,
            "children": [{ "id": "done", "type": "rect", "width": 10, "height": 10 }] }),
    );
    let project = Project::open(dir.path()).unwrap();
    (dir, project)
}

/// A list that `md` widens and turns, and a message only a state shows.
fn screen(states: Value, behavior: Value) -> Value {
    json!({
        "format": "screens/0", "id": "s", "name": "S", "width": 390, "height": 800, "fill": "{color.paper}",
        "children": [
            { "id": "list", "type": "frame", "x": 0, "y": 0, "width": 390, "height": 200, "layout": { "direction": "column", "gap": 8 }, "children": [
                { "id": "a", "type": "rect", "width": 50, "height": 50 },
                { "id": "b", "type": "rect", "width": 50, "height": 50 }
            ] },
            { "id": "message", "type": "text", "text": "Nothing here", "x": 16, "y": 300, "visible": false, "style": { "color": "{color.ink}", "fontSize": 20 } },
            { "id": "go", "type": "instance", "component": "button", "x": 16, "y": 400 },
            { "id": "title", "type": "text", "text": "Rooms", "x": 16, "y": 600, "style": { "color": "{color.ink}", "fontSize": 20 }, "a11y": { "role": "heading", "level": 1 } }
        ],
        "breakpoints": { "md": { "overrides": { "list": { "visible": true, "width": 700, "layout": { "direction": "row" } } } } },
        "states": states,
        "behavior": behavior
    })
}

fn project(states: Value, behavior: Value) -> (tempfile::TempDir, Project) {
    project_with(json!({}), screen(states, behavior))
}

fn empty() -> Value {
    json!({ "empty": { "announce": "{strings.none}", "overrides": { "list": { "visible": false }, "message": { "visible": true } } } })
}

fn shown(p: &Project, breakpoint: Option<&str>, state: Option<&str>) -> ResolvedScreen {
    let view = View {
        breakpoint,
        state,
        ..View::default()
    };
    resolve_view(p, "s", &view, &EstimateMeasurer).unwrap().0
}

fn has(s: &ResolvedScreen, id: &str) -> bool {
    s.walk().iter().any(|(n, _)| n.id == id)
}

fn codes(diags: &[Diagnostic]) -> Vec<&str> {
    diags.iter().map(|d| d.code.as_str()).collect()
}

fn stored(p: &Project) -> Value {
    serde_json::to_value(&p.screens["s"].doc).unwrap()
}

#[test]
fn a_state_goes_on_top_of_the_breakpoints() {
    let (_d, p) = project(empty(), json!({}));
    let normal = shown(&p, None, None);
    assert!(has(&normal, "list") && !has(&normal, "message"));
    assert_eq!(normal.state, None);
    assert!(has(&shown(&p, None, Some("default")), "list"));
    for bp in [None, Some("md")] {
        // `md` shows the list, and the state still hides it.
        let empty = shown(&p, bp, Some("empty"));
        assert!(!has(&empty, "list") && has(&empty, "message"), "{bp:?}");
        assert_eq!(empty.state.as_deref(), Some("empty"));
        assert_eq!(empty.breakpoint.as_deref(), bp);
    }
    assert_eq!(validate_screen(&p, "s"), []);
}

#[test]
fn a_state_keeps_what_the_breakpoint_changes() {
    let states =
        json!({ "loading": { "announce": "Wait", "overrides": { "list": { "opacity": 0.5 } } } });
    let (_d, p) = project(states, json!({}));
    let s = shown(&p, Some("md"), Some("loading"));
    let list = s
        .walk()
        .into_iter()
        .find(|(n, _)| n.id == "list")
        .unwrap()
        .0;
    assert_eq!((list.rect.w, list.opacity), (700.0, 0.5));
    let y = |id: &str| {
        s.walk()
            .into_iter()
            .find(|(n, _)| n.id == id)
            .unwrap()
            .0
            .rect
            .y
    };
    assert_eq!(y("a"), y("b"), "still a row");
}

#[test]
fn a_state_without_a_look_here_cannot_be_shown() {
    let states = json!({
        "offline": { "when": "No connection." },
        "error": { "screen": "next", "focus": "done" },
        "partial": { "notNeeded": "It all comes at once." }
    });
    let (_d, p) = project(states, json!({}));
    let at = |state: &str| screen_in_state(&p, "s", None, Some(state)).unwrap_err();
    assert_eq!(
        at("offline"),
        BreakpointError::NotDesigned("offline".into())
    );
    assert_eq!(
        at("partial"),
        BreakpointError::NotDesigned("partial".into())
    );
    assert!(matches!(at("error"), BreakpointError::OtherScreen { shown, .. } if shown == "next"));
    assert!(matches!(at("gone"), BreakpointError::NoState { .. }));
    assert_eq!(validate_screen(&p, "s"), []);
}

#[test]
fn every_state_is_checked_at_every_breakpoint() {
    let states = json!({ "error": { "focus": "message", "overrides": { "message": { "visible": true, "style": { "color": "{color.faint}" } } } } });
    let (_d, p) = project(states, json!({}));
    let found = validate_screen(&p, "s");
    // Once, not again at `md`.
    assert_eq!(codes(&found), ["a11y-contrast"]);
    assert_eq!(found[0].state.as_deref(), Some("error"));
    assert_eq!(found[0].breakpoint, None);
    assert!(found[0].to_string().contains("(state: error)"));

    // Only wrong at `md`, where the message is pale.
    let mut doc = screen(
        json!({ "error": { "focus": "message", "overrides": { "message": { "visible": true } } } }),
        json!({}),
    );
    doc["breakpoints"]["md"]["overrides"]["message"] =
        json!({ "style": { "color": "{color.faint}" } });
    let (_d, p) = project_with(json!({}), doc);
    let found = validate_screen(&p, "s");
    assert_eq!(codes(&found), ["a11y-contrast"]);
    assert_eq!(found[0].breakpoint.as_deref(), Some("md"));
    assert_eq!(found[0].state.as_deref(), Some("error"));
}

#[test]
fn a_problem_of_the_normal_design_is_reported_once() {
    let mut doc = screen(empty(), json!({}));
    doc["children"][2]["component"] = json!("gone");
    let (_d, p) = project_with(json!({}), doc);
    let found = validate_screen(&p, "s");
    assert!(!found.is_empty());
    assert!(found.iter().all(|d| d.state.is_none()), "{found:?}");
}

#[test]
fn what_a_state_can_say() {
    let one = |name: &str, state: Value| {
        let (_d, p) = project(json!({ name: state }), json!({}));
        let found = validate_screen(&p, "s");
        assert!(
            found.iter().all(|d| d.state.as_deref() == Some(name)),
            "{found:?}"
        );
        found
            .into_iter()
            .map(|d| (d.code, d.severity))
            .collect::<Vec<_>>()
    };
    let error = |code: &str| vec![(code.to_owned(), Severity::Error)];
    let warning = |code: &str| vec![(code.to_owned(), Severity::Warning)];
    let show = json!({ "message": { "visible": true } });

    assert_eq!(
        one(
            "empty-search",
            json!({ "announce": "None", "overrides": show })
        ),
        error("state-when")
    );
    assert_eq!(
        one(
            "empty-search",
            json!({ "when": "No match.", "announce": "None", "overrides": show })
        ),
        []
    );
    assert_eq!(one("empty", json!({})), error("state-when"));
    assert_eq!(
        one("empty", json!({ "notNeeded": " " })),
        error("state-fields")
    );
    assert_eq!(
        one("empty", json!({ "notNeeded": "Never.", "when": "Never" })),
        error("state-fields")
    );
    assert_eq!(
        one(
            "empty",
            json!({ "announce": "None", "screen": "next", "overrides": show })
        ),
        error("state-fields")
    );
    assert_eq!(
        one("empty", json!({ "announce": "None", "screen": "gone" })),
        error("state-screen")
    );
    assert_eq!(
        one("empty", json!({ "announce": "None", "screen": "s" })),
        error("state-screen")
    );
    assert_eq!(
        one(
            "empty",
            json!({ "announce": "None", "overrides": { "gone": { "visible": true } } })
        ),
        error("state-node")
    );
    assert_eq!(
        one(
            "empty",
            json!({ "announce": "None", "overrides": { "list": { "type": "text" } } })
        ),
        error("state-field")
    );
    assert_eq!(
        one(
            "empty",
            json!({ "announce": "None", "overrides": { "list": { "childOrder": "a" } } })
        ),
        error("state-order")
    );
    assert_eq!(
        one(
            "empty",
            json!({ "announce": "{strings.gone}", "overrides": show })
        ),
        error("unknown-string")
    );
    // Focus: a layer that is there, inside an instance, hidden, or not there.
    assert_eq!(
        one("empty", json!({ "focus": "message", "overrides": show })),
        []
    );
    assert_eq!(
        one("empty", json!({ "focus": "go/label", "overrides": show })),
        []
    );
    assert_eq!(
        one(
            "empty",
            json!({ "focus": "message", "overrides": { "list": { "visible": false } } })
        ),
        warning("state-focus")
    );
    assert_eq!(
        one("empty", json!({ "focus": "go/gone", "overrides": show })),
        error("state-focus")
    );
    // Nobody using a screen reader would notice.
    assert_eq!(
        one("empty", json!({ "overrides": show })),
        warning("a11y-state-silent")
    );
    assert_eq!(
        one(
            "default",
            json!({ "when": "Always.", "announce": "None", "overrides": show })
        ),
        error("state-name")
    );
}

#[test]
fn a_state_that_hides_the_control_that_led_to_it_loses_focus() {
    // What is reported about focus, with the breakpoint and the control.
    let found = |states: &Value, leads: Value| {
        let (_d, p) = project(states.clone(), json!({ "layers": leads }));
        let found = validate_screen(&p, "s");
        let found = found
            .into_iter()
            .filter(|d| d.code == "a11y-state-focus-lost");
        found
            .map(|d| (d.state.unwrap(), d.breakpoint, d.node.unwrap()))
            .collect::<Vec<_>>()
    };
    let lost = |state: &str, at: Option<&str>, node: &str| {
        vec![(state.to_owned(), at.map(str::to_owned), node.to_owned())]
    };
    let go = json!({ "go": { "shows": "loading" } });
    let loading = |more: Value| {
        let mut state =
            json!({ "announce": "Loading", "overrides": { "go": { "visible": false } } });
        for (key, value) in object(more) {
            state[key] = value;
        }
        json!({ "loading": state })
    };

    assert_eq!(
        found(&loading(json!({})), go.clone()),
        lost("loading", None, "go")
    );
    // Said where it goes, still there, or not what shows the state.
    assert_eq!(found(&loading(json!({ "focus": "title" })), go.clone()), []);
    let stays = json!({ "overrides": { "message": { "visible": true } } });
    assert_eq!(found(&loading(stays), go.clone()), []);
    assert_eq!(
        found(&loading(json!({})), json!({ "go": { "goesTo": "next" } })),
        []
    );
    // Another screen has none of these controls.
    let other = json!({ "loading": { "announce": "Loading", "screen": "next" } });
    assert_eq!(found(&other, go.clone()), lost("loading", None, "go"));
    // A state nobody has designed yet hides nothing.
    assert_eq!(
        found(&json!({ "loading": { "when": "Soon." } }), go.clone()),
        []
    );
    // Inside an instance.
    assert_eq!(
        found(
            &loading(json!({})),
            json!({ "go/label": { "shows": "loading" } })
        ),
        lost("loading", None, "go/label")
    );
    // A control that only another state shows, as Try again is, or none does.
    let retry = json!({ "message": { "shows": "loading" } });
    assert_eq!(found(&loading(json!({})), retry.clone()), []);
    let mut both = loading(json!({}));
    both["error"] = json!({ "focus": "message", "overrides": { "message": { "visible": true } } });
    assert_eq!(found(&both, retry), lost("loading", None, "message"));
    // Reported once for a state, at the narrowest width that has the control.
    let mut doc = screen(loading(json!({})), json!({ "layers": go }));
    doc["children"][2]["visible"] = json!(false);
    doc["breakpoints"]["md"]["overrides"]["go"] = json!({ "visible": true });
    let (_d, p) = project_with(json!({}), doc);
    let at: Vec<_> = validate_screen(&p, "s")
        .into_iter()
        .map(|d| (d.code, d.breakpoint))
        .collect();
    assert_eq!(
        at,
        [("a11y-state-focus-lost".to_owned(), Some("md".to_owned()))]
    );

    // The same goes for what a screen reader user is said to learn.
    let layers = json!({ "layers": { "go": { "shows": "loading" }, "a": { "shows": "loading" } } });
    let mut hides = loading(json!({}));
    hides["loading"]["overrides"]["list"] = json!({ "visible": false });
    let (_d, p) = project(hides, layers);
    let arrival = states::arrival(&p, &shown(&p, None, Some("loading"))).unwrap();
    assert_eq!(arrival.loses, ["a", "go"]);
    assert_eq!(
        arrival.to_string(),
        "Announces \"Loading\". Focus is lost after using `a` and `go`, which this state hides."
    );
}

#[test]
fn what_behavior_can_say() {
    let layers = json!({
        "go": { "action": "Opens the next screen.", "goesTo": "next" },
        "go/label": { "shows": "empty", "rules": ["Up to 20 letters"], "notes": "Fades in" },
        "list": { "shows": "default" }
    });
    let (_d, p) = project(empty(), json!({ "notes": ["Scrolls."], "layers": layers }));
    assert_eq!(validate_screen(&p, "s"), []);

    let mut states = empty();
    states["partial"] = json!({ "notNeeded": "Never." });
    let layers = json!({
        "gone": { "action": "Nothing." },
        "go/gone": { "action": "Nothing." },
        "go": { "goesTo": "gone", "shows": "gone" },
        "list": { "shows": "partial" }
    });
    let (_d, p) = project(states, json!({ "layers": layers }));
    let found = validate_screen(&p, "s");
    let mut found: Vec<_> = found
        .iter()
        .map(|d| (d.node.as_deref().unwrap(), d.code.as_str()))
        .collect();
    found.sort_unstable();
    assert_eq!(
        found,
        [
            ("go", "behavior-screen"),
            ("go", "behavior-state"),
            ("go/gone", "behavior-node"),
            ("gone", "behavior-node"),
            ("list", "behavior-state"),
        ]
    );
}

#[test]
fn required_states() {
    let rules = json!({ "requiredStates": ["loading", "empty", "error", "offline"] });
    let mut states = empty();
    states["error"] = json!({ "notNeeded": "Nothing is loaded." });
    states["offline"] = json!({ "when": "No connection." });
    let (dir, p) = project_with(rules, screen(states, json!({})));
    let missing = |p: &Project, id: &str| {
        let found = validate_screen(p, id).into_iter();
        let found = found.filter(|d| d.code == "state-missing");
        found.map(|d| (d.severity, d.message)).collect::<Vec<_>>()
    };
    let found = missing(&p, "s");
    // Described is not designed.
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[0].1.contains("`loading`") && found[1].1.contains("`offline`"));
    assert_eq!(found[0].0, Severity::Warning);
    assert_eq!(missing(&p, "next").len(), 4);

    // An exploration is not asked for them.
    std::fs::create_dir(dir.path().join("explorations")).unwrap();
    let from = dir.path().join("screens/next.json");
    std::fs::rename(from, dir.path().join("explorations/next.json")).unwrap();
    let p = Project::open(dir.path()).unwrap();
    assert_eq!(missing(&p, "next"), []);
}

#[test]
fn written_only_when_used() {
    let (_d, p) = project(json!({}), json!({}));
    let doc = stored(&p);
    assert!(doc.get("states").is_none() && doc.get("behavior").is_none());
    let manifest = serde_json::to_value(&p.manifest).unwrap();
    assert!(manifest["rules"].get("requiredStates").is_none());
}

#[test]
fn removing_a_layer_takes_it_out_of_states_and_behavior() {
    let states = json!({ "error": { "focus": "go/label", "overrides": {
        "go": { "x": 20 }, "a": { "opacity": 0.5 }, "list": { "childOrder": ["b", "a"] }
    } } });
    let behavior = json!({ "layers": { "go": { "action": "Goes." }, "go/label": { "action": "Goes." }, "list": { "action": "Scrolls." } } });
    let (_d, mut p) = project(states, behavior);
    edit::remove_node(&mut p, "s", "go").unwrap();
    edit::remove_node(&mut p, "s", "a").unwrap();
    let doc = stored(&p);
    assert_eq!(
        doc["states"]["error"],
        json!({ "overrides": { "list": { "childOrder": ["b"] } } })
    );
    assert_eq!(
        doc["behavior"]["layers"],
        json!({ "list": { "action": "Scrolls." } })
    );
    assert!(
        !validate_screen(&p, "s")
            .iter()
            .any(|d| d.severity == Severity::Error)
    );
}

#[test]
fn a_component_keeps_what_is_said_about_its_layers() {
    let states =
        json!({ "error": { "focus": "a", "overrides": { "message": { "visible": true } } } });
    let (_d, mut p) = project(states, json!({ "layers": { "b": { "action": "Goes." } } }));
    // `md` changes the frame itself, which the instance can't take over.
    edit::remove_breakpoint(&mut p, "s", "md").unwrap();
    edit::create_component(&mut p, "s", "list", "rows", "Rows").unwrap();
    let doc = stored(&p);
    assert_eq!(doc["states"]["error"]["focus"], "list/a");
    assert_eq!(
        doc["behavior"]["layers"],
        json!({ "list/b": { "action": "Goes." } })
    );
    assert_eq!(validate_screen(&p, "s"), []);

    let states =
        json!({ "error": { "announce": "Oh", "overrides": { "a": { "visible": false } } } });
    let (_d, mut p) = project(states, json!({}));
    let refused = edit::create_component(&mut p, "s", "list", "rows", "Rows").unwrap_err();
    assert!(refused.to_string().contains("`error` state"), "{refused}");
}

#[test]
fn moving_into_a_frame_drops_the_place_a_state_gave() {
    let states = json!({ "error": { "announce": "Oh", "overrides": { "message": { "visible": true, "x": 40, "y": 10 } } } });
    let (_d, mut p) = project(states, json!({}));
    let resolved = resolve_screen(&p, "s").unwrap().0;
    edit::move_into(
        &mut p,
        "s",
        &resolved,
        "message",
        Some("list"),
        None,
        None,
        None,
    )
    .unwrap();
    assert_eq!(
        stored(&p)["states"]["error"]["overrides"]["message"],
        json!({ "visible": true })
    );
}

#[test]
fn uses_in_a_state_count() {
    let states = json!({ "error": { "announce": "{strings.none}", "when": "{strings.none}", "overrides": { "message": { "visible": true, "style": { "color": "{color.faint}" } }, "go": { "visible": false } } } });
    let (_d, p) = project(states, json!({ "notes": ["{strings.none}"] }));
    assert_eq!(strings::uses(&p)["none"], 1, "notes are not the design");
    let uses = serde_json::to_string(&design_system::token_usages(&p, "color.faint")).unwrap();
    assert!(uses.contains("state=error"), "{uses}");
    let places = usages::component_usages(&p, "button").unwrap();
    let places = serde_json::to_string(&places).unwrap();
    assert!(places.contains("state=error"), "{places}");
    assert_eq!(p.screens["s"].doc.children[2].kind, NodeType::Instance);
}

// Merging

fn merged(base: &Value, mine: &Value, theirs: &Value, choices: &Choices) -> (Value, Vec<String>) {
    let [b, m, t] = [base, mine, theirs].map(|v| v.to_string().into_bytes());
    let versions = Versions {
        base: Some(&b),
        mine: Some(&m),
        theirs: Some(&t),
    };
    let out = merge("screens/s.json", versions, choices);
    let doc = serde_json::from_slice(&out.contents.unwrap()).unwrap();
    let clashes = out.clashes.iter();
    let fields = clashes.flat_map(|c| {
        c.fields.iter().map(|f| {
            let state = f.state.as_ref().map(|s| format!(" in {s}"));
            format!("{} {}{}", c.key, f.field, state.unwrap_or_default())
        })
    });
    (doc, fields.collect())
}

#[test]
fn merging_changes_to_one_state() {
    let base = screen(
        empty(),
        json!({ "layers": { "go": { "action": "Goes." } } }),
    );
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    mine["states"]["empty"]["overrides"]["message"]["opacity"] = json!(0.9);
    mine["states"]["loading"] = json!({ "when": "Fetching." });
    mine["behavior"]["layers"]["go"]["goesTo"] = json!("next");
    theirs["states"]["empty"]["overrides"]["message"]["x"] = json!(20);
    theirs["states"]["empty"]["when"] = json!("No rooms.");
    theirs["behavior"]["layers"]["go"]["notes"] = json!("Fades.");
    let (doc, clashes) = merged(&base, &mine, &theirs, &Choices::new());
    assert_eq!(clashes, [] as [&str; 0]);
    let empty = &doc["states"]["empty"];
    assert_eq!(
        empty["overrides"]["message"],
        json!({ "visible": true, "opacity": 0.9, "x": 20 })
    );
    assert_eq!(empty["overrides"]["list"], json!({ "visible": false }));
    assert_eq!(
        (&empty["when"], &doc["states"]["loading"]["when"]),
        (&json!("No rooms."), &json!("Fetching."))
    );
    assert_eq!(
        doc["behavior"]["layers"]["go"],
        json!({ "action": "Goes.", "goesTo": "next", "notes": "Fades." })
    );

    // The same field is a clash on its layer, which says where it is.
    theirs["states"]["empty"]["overrides"]["message"]["opacity"] = json!(0.8);
    theirs["behavior"]["layers"]["go"]["goesTo"] = json!("s");
    let (_, clashes) = merged(&base, &mine, &theirs, &Choices::new());
    assert_eq!(
        clashes,
        [
            "layer:message opacity in empty",
            "layer:go behavior.go.goesTo"
        ]
    );
}

#[test]
fn merging_a_layer_that_one_side_deleted() {
    let states = json!({ "error": { "focus": "message", "announce": "Oh", "overrides": { "message": { "visible": true }, "list": { "visible": false } } } });
    let base = screen(
        states,
        json!({ "layers": { "message": { "action": "Nothing." } } }),
    );
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    mine["children"].as_array_mut().unwrap().remove(1);
    mine["states"]["error"] =
        json!({ "announce": "Oh", "overrides": { "list": { "visible": false } } });
    mine.as_object_mut().unwrap().remove("behavior");
    theirs["name"] = json!("Renamed");
    let (doc, clashes) = merged(&base, &mine, &theirs, &Choices::new());
    assert_eq!(clashes, [] as [&str; 0]);
    assert_eq!(doc["states"], mine["states"]);
    assert!(doc.get("behavior").is_none());

    // Theirs now focuses it, and mine deleted it.
    let mut base = base;
    base["states"]["error"]
        .as_object_mut()
        .unwrap()
        .remove("focus");
    theirs["states"]["error"]["focus"] = json!("message");
    let (doc, _) = merged(&base, &mine, &theirs, &Choices::new());
    assert!(doc["states"]["error"].get("focus").is_none());
}

#[test]
fn merging_a_state_goes_as_a_whole() {
    let base = screen(empty(), json!({}));
    let (mut dropped, mut changed) = (base.clone(), base.clone());
    dropped.as_object_mut().unwrap().remove("states");
    changed["states"]["empty"]["overrides"]["message"]["x"] = json!(20);
    let theirs = Choices::from([(DOCUMENT.to_owned(), Side::Theirs)]);
    let (doc, clashes) = merged(&base, &dropped, &changed, &Choices::new());
    assert_eq!(clashes, ["document states.empty"]);
    assert!(doc.get("states").is_none());
    let (doc, _) = merged(&base, &dropped, &changed, &theirs);
    assert_eq!(doc["states"]["empty"]["overrides"]["message"]["x"], 20);

    // A design and "not needed" don't mix.
    let mut not_needed = base.clone();
    not_needed["states"]["empty"] = json!({ "notNeeded": "Never." });
    let (doc, clashes) = merged(&base, &changed, &not_needed, &theirs);
    assert_eq!(clashes, ["document states.empty"]);
    assert_eq!(doc["states"]["empty"], json!({ "notNeeded": "Never." }));

    // Nor when both sides are the first to say something about it.
    let none = screen(json!({}), json!({}));
    let (doc, clashes) = merged(&none, &changed, &not_needed, &Choices::new());
    assert_eq!(clashes, ["document states.empty"]);
    assert_eq!(doc["states"], changed["states"]);

    // Each side adding a state of its own is no clash.
    let mut other = none.clone();
    other["states"] = json!({ "error": { "when": "It failed." } });
    let (doc, clashes) = merged(&none, &base, &other, &Choices::new());
    assert_eq!(clashes, [] as [&str; 0]);
    assert_eq!(doc["states"].as_object().unwrap().len(), 2);
}

#[test]
fn a_whole_project_with_states_is_valid() {
    let (_d, p) = project(empty(), json!({}));
    let errors = validate_project(&p);
    assert!(!errors.iter().any(|d| d.state.is_some()), "{errors:?}");
}

fn object(value: Value) -> serde_json::Map<String, Value> {
    value.as_object().unwrap().clone()
}

#[test]
fn a_state_is_designed_with_the_edits_a_breakpoint_has() {
    let (_dir, mut p) = project(json!({}), json!({}));
    let at = At::state("empty");
    edit::set_field_at(&mut p, "s", "list", "visible", json!(false), at).unwrap();
    edit::set_field_at(
        &mut p,
        "s",
        "title",
        "style.color",
        json!("{color.faint}"),
        at,
    )
    .unwrap();
    edit::move_node_at(&mut p, "s", "title", 4.0, 10.0, at).unwrap();
    let hint = serde_json::from_value(
        json!({ "id": "hint", "type": "text", "text": "Try other dates", "x": 16, "y": 340 }),
    );
    edit::insert_node_at(&mut p, "s", None, Some(1), hint.unwrap(), at).unwrap();
    edit::remove_node_at(&mut p, "s", "go", at).unwrap();
    let doc = stored(&p);
    assert_eq!(doc["children"][1]["id"], "hint");
    assert_eq!(doc["children"][1]["visible"], false);
    assert_eq!(
        doc["states"]["empty"]["overrides"],
        json!({
            "go": { "visible": false },
            "hint": { "visible": true },
            "list": { "visible": false },
            "title": { "x": 20.0, "y": 610.0, "style": { "color": "{color.faint}" } }
        })
    );
    assert_eq!(
        doc["breakpoints"]["md"]["overrides"]
            .as_object()
            .unwrap()
            .len(),
        1
    );

    // Undoing the only thing a state says removes it.
    edit::set_field_at(
        &mut p,
        "s",
        "list",
        "visible",
        json!(false),
        At::State("error"),
    )
    .unwrap();
    edit::set_field_at(
        &mut p,
        "s",
        "list",
        "visible",
        json!(null),
        At::State("error"),
    )
    .unwrap();
    assert!(stored(&p)["states"].get("error").is_none());
    // `default` is the design itself.
    edit::set_field_at(&mut p, "s", "list", "x", json!(5), At::state("default")).unwrap();
    assert_eq!(stored(&p)["children"][0]["x"], 5.0);
    let fixed = edit::set_field_at(&mut p, "s", "list", "id", json!("x"), at).unwrap_err();
    assert!(fixed.to_string().contains("in a state"), "{fixed}");
}

#[test]
fn a_state_orders_layers_in_frames() {
    let (_dir, mut p) = project(json!({}), json!({}));
    let at = At::State("empty");
    let order =
        |p: &Project| stored(p)["states"]["empty"]["overrides"]["list"]["childOrder"].clone();
    edit::reorder_node_at(&mut p, "s", "b", Some(0), at).unwrap();
    assert_eq!(order(&p), json!(["b", "a"]));
    // A layer only the state shows goes where it is asked to in that order.
    let new = serde_json::from_value(json!({ "id": "c", "type": "rect", "width": 1, "height": 1 }));
    edit::insert_node_at(&mut p, "s", Some("list"), Some(1), new.unwrap(), at).unwrap();
    assert_eq!(order(&p), json!(["b", "c", "a"]));
    edit::reorder_node_at(&mut p, "s", "b", None, at).unwrap();
    assert_eq!(order(&p), json!(null));

    // The base order, where a breakpoint has another one, is worth saying.
    edit::reorder_node_at(&mut p, "s", "b", Some(0), Some("md")).unwrap();
    let base: Vec<Value> = stored(&p)["children"][0]["children"]
        .as_array()
        .unwrap()
        .clone();
    let base: Vec<Value> = base.iter().map(|n| n["id"].clone()).collect();
    edit::set_field_at(&mut p, "s", "list", "childOrder", json!(base), at).unwrap();
    assert_eq!(order(&p), json!(base));

    let top = edit::reorder_node_at(&mut p, "s", "title", Some(0), at).unwrap_err();
    assert!(top.to_string().contains("in a frame"), "{top}");
}

#[test]
fn edits_leave_a_state_that_shows_another_screen_alone() {
    let (_dir, mut p) = project(json!({ "error": { "screen": "next" } }), json!({}));
    let before = stored(&p);
    let at = At::State("error");
    let e = edit::set_field_at(&mut p, "s", "list", "x", json!(1), at).unwrap_err();
    assert!(
        e.to_string().contains("shows another screen, `next`"),
        "{e}"
    );
    assert!(edit::set_mode(&mut p, "s", None, "theme", None, at).is_err());
    assert_eq!(stored(&p), before);
}

#[test]
fn what_a_state_says_and_what_a_layer_does_change_field_by_field() {
    let (_dir, mut p) = project(empty(), json!({ "notes": ["Scrolls."] }));
    let change =
        object(json!({ "when": "No room is free.", "announce": null, "focus": "message" }));
    edit::set_state(&mut p, "s", "empty", &change).unwrap();
    let state = &stored(&p)["states"]["empty"];
    assert_eq!(state["when"], "No room is free.");
    assert_eq!(state["focus"], "message");
    assert!(state.get("announce").is_none());
    assert_eq!(state["overrides"], empty()["empty"]["overrides"]);
    let wrong = edit::set_state(&mut p, "s", "empty", &object(json!({ "focus": 3 }))).unwrap_err();
    assert!(wrong.to_string().contains("`focus`"), "{wrong}");

    let does = object(json!({ "action": "Looks again.", "shows": "empty", "rules": ["One tap"] }));
    edit::set_layer_behavior(&mut p, "s", "go", &does).unwrap();
    edit::set_layer_behavior(&mut p, "s", "go", &object(json!({ "rules": null }))).unwrap();
    let behavior = &stored(&p)["behavior"];
    assert_eq!(behavior["notes"], json!(["Scrolls."]));
    assert_eq!(
        behavior["layers"]["go"],
        json!({ "action": "Looks again.", "shows": "empty" })
    );
    let nothing = object(json!({ "action": null, "shows": null }));
    edit::set_layer_behavior(&mut p, "s", "go", &nothing).unwrap();
    edit::set_behavior_notes(&mut p, "s", Vec::new()).unwrap();
    edit::remove_state(&mut p, "s", "empty").unwrap();
    assert!(stored(&p).get("behavior").is_none() && stored(&p).get("states").is_none());
    assert!(edit::remove_state(&mut p, "s", "empty").is_err());
}

#[test]
fn a_state_says_how_far_it_is_and_what_a_screen_reader_learns() {
    let mut all = empty();
    all["empty"]["focus"] = json!("go");
    all["error"] = json!({ "screen": "next", "focus": "done" });
    all["offline"] = json!({ "when": "No connection." });
    all["signed-out"] = json!({ "notNeeded": "Always signed in." });
    all["full"] = json!({ "when": "All are taken." });
    let (_dir, p) = project(all, json!({}));
    let progress = json!(states::progress(&p.screens["s"].doc));
    assert_eq!(
        progress,
        json!({
            "empty": "designed", "error": "designed", "full": "described", "loading": "notMentioned",
            "no-permission": "notMentioned", "offline": "described", "partial": "notMentioned",
            "signed-out": "notNeeded"
        })
    );
    assert_eq!(states::arrival(&p, &shown(&p, None, None)), None);
    let arrival = states::arrival(&p, &shown(&p, Some("md"), Some("empty"))).unwrap();
    assert_eq!(
        json!(arrival),
        json!({ "state": "empty", "announce": "No rooms", "focus": { "node": "go", "role": "button", "name": "Go" } })
    );
}

#[test]
fn a_state_can_get_another_name() {
    let states = json!({
        "error": { "overrides": { "message": { "visible": true } }, "announce": "It broke" },
        "empty": { "notNeeded": "There is always a room" },
    });
    let does = json!({ "layers": { "go": { "action": "Tries again", "shows": "error" } } });
    let (_dir, mut p) = project(states, does);
    let refused = |r: Result<(), edit::EditError>| r.unwrap_err().to_string();
    assert!(refused(edit::rename_state(&mut p, "s", "error", "empty")).contains("already has"));
    assert!(refused(edit::rename_state(&mut p, "s", "error", " ")).contains("needs a name"));
    assert!(refused(edit::rename_state(&mut p, "s", "none", "other")).contains("no state"));
    edit::rename_state(&mut p, "s", "error", "offline").unwrap();
    let s = &p.screen("s").unwrap().doc;
    assert_eq!(s.states.keys().collect::<Vec<_>>(), ["empty", "offline"]);
    assert_eq!(s.states["offline"].announce.as_deref(), Some("It broke"));
    assert_eq!(s.behavior.layers["go"].shows.as_deref(), Some("offline"));
}
