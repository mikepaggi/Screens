//! Component states: how they apply, how an outline is drawn, and what is
//! checked, read out and merged.

use screens_core::a11y::accessibility_tree;
use screens_core::component_states::{applied, in_order};
use screens_core::display::{DrawOp, display_list};
use screens_core::edit::{self, At};
use screens_core::merge::{Choices, Versions, merge};
use screens_core::model::{Component, Modes, Severity};
use screens_core::resolve::{EstimateMeasurer, ResolvedNode, ResolvedScreen, View, resolve_view};
use screens_core::validate::{validate_component, validate_project};
use screens_core::{Project, component_states, usages};
use serde_json::{Value, json};

/// A text field: its box is the control, and an error shows when invalid.
fn field(states: Value) -> Value {
    json!({
        "format": "screens/0", "id": "field", "name": "Field",
        "props": {
            "error": { "type": "string", "default": "Add an @" },
            "size": { "type": "enum", "options": ["m", "s"], "default": "m" }
        },
        "variants": { "size": { "s": { "box": { "height": 44 } } } },
        "states": states,
        "root": { "id": "field", "type": "frame", "width": 200, "layout": { "direction": "column" }, "children": [
            { "id": "box", "type": "frame", "width": "fill", "height": 48, "fill": "{color.paper}", "stroke": "{color.ink}", "a11y": { "role": "textfield", "label": "Email" },
                "layout": { "direction": "row" }, "children": [
                { "id": "value", "type": "text", "text": "sam", "style": { "color": "{color.ink}", "fontSize": 16 } }
            ] },
            { "id": "error", "type": "text", "text": "{props.error}", "visible": false, "style": { "color": "{color.ink}", "fontSize": 16 } }
        ] }
    })
}

fn looks() -> Value {
    json!({
        "hover": { "overrides": { "box": { "stroke": "{color.faint}" } } },
        "invalid": { "announce": "{props.error}", "overrides": { "box": { "stroke": "{color.red}" }, "error": { "visible": true } } },
        "disabled": { "overrides": { "value": { "style": { "color": "{color.faint}" } } } },
        "focus": { "overrides": { "box": { "outline": { "color": "{color.ink}", "width": 3, "offset": 1 } } } },
        "invalid+focus": { "overrides": { "box": { "outline": { "color": "{color.red}" } } } }
    })
}

fn project(component: Value, states: Value) -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let write = |rel: &str, v: Value| {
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
        json!({ "color": { "$type": "color", "ink": { "$value": "#111111" }, "paper": { "$value": "#ffffff" }, "faint": { "$value": "#eeeeee" }, "red": { "$value": "#b3261e" } } }),
    );
    write("components/field.json", component);
    write(
        "screens/s.json",
        json!({
            "format": "screens/0", "id": "s", "name": "S", "width": 390, "height": 800, "fill": "{color.paper}",
            "children": [{ "id": "card", "type": "frame", "x": 40, "y": 40, "layout": { "direction": "column" }, "children": [
                { "id": "title", "type": "text", "text": "Hi", "a11y": { "role": "heading", "level": 1 }, "style": { "color": "{color.ink}", "fontSize": 16 } },
                { "id": "email", "type": "instance", "component": "field", "states": states }
            ] }]
        }),
    );
    let project = Project::open(dir.path()).unwrap();
    (dir, project)
}

fn resolved(p: &Project) -> ResolvedScreen {
    resolve_view(p, "s", &View::default(), &EstimateMeasurer)
        .unwrap()
        .0
}

fn node(s: &ResolvedScreen, id: &str) -> Option<ResolvedNode> {
    s.walk()
        .into_iter()
        .find(|(n, _)| n.id == id)
        .map(|(n, _)| n.clone())
}

fn codes(diags: &[screens_core::Diagnostic]) -> Vec<String> {
    let mut all: Vec<String> = diags
        .iter()
        .map(|d| {
            let state = d.state.as_ref().map(|s| format!(" in {s}"));
            format!("{}{}", d.code, state.unwrap_or_default())
        })
        .collect();
    all.sort();
    all
}

#[test]
fn states_apply_in_order_whatever_order_they_are_listed_in() {
    let comp = |names: &[&str]| -> Component {
        let states: serde_json::Map<String, Value> = names
            .iter()
            .map(|n| (n.to_string(), json!({ "when": "x" })))
            .collect();
        serde_json::from_value(field(states.into())).unwrap()
    };
    let all = comp(&[
        "focus",
        "disabled",
        "invalid",
        "expanded",
        "selected",
        "pressed",
        "hover",
        "invalid+focus",
        "hover+focus",
        "invalid+disabled",
        "hover+invalid+focus",
    ]);
    assert_eq!(
        in_order(&all),
        [
            "hover",
            "pressed",
            "selected",
            "expanded",
            "invalid",
            "disabled",
            "focus",
            "hover+focus",
            "invalid+disabled",
            "invalid+focus",
            "hover+invalid+focus",
        ]
    );
    let on = |names: &[&str]| -> Vec<String> {
        let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
        let on = applied(&all, &names).into_iter();
        on.map(|(n, _)| n.to_owned()).collect()
    };
    // Three at once: each, then the pairs, then all of them.
    assert_eq!(
        on(&["focus", "invalid", "hover"]),
        [
            "hover",
            "invalid",
            "focus",
            "hover+focus",
            "invalid+focus",
            "hover+invalid+focus"
        ]
    );
    assert_eq!(
        on(&["focus", "selected", "hover"]),
        ["hover", "selected", "focus", "hover+focus"]
    );
    // Disabled ignores some, apart from combinations that name it.
    assert_eq!(
        on(&["disabled", "hover", "invalid", "focus"]),
        ["disabled", "focus", "invalid+disabled"]
    );
}

#[test]
fn an_instance_shows_its_states() {
    let (_d, p) = project(field(looks()), json!(["focus", "invalid"]));
    let s = resolved(&p);
    let red = p.tokens.color("color.red").unwrap();
    let shown = node(&s, "email/box").unwrap();
    let outline = shown.outline.unwrap();
    assert_eq!(
        (outline.color, outline.width, outline.offset),
        (red, 3.0, 1.0)
    );
    assert_eq!(shown.stroke.unwrap().0, red);
    assert!(node(&s, "email/error").is_some());
    assert_eq!(node(&s, "email").unwrap().states, ["invalid", "focus"]);

    let (_d, p) = project(field(looks()), json!([]));
    let s = resolved(&p);
    assert_eq!(node(&s, "email/box").unwrap().outline, None);
    assert!(node(&s, "email/error").is_none());
}

#[test]
fn a_variant_can_have_its_own_look_in_a_state() {
    let states = json!({ "focus": {
        "overrides": { "box": { "outline": { "color": "{color.ink}" } } },
        "variants": { "size": { "s": { "box": { "outline": null, "strokeWidth": 4 } } } }
    } });
    let (_d, mut p) = project(field(states), json!(["focus"]));
    assert!(node(&resolved(&p), "email/box").unwrap().outline.is_some());
    edit::set_field(&mut p, "s", "email", "props.size", json!("s")).unwrap();
    let small = node(&resolved(&p), "email/box").unwrap();
    assert_eq!(
        (small.outline, small.stroke.unwrap().1, small.rect.h),
        (None, 4.0, 44.0)
    );
}

#[test]
fn a_screen_state_overrides_the_states_of_an_instance() {
    let (_d, mut p) = project(field(looks()), json!(["focus"]));
    let loading = At::state("loading");
    edit::set_field_at(&mut p, "s", "email", "states", json!(["disabled"]), loading).unwrap();
    let view = View {
        state: Some("loading"),
        ..View::default()
    };
    let (s, _) = resolve_view(&p, "s", &view, &EstimateMeasurer).unwrap();
    assert_eq!(node(&s, "email").unwrap().states, ["disabled"]);
    assert_eq!(node(&resolved(&p), "email").unwrap().states, ["focus"]);
}

#[test]
fn an_outline_takes_no_space_and_is_not_cut_off() {
    let (_d, p) = project(field(looks()), json!(["focus"]));
    let (_d2, normal) = project(field(looks()), json!([]));
    let (with, without) = (resolved(&p), resolved(&normal));
    let rect = node(&with, "email/box").unwrap().rect;
    assert_eq!(rect, node(&without, "email/box").unwrap().rect);
    let ops = display_list(&with).ops;
    let at = ops.iter().position(
        |op| matches!(op, DrawOp::Shape { rect: r, .. } if r.w == rect.w + 8.0 && r.x == rect.x - 4.0),
    );
    let at = at.expect("the outline is drawn");
    // It is outside every frame that fits around it, and what comes later is
    // in them again.
    let depth = |ops: &[DrawOp]| {
        ops.iter().fold(0i32, |d, op| match op {
            DrawOp::PushClip { .. } => d + 1,
            DrawOp::PopClip => d - 1,
            _ => d,
        })
    };
    assert_eq!(depth(&ops[..at]), 0);
    assert_eq!(depth(&ops[..at + 1 + 2]), 2);
    assert_eq!(depth(&ops), 0);
}

#[test]
fn a_screen_reader_hears_the_states_of_a_control() {
    let (_d, p) = project(field(looks()), json!(["invalid", "focus"]));
    let tree = accessibility_tree(&resolved(&p));
    let entry = tree.iter().find(|e| e.node == "email/box").unwrap();
    assert_eq!(entry.states, ["invalid"]);
    assert_eq!(entry.announce.as_deref(), Some("Add an @"));
    // Only the control has them, not the text under it.
    assert!(
        tree.iter()
            .filter(|e| e.node != "email/box")
            .all(|e| e.states.is_empty())
    );
}

#[test]
fn a_component_with_good_states_has_no_problems() {
    let mut states = looks();
    states["hover"] = json!({ "overrides": { "box": { "strokeWidth": 2 } } });
    let (_d, p) = project(field(states), json!(["disabled"]));
    // The disabled text would fail, which is not checked.
    assert_eq!(codes(&validate_project(&p)), [] as [&str; 0]);
}

#[test]
fn what_people_cannot_see_is_a_warning() {
    let states = json!({
        "invalid": { "overrides": { "box": { "stroke": "{color.red}" } } },
        "hover": { "overrides": { "value": { "style": { "color": "{color.faint}" } } } },
        "focus": { "overrides": { "box": { "outline": { "color": "{color.faint}" } } } }
    });
    let (_d, p) = project(field(states), json!([]));
    let diags = validate_project(&p);
    assert_eq!(
        codes(&diags),
        [
            "a11y-color-only in invalid",
            "a11y-contrast in hover",
            "a11y-focus-contrast in focus"
        ]
    );
    let contrast = diags.iter().find(|d| d.code == "a11y-contrast").unwrap();
    assert_eq!(contrast.node.as_deref(), Some("value"));
    assert_eq!(contrast.file.as_deref(), Some("components/field.json"));
    assert_eq!(contrast.severity, Severity::Error);

    // No focus at all, or one that shows nothing.
    for states in [json!({}), json!({ "focus": { "when": "Tab" } })] {
        let (_d, p) = project(field(states), json!([]));
        assert_eq!(
            codes(&validate_component(&p, "field")),
            ["a11y-focus-visible"]
        );
    }
}

#[test]
fn a_problem_in_a_variant_says_which() {
    let mut states = looks();
    states["focus"]["variants"] =
        json!({ "size": { "s": { "value": { "style": { "color": "{color.faint}" } } } } });
    let (_d, p) = project(field(states), json!([]));
    let diags = validate_project(&p);
    let found = diags.iter().find(|d| d.code == "a11y-contrast").unwrap();
    assert!(
        found.message.starts_with("with `size=s`: "),
        "{}",
        found.message
    );
}

#[test]
fn mistakes_in_states_are_errors() {
    for (states, code) in [
        (
            json!({ "expanded": { "overrides": { "box": { "fill": "{color.red}" } } } }),
            "state-when in expanded",
        ),
        (json!({ "hover": {} }), "state-when in hover"),
        (
            json!({ "default": { "when": "x" } }),
            "state-name in default",
        ),
        (
            json!({ "focus+invalid": { "when": "x" } }),
            "state-name in focus+invalid",
        ),
        (
            json!({ "open+focus": { "when": "x" } }),
            "state-name in open+focus",
        ),
        (
            json!({ "hover": { "overrides": { "nope": { "opacity": 1 } } } }),
            "state-node in hover",
        ),
        (
            json!({ "hover": { "overrides": { "box": { "type": "rect" } } } }),
            "state-field in hover",
        ),
        (
            json!({ "hover": { "overrides": { "box": { "colour": "red" } } } }),
            "state-field in hover",
        ),
        (
            json!({ "hover": { "variants": { "size": { "xl": { "box": { "opacity": 1 } } } } } }),
            "variant in hover",
        ),
        (
            json!({ "invalid": { "announce": "{props.nope}" } }),
            "unknown-prop in invalid",
        ),
        (
            json!({ "invalid": { "announce": "{strings.nope}" } }),
            "unknown-string in invalid",
        ),
    ] {
        let mut all = states.clone();
        all["focus"] = looks()["focus"].clone();
        let (_d, p) = project(field(all), json!([]));
        let found = codes(&validate_component(&p, "field"));
        assert!(found.contains(&code.to_owned()), "{states}: {found:?}");
    }
    let mut comp = field(looks());
    comp["code"] = json!({ "react": { "name": "Field", "states": { "invalid": "isInvalid", "focus": "x", "selected": "y" } } });
    let (_d, p) = project(comp, json!([]));
    assert_eq!(
        codes(&validate_component(&p, "field")),
        ["code-binding", "code-binding"]
    );
}

#[test]
fn an_instance_can_only_show_states_there_are() {
    for (states, found) in [
        (json!(["selected"]), Some(Severity::Warning)),
        (json!(["open"]), Some(Severity::Error)),
        (json!(["invalid+focus"]), Some(Severity::Error)),
        (json!(["hover"]), None),
    ] {
        let mut looks = looks();
        looks["hover"] = json!({ "overrides": { "box": { "strokeWidth": 2 } } });
        let (_d, p) = project(field(looks), states.clone());
        let diags = validate_project(&p);
        let unknown = diags.iter().find(|d| d.code == "unknown-state");
        assert_eq!(unknown.map(|d| d.severity), found, "{states}: {diags:?}");
    }
    let (_d, mut p) = project(field(looks()), json!([]));
    edit::set_field(&mut p, "s", "title", "states", json!(["focus"])).unwrap();
    assert!(codes(&validate_project(&p)).contains(&"bad-field".to_owned()));
}

#[test]
fn a_preview_and_usages_have_the_states() {
    let (_d, p) = project(field(looks()), json!([]));
    let preview =
        usages::preview_component(&p, "field", None, &Modes::new(), None, &EstimateMeasurer);
    let marks = preview.unwrap().marks;
    let labels: Vec<_> = marks
        .iter()
        .map(|m| m.label.as_deref().unwrap_or("-"))
        .collect();
    assert_eq!(
        labels,
        [
            "-",
            "size=s",
            "state:hover",
            "state:invalid",
            "state:disabled",
            "state:focus",
            "state:invalid+focus"
        ]
    );
    // The error only shows when invalid, so that look is taller.
    assert!(marks[3].rect.h > marks[2].rect.h);
    assert_eq!(
        component_states::in_order(&p.components["field"].doc).len(),
        5
    );
}

#[test]
fn two_people_change_one_state() {
    let base = field(looks());
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    mine["states"]["hover"]["overrides"]["box"]["opacity"] = json!(0.9);
    theirs["states"]["hover"]["overrides"]["box"]["radius"] = json!(4);
    theirs["states"]["selected"] = json!({ "overrides": { "box": { "strokeWidth": 3 } } });
    let [b, m, t] = [&base, &mine, &theirs].map(|v| v.to_string().into_bytes());
    let versions = Versions {
        base: Some(&b),
        mine: Some(&m),
        theirs: Some(&t),
    };
    let out = merge("components/field.json", versions, &Choices::new());
    assert!(out.clashes.is_empty(), "{:?}", out.clashes);
    let doc: Value = serde_json::from_slice(&out.contents.unwrap()).unwrap();
    let hover = &doc["states"]["hover"]["overrides"]["box"];
    assert_eq!(
        hover,
        &json!({ "stroke": "{color.faint}", "opacity": 0.9, "radius": 4 })
    );
    assert_eq!(doc["states"]["selected"], theirs["states"]["selected"]);
    assert_eq!(doc["states"]["focus"], base["states"]["focus"]);
}

#[test]
fn a_faint_border_for_a_mistake_is_a_warning() {
    let invalid = |color: &str| {
        json!({
            "invalid": { "overrides": { "box": { "stroke": color, "strokeWidth": 2 } } },
            "focus": looks()["focus"].clone()
        })
    };
    let (_d, p) = project(field(invalid("{color.faint}")), json!([]));
    let found = validate_project(&p);
    assert_eq!(codes(&found), ["a11y-border-contrast in invalid"]);
    assert_eq!(found[0].node.as_deref(), Some("box"));
    assert_eq!(found[0].severity, Severity::Warning);
    let (_d, p) = project(field(invalid("{color.red}")), json!([]));
    assert_eq!(codes(&validate_project(&p)), [] as [&str; 0]);
}

/// Looks are drawn one under the other, and the last ones count too.
#[test]
fn lines_are_checked_in_every_look() {
    let thick = json!({ "overrides": { "box": { "strokeWidth": 2 } } });
    let mut states = json!({
        "invalid": { "overrides": { "box": { "stroke": "{color.faint}", "strokeWidth": 2 } } },
        "focus": { "overrides": { "box": { "outline": { "color": "{color.faint}" } } } }
    });
    for name in ["hover", "pressed", "selected"] {
        states[name] = thick.clone();
    }
    for i in 0..8 {
        states[format!("busy{i}")] = thick.clone();
        states[format!("busy{i}")]["when"] = json!("It is busy.");
    }
    let (_d, p) = project(field(states), json!([]));
    assert_eq!(
        codes(&validate_project(&p)),
        [
            "a11y-border-contrast in invalid",
            "a11y-focus-contrast in focus"
        ]
    );
}

fn set_look(
    p: &mut Project,
    name: &str,
    variant: Option<(&str, &str)>,
    (node, field): (&str, &str),
    value: Option<Value>,
) -> Result<(), String> {
    let look = edit::Look {
        component: "field",
        name,
        variant,
    };
    edit::set_look_field(p, look, node, field, value).map_err(|e| e.to_string())
}

#[test]
fn one_field_of_a_look_changes_and_goes_back() {
    let (dir, mut p) = project(field(looks()), json!({}));
    let saved = || {
        let text = std::fs::read_to_string(dir.path().join("components/field.json")).unwrap();
        serde_json::from_str::<Value>(&text).unwrap()["states"].clone()
    };
    let before = saved();
    // Beside what the look already changes on the layer.
    let offset = ("box", "outline.offset");
    set_look(&mut p, "focus", None, offset, Some(json!(4))).unwrap();
    let outline = &saved()["focus"]["overrides"]["box"]["outline"];
    assert_eq!(
        *outline,
        json!({ "color": "{color.ink}", "width": 3, "offset": 4 })
    );
    set_look(&mut p, "focus", None, offset, Some(json!(1))).unwrap();
    assert_eq!(saved()["focus"], before["focus"]);

    // For one variant only, and the state's name in any order.
    let small = Some(("size", "s"));
    let stroke = ("box", "stroke");
    set_look(&mut p, "focus+invalid", small, stroke, Some(Value::Null)).unwrap();
    let both = &saved()["invalid+focus"];
    assert_eq!(
        both["variants"]["size"]["s"],
        json!({ "box": { "stroke": null } })
    );
    assert_eq!(both["overrides"], before["invalid+focus"]["overrides"]);
    set_look(&mut p, "invalid+focus", small, stroke, None).unwrap();
    assert_eq!(saved(), before);

    // A state it had no look for, which goes again with its only change.
    let color = ("value", "style.color");
    set_look(&mut p, "pressed", None, color, Some(json!("{color.red}"))).unwrap();
    assert_eq!(
        saved()["pressed"],
        json!({ "overrides": { "value": { "style": { "color": "{color.red}" } } } })
    );
    set_look(&mut p, "pressed", None, color, None).unwrap();
    assert_eq!(saved(), before);
    // Dropping what isn't changed does nothing.
    set_look(&mut p, "pressed", small, color, None).unwrap();
    assert_eq!(saved(), before);

    let e = set_look(&mut p, "focus", None, ("nope", "fill"), None).unwrap_err();
    assert!(e.contains("no layer `nope`"), "{e}");
    let e = set_look(&mut p, "focus", None, ("box", "fill"), Some(json!("{oops"))).unwrap_err();
    assert!(e.contains("not a {token}"), "{e}");
    assert_eq!(saved(), before);
}

#[test]
fn a_look_says_what_each_layer_shows_and_what_it_changes() {
    let mut states = looks();
    states["hover"]["variants"] =
        json!({ "size": { "m": { "box": { "stroke": "{color.red}" } } } });
    states["invalid"]["overrides"]["box"]["radius"] = Value::Null;
    let mut doc = field(states);
    doc["root"]["children"][0]["radius"] = json!(8);
    let (_dir, p) = project(doc, json!({}));
    let comp = &p.components["field"].doc;
    let look = |name: &str, variant| component_states::look(comp, name, variant);

    let hover = look("hover", None);
    let layers: Vec<_> = hover.iter().map(|l| (l.id.as_str(), l.depth)).collect();
    assert_eq!(
        layers,
        [("field", 0), ("box", 1), ("value", 2), ("error", 1)]
    );
    // Not the one its default variant shows, which every variant doesn't have.
    assert_eq!(hover[1].shown["stroke"], "{color.faint}");
    assert_eq!(hover[1].changed, ["stroke"]);
    let medium = look("hover", Some(("size", "m")));
    assert_eq!(medium[1].shown["stroke"], "{color.red}");
    assert_eq!(medium[1].changed, ["stroke"]);
    let small = look("hover", Some(("size", "s")));
    assert_eq!(small[1].shown["height"], 44.0);
    assert_eq!(small[1].shown["stroke"], "{color.faint}");
    assert!(small[1].changed.is_empty());

    // With both states on, but only the changes of the combination itself.
    let both = look("invalid+focus", None);
    assert_eq!(both[1].shown["outline"]["color"], "{color.red}");
    assert_eq!(both[1].shown["outline"]["width"], 3.0);
    assert_eq!(both[1].shown["stroke"], "{color.red}");
    assert_eq!(both[1].changed, ["outline.color"]);
    // One taken away is changed and not shown.
    let invalid = look("invalid", None);
    assert_eq!(invalid[1].changed, ["stroke", "radius"]);
    assert_eq!(invalid[1].shown.get("radius"), None);
    // One there is no look for is as it normally is.
    let pressed = look("pressed", None);
    assert_eq!(pressed[1].shown["stroke"], "{color.ink}");
    assert!(pressed.iter().all(|l| l.changed.is_empty()));
}

#[test]
fn a_state_is_pictured_in_every_variant() {
    let (_dir, p) = project(field(looks()), json!({}));
    let modes = Modes::new();
    let shown =
        usages::preview_component(&p, "field", Some("focus"), &modes, None, &EstimateMeasurer);
    let marks: Vec<_> = shown
        .unwrap()
        .marks
        .into_iter()
        .map(|m| (m.label, m.state))
        .collect();
    let small = Some("size=s".to_owned());
    let focus = Some("focus".to_owned());
    assert_eq!(
        marks,
        [
            (None, None),
            (None, focus.clone()),
            (small.clone(), None),
            (small, focus)
        ]
    );
}

#[test]
fn a_switch_that_is_on_is_selected() {
    let control = |role: &str, states: Value| {
        let mut c = field(states);
        c["root"]["children"][0]["a11y"]["role"] = json!(role);
        project(c, json!([]))
    };
    let focus = json!({ "overrides": { "box": { "outline": { "color": "{color.ink}" } } } });
    let on = json!({ "when": "The setting is on", "overrides": { "box": { "strokeWidth": 3 } } });
    let found = |role: &str, states: Value| {
        let (_d, p) = control(role, states);
        codes(&validate_component(&p, "field"))
    };
    for name in ["on", "checked"] {
        let states = json!({ name: on, "focus": focus });
        assert_eq!(
            found("switch", states.clone()),
            [format!("a11y-selected in {name}")]
        );
        // It may mean something else for a control that isn't on or off.
        assert_eq!(found("button", states), [] as [&str; 0]);
    }
    // One that has `selected` too means something else by it.
    let both = json!({ "selected": on, "active": on, "focus": focus });
    assert_eq!(found("checkbox", both), [] as [&str; 0]);
}
