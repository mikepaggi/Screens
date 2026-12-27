//! How a component looks when it is hovered, focused, disabled and so on.
//! [`applied`] says which looks an instance has and in what order;
//! [`crate::resolve::fill_component`] applies them, and [`check`] checks what a
//! component's file says about them.

use crate::a11y;
use crate::diagnostic::Diagnostic;
use crate::model::*;
use crate::project::{Loaded, Project};
use crate::resolve::{TextMeasurer, View, fill_component, given_props, resolve_view};
use crate::validate::same_problem;
use serde::Serialize;
use serde_json::{Map, Value as Json, json};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// The suggested states, in the order they apply: later ones win. Focus is
/// last so that nothing hides it. Other states come after `selected`.
pub const SUGGESTED: [&str; 6] = [
    "hover", "pressed", "selected", "invalid", "disabled", "focus",
];

pub const FOCUS: &str = "focus";
pub const DISABLED: &str = "disabled";
const INVALID: &str = "invalid";

/// What a control that can't be used does not show.
const NOT_DISABLED: [&str; 3] = ["hover", "pressed", "invalid"];

/// What the person or their device does, which code has no prop for.
pub(crate) const BY_PLATFORM: [&str; 3] = ["hover", "pressed", FOCUS];

/// Between the states of a combination, such as `invalid+focus`.
const AND: char = '+';

/// Where a state comes in the order. States that aren't suggested are sorted
/// by name.
fn place(name: &str) -> (usize, &str) {
    let after = SUGGESTED.iter().position(|s| *s == "selected").unwrap_or(0);
    match SUGGESTED.iter().position(|s| *s == name) {
        Some(i) if i > after => (i + 1, ""),
        Some(i) => (i, ""),
        None => (after + 1, name),
    }
}

/// The states that are on, each once and in order, without those a disabled
/// control ignores.
pub fn on<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<&'a str> {
    let names: BTreeSet<&str> = names.into_iter().collect();
    let disabled = names.contains(DISABLED);
    let mut on: Vec<&str> = names
        .into_iter()
        .filter(|n| !(disabled && NOT_DISABLED.contains(n)))
        .collect();
    on.sort_by_key(|n| place(n));
    on
}

/// The entries of a component's `states` that apply when `names` are on, in
/// order: each state, then each combination of them.
pub fn applied<'a>(comp: &'a Component, names: &[String]) -> Vec<(&'a str, &'a ComponentState)> {
    let given: BTreeSet<&str> = names.iter().map(String::as_str).collect();
    let single = on(given.iter().copied());
    let mut out: Vec<(&str, &ComponentState)> = comp
        .states
        .iter()
        .map(|(name, state)| (name.as_str(), state))
        .filter(|(name, _)| match name.contains(AND) {
            false => single.contains(name),
            // One that names `disabled` says what it looks like together with
            // a state that is ignored otherwise.
            true => {
                let ignored = given.contains(DISABLED) && !name.split(AND).any(|n| n == DISABLED);
                let from = |n: &str| match ignored {
                    true => single.contains(&n),
                    false => given.contains(n),
                };
                name.split(AND).all(from)
            }
        })
        .collect();
    out.sort_by_key(|(name, _)| order_key(name));
    out
}

fn order_key(name: &str) -> (usize, Vec<(usize, &str)>) {
    let places: Vec<_> = name.split(AND).map(place).collect();
    (places.len(), places)
}

/// Every state a component has a look or a description for, in the order they
/// apply, so that an agent can tell which one wins.
pub fn in_order(comp: &Component) -> Vec<&str> {
    let mut names: Vec<&str> = comp.states.keys().map(String::as_str).collect();
    names.sort_by_key(|n| order_key(n));
    names
}

/// `name` with the states of a combination in order: `invalid+focus` for
/// `focus+invalid`.
pub fn canonical(name: &str) -> String {
    let mut parts: Vec<&str> = name.split(AND).collect();
    parts.sort_by_key(|n| place(n));
    parts.dedup();
    parts.join("+")
}

/// A layer of a component as one of its looks shows it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct LookLayer {
    pub id: String,
    pub name: Option<String>,
    pub kind: NodeType,
    /// How many layers it is in.
    pub depth: usize,
    /// Its fields as they are in the look, without `children`.
    pub shown: Json,
    /// The fields the look itself changes, such as `style.color`. One it takes
    /// away is not in `shown`.
    pub changed: Vec<String>,
}

/// The layers of a component in the state `name`, which it may have no look
/// for yet: for one `variant`, a prop and its value, or whatever the variant,
/// which is shown with the default props.
pub fn look(comp: &Component, name: &str, variant: Option<(&str, &str)>) -> Vec<LookLayer> {
    let mut comp = comp.clone();
    let mut props = given_props(&comp, None);
    let mut own = NodeOverrides::new();
    if let Some(state) = comp.states.get_mut(name) {
        own = match variant {
            Some((prop, value)) => {
                let by_value = state.variants.get(prop);
                let own = by_value.and_then(|v| v.get(value)).cloned();
                own.unwrap_or_default()
            }
            None => {
                // They would hide what is changed for every variant.
                state.variants.clear();
                state.overrides.clone()
            }
        };
    }
    if let Some((prop, value)) = variant {
        props.insert(prop.to_owned(), json!(value));
    }
    let names: Vec<String> = name.split(AND).map(str::to_owned).collect();
    let root = fill_component(&comp, &props, &names, |_, _, _| {});
    // What can't be read is reported as a problem with the component.
    let root = root.unwrap_or(comp.root);

    fn leaves(fields: &Map<String, Json>, within: &str, out: &mut Vec<String>) {
        for (key, value) in fields {
            match value {
                Json::Object(inner) => leaves(inner, &format!("{within}{key}."), out),
                _ => out.push(format!("{within}{key}")),
            }
        }
    }
    fn go(node: &Node, depth: usize, own: &NodeOverrides, out: &mut Vec<LookLayer>) {
        let mut shown = json!(node);
        if let Some(fields) = shown.as_object_mut() {
            fields.remove("children");
        }
        let mut changed = Vec::new();
        if let Some(fields) = own.get(&node.id) {
            leaves(fields, "", &mut changed);
        }
        out.push(LookLayer {
            id: node.id.clone(),
            name: node.name.clone(),
            kind: node.kind,
            depth,
            shown,
            changed,
        });
        for child in &node.children {
            go(child, depth + 1, own, out);
        }
    }
    let mut out = Vec::new();
    go(&root, 0, &own, &mut out);
    out
}

/// The states an instance's `states` can list: those of its component, without
/// the combinations.
fn has(comp: &Component, name: &str) -> bool {
    !name.contains(AND) && comp.states.contains_key(name)
}

/// What is wrong with the `states` of an instance of `comp`.
pub(crate) fn check_instance(comp: &Component, names: &[String]) -> Vec<Diagnostic> {
    let id = &comp.id;
    let unknown = names.iter().filter(|n| !has(comp, n));
    unknown
        .map(|name| {
            if name.contains(AND) {
                let parts: Vec<_> = name.split(AND).map(|n| format!("\"{n}\"")).collect();
                Diagnostic::error(
                    "unknown-state",
                    format!(
                        "list the states of `{name}` on their own: [{}]",
                        parts.join(", ")
                    ),
                )
            } else if SUGGESTED.contains(&name.as_str()) {
                Diagnostic::warning(
                    "unknown-state",
                    format!("`{id}` has no look for `{name}`, so it is drawn as it normally is"),
                )
            } else {
                Diagnostic::error("unknown-state", format!("`{id}` has no state `{name}`"))
            }
        })
        .collect()
}

fn said(text: &Option<String>) -> bool {
    text.as_deref().is_some_and(|t| !t.trim().is_empty())
}

/// Checks what a component's file says about its states. `ids` are its layers.
pub(crate) fn check(project: &Project, comp: &Component, ids: &HashSet<&str>) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for (name, state) in &comp.states {
        let found = check_state(project, comp, ids, name, state);
        diags.extend(found.into_iter().map(|d| d.in_state(name)));
    }
    for (framework, binding) in &comp.code {
        for name in binding.states.keys() {
            let why = if BY_PLATFORM.contains(&name.as_str()) {
                "which the platform sets, so there is no prop for it"
            } else if !has(comp, name) {
                "which the component does not have"
            } else {
                continue;
            };
            diags.push(Diagnostic::error(
                "code-binding",
                format!("`code.{framework}.states` maps `{name}`, {why}"),
            ));
        }
    }
    diags
}

fn check_state(
    project: &Project,
    comp: &Component,
    ids: &HashSet<&str>,
    name: &str,
    state: &ComponentState,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let mut error = |code: &str, message: String| diags.push(Diagnostic::error(code, message));
    let parts: Vec<&str> = name.split(AND).collect();
    if parts.iter().any(|p| p.trim().is_empty() || *p == "default") {
        error(
            "state-name",
            format!("`{name}` can't be a state; `default` is the component's own design"),
        );
    } else if parts.len() > 1 {
        for part in &parts {
            if !SUGGESTED.contains(part) && !comp.states.contains_key(*part) {
                error("state-name", format!("there is no state `{part}`"));
            }
        }
        let mut sorted = parts.clone();
        sorted.sort_by_key(|n| place(n));
        sorted.dedup();
        if sorted != parts {
            let name = sorted.join("+");
            error("state-name", format!("write the states in order: `{name}`"));
        }
    } else if !said(&state.when) && !SUGGESTED.contains(&name) {
        let known = SUGGESTED.join("`, `");
        error(
            "state-when",
            format!(
                "`{name}` needs a `when` that says what causes it, as it is not one of the suggested states (`{known}`)"
            ),
        );
    }
    if *state == ComponentState::default() {
        error(
            "state-when",
            format!("`{name}` says nothing; add a `when` or `overrides`"),
        );
    }
    if let Some(text) = &state.announce {
        for id in project.strings.fill(text, None).unknown {
            error(
                "unknown-string",
                format!("`announce`: there is no string `{id}`"),
            );
        }
        for prop in text.split("{props.").skip(1) {
            let prop = prop.split('}').next().unwrap_or_default();
            if !comp.props.contains_key(prop) {
                error(
                    "unknown-prop",
                    format!("`announce`: there is no prop `{prop}`"),
                );
            }
        }
    }
    let base = json!(comp.root);
    let mut check_overrides = |all: &NodeOverrides, at: &str| {
        for (node, fields) in all {
            if !ids.contains(node.as_str()) {
                error("state-node", format!("{at} there is no layer `{node}`"));
                continue;
            }
            for fixed in ["id", "type", "children", "component", "slot", "childOrder"] {
                if fields.contains_key(fixed) {
                    error(
                        "state-field",
                        format!("{at} `{fixed}` of `{node}` can't change in a state"),
                    );
                }
            }
            let mut tree = base.clone();
            crate::breakpoints::patch(&mut tree, node, fields);
            if let Err(e) = serde_json::from_value::<Node>(tree) {
                error("state-field", format!("{at} `{node}`: {e}"));
            }
        }
    };
    check_overrides(&state.overrides, "`overrides`:");
    for (prop, by_value) in &state.variants {
        for (value, overrides) in by_value {
            check_overrides(overrides, &format!("`{prop}={value}`:"));
        }
    }
    diags.extend(check_variants(comp, &state.variants));
    diags
}

/// Checks that variants, of a component or in one of its states, are for the
/// options of an enum prop.
pub(crate) fn check_variants(comp: &Component, variants: &Variants) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for (prop, by_value) in variants {
        let Some(def) = comp.props.get(prop).filter(|d| d.kind == PropType::Enum) else {
            diags.push(Diagnostic::error(
                "variant",
                format!("variants must be keyed by an enum prop; `{prop}` is not one"),
            ));
            continue;
        };
        for value in by_value.keys().filter(|v| !def.options.contains(v)) {
            diags.push(Diagnostic::error(
                "variant",
                format!("variant `{prop}={value}` is not one of the prop's options"),
            ));
        }
    }
    diags
}

/// Names people give the state a switch, checkbox, radio button or tab has when
/// it is on, which a screen reader only knows as `selected`.
const MEANS_SELECTED: [&str; 7] = [
    "on", "checked", "active", "chosen", "ticked", "toggled", "current",
];

/// Whether the component itself can be on or off.
fn is_choice(node: &Node) -> bool {
    let role = node.a11y.as_ref().and_then(|a| a.role);
    matches!(
        role,
        Some(Role::Switch | Role::Checkbox | Role::Radio | Role::Tab)
    ) || node.children.iter().any(is_choice)
}

/// Whether someone can use the component itself: it, or a layer that is not in
/// another component, has an interactive role.
fn is_control(node: &Node) -> bool {
    let role = node.a11y.as_ref().and_then(|a| a.role);
    role.is_some_and(Role::is_interactive) || node.children.iter().any(is_control)
}

/// Warnings about looks that some people can't see: no visible focus, states
/// shown by color alone, and being on under a name that isn't read out.
pub(crate) fn check_visible(comp: &Component) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let shows_nothing = |name: &str| {
        let all = looks_without(comp, &[name.to_owned()], &["a11y", "id"]);
        all.is_none_or(|(normal, state)| normal == state)
    };
    if is_control(&comp.root) && shows_nothing(FOCUS) {
        diags.push(Diagnostic::warning(
            "a11y-focus-visible",
            "people who use a keyboard can't see when this has the focus; add a `focus` state, such as an `outline` with 3:1 contrast",
        ));
    }
    if is_choice(&comp.root) && !comp.states.contains_key("selected") {
        let on = |name: &&String| MEANS_SELECTED.contains(&name.to_lowercase().as_str());
        for name in comp.states.keys().filter(on) {
            let message = format!(
                "a screen reader doesn't say that this is on, as it doesn't know the state `{name}`; call it `selected`"
            );
            diags.push(Diagnostic::warning("a11y-selected", message).in_state(name));
        }
    }
    for name in ["selected", "invalid"] {
        if !comp.states.contains_key(name) || shows_nothing(name) {
            continue;
        }
        let colors = ["a11y", "id", "fill", "stroke", "color", "opacity"];
        if looks_without(comp, &[name.to_owned()], &colors)
            .is_some_and(|(normal, state)| normal == state)
        {
            let message = format!(
                "`{name}` is shown by color alone, which some people can't see; also change a shape, an icon, a weight or a text"
            );
            diags.push(Diagnostic::warning("a11y-color-only", message).in_state(name));
        }
    }
    diags
}

/// The component's layers in its normal design and in a state, without some
/// fields.
fn looks_without(comp: &Component, states: &[String], fields: &[&str]) -> Option<(Json, Json)> {
    fn strip(value: &mut Json, fields: &[&str]) {
        match value {
            Json::Object(all) => {
                all.retain(|k, _| !fields.contains(&k.as_str()));
                all.values_mut().for_each(|v| strip(v, fields));
            }
            Json::Array(all) => all.iter_mut().for_each(|v| strip(v, fields)),
            _ => {}
        }
    }
    let props = given_props(comp, None);
    let look = |states: &[String]| {
        let root = fill_component(comp, &props, states, |_, _, _| {}).ok()?;
        let mut root = json!(root);
        strip(&mut root, fields);
        Some(root)
    };
    Some((look(&[])?, look(states)?))
}

/// A look to check: a state, or none, with the default props or one other
/// value of a prop.
struct Look<'a> {
    component: &'a Component,
    file: &'a str,
    state: Option<&'a str>,
    /// `prop=value`.
    variant: Option<String>,
    instance: Json,
}

/// Draws every state of the project's own components, in each variant and mode,
/// and gives them the checks a screen gets. Reports what the normal design
/// doesn't have too, as that is reported where the component is used.
pub(crate) fn check_looks(project: &Project, measurer: &dyn TextMeasurer) -> Vec<Diagnostic> {
    let all = project.components.values();
    let own = all.filter(|c| !c.doc.states.is_empty() && !project.in_library(&c.path));
    let looks: Vec<Look> = own.flat_map(looks).collect();
    if looks.is_empty() {
        return Vec::new();
    }
    // One under the other, on the background of the first screen, which the
    // components' colors are likely made for.
    let gap = 48.0;
    // Lines around layers are only checked inside the screen.
    let tall = 1e6;
    let children: Vec<Json> = looks
        .iter()
        .enumerate()
        .map(|(i, look)| {
            let mut instance = look.instance.clone();
            instance["id"] = json!(format!("look-{i}"));
            instance
        })
        .collect();
    let fill = project.ordered_screens();
    let fill = fill.first().and_then(|s| s.doc.fill.clone());
    let doc = json!({
        "format": FORMAT_VERSION, "id": "looks", "name": "", "width": 480.0,
        "height": tall, "fill": fill,
        "children": [{
            "id": "stack", "type": "frame", "x": gap, "y": gap, "width": 384.0, "clip": false,
            "layout": { "direction": "column", "gap": gap }, "children": children,
        }],
    });
    let Ok(doc) = serde_json::from_value::<Screen>(doc) else {
        return Vec::new(); // A field that can't be used, reported elsewhere.
    };
    let alone = project.with_only_screen(Loaded {
        path: String::new(),
        doc,
    });

    // What each look has, without what the same variant has in no state.
    let found_in = |modes: &Modes| {
        let view = View {
            modes: modes.clone(),
            ..View::default()
        };
        let Ok((screen, _)) = resolve_view(&alone, "looks", &view, measurer) else {
            return Vec::new();
        };
        let mut by_look: BTreeMap<usize, Vec<Diagnostic>> = BTreeMap::new();
        for mut d in a11y::check_screen(&screen, &project.manifest.rules) {
            let Some(node) = d.node.as_deref() else {
                continue; // About a whole screen, such as its headings.
            };
            let (look, inner) = node.split_once('/').unwrap_or((node, ""));
            let Some(i) = look.strip_prefix("look-").and_then(|i| i.parse().ok()) else {
                continue;
            };
            let look: &Look = &looks[i];
            let node = match inner {
                "" => look.component.root.id.clone(),
                inner => inner.to_owned(),
            };
            d.node = Some(node);
            d.file = Some(look.file.to_owned());
            by_look.entry(i).or_default().push(d);
        }
        // A border that says something is wrong has to be seen. One that is the
        // same as normally says nothing.
        let borders = a11y::border_contrasts(&screen);
        for (i, look) in looks.iter().enumerate() {
            let parts: Vec<&str> = look.state.unwrap_or_default().split(AND).collect();
            if !parts.contains(&INVALID) || parts.contains(&DISABLED) {
                continue;
            }
            let same =
                |l: &Look| l.file == look.file && l.state.is_none() && l.variant == look.variant;
            let normal = (0..i).rev().find(|&j| same(&looks[j]));
            let id = format!("look-{i}");
            for (node, (ratio, color, bg)) in &borders {
                let inner = match node.strip_prefix(&id) {
                    Some("") => "",
                    Some(rest) if rest.starts_with('/') => rest,
                    _ => continue,
                };
                let before = normal.and_then(|j| borders.get(&format!("look-{j}{inner}")));
                if before.is_some_and(|b| b.1 == *color) || ratio + 1e-9 >= a11y::FOCUS_CONTRAST {
                    continue;
                }
                let node = match inner.trim_start_matches('/') {
                    "" => &look.component.root.id,
                    inner => inner,
                };
                let message = format!(
                    "the border that shows it is wrong has {ratio:.2}:1 contrast ({color} on {bg}); WCAG needs {}:1",
                    a11y::FOCUS_CONTRAST
                );
                let d = Diagnostic::warning("a11y-border-contrast", message);
                let d = d.in_file(look.file).at_node(node);
                by_look.entry(i).or_default().push(d);
            }
        }
        let mut out = Vec::new();
        for (&i, found) in &by_look {
            let look = &looks[i];
            let Some(state) = look.state else { continue };
            let look_at = |state: Option<&str>, variant: &Option<String>| {
                let same =
                    |l: &Look| l.file == look.file && l.state == state && l.variant == *variant;
                (0..i).rev().find(|&j| same(&looks[j]))
            };
            // What the normal design has is reported where it is used, and what
            // the default props have in this state is reported once.
            let known = [look_at(None, &look.variant), look_at(Some(state), &None)];
            let known: Vec<&Diagnostic> = known
                .into_iter()
                .flatten()
                .filter_map(|j| by_look.get(&j))
                .flatten()
                .collect();
            for d in found {
                if known.iter().any(|n| same_problem(n, d)) {
                    continue;
                }
                let mut d = d.clone().in_state(state);
                if let Some(variant) = &look.variant {
                    d.message = format!("with `{variant}`: {}", d.message);
                }
                out.push(d);
            }
        }
        out
    };
    let same = |a: &Diagnostic, b: &Diagnostic| a.state == b.state && same_problem(a, b);
    let mut diags = found_in(&Modes::new());
    for (c, mode) in project.modes.variations() {
        let modes = Modes::from([(c.name.clone(), mode.to_owned())]);
        for d in found_in(&modes) {
            if !diags.iter().any(|b| b.modes.is_empty() && same(b, &d)) {
                diags.push(d.in_mode(&c.name, mode));
            }
        }
    }
    // The default props come first: the same problem in a variant says no more.
    let mut out: Vec<Diagnostic> = Vec::new();
    for d in diags {
        if !out.contains(&d) {
            out.push(d);
        }
    }
    out
}

/// The normal design with the default props and with each other value a variant
/// is for, each followed by the states.
fn looks(loaded: &Loaded<Component>) -> Vec<Look<'_>> {
    let comp = &loaded.doc;
    let defaults = given_props(comp, None);
    let mut variants: Vec<Option<(&String, &String)>> = vec![None];
    let mut seen = BTreeSet::new();
    let inside = comp.states.values().map(|s| &s.variants);
    for (prop, by_value) in inside.chain([&comp.variants]).flatten() {
        for value in by_value.keys() {
            let default = defaults.get(prop).and_then(Json::as_str) == Some(value);
            if !default && seen.insert((prop, value)) {
                variants.push(Some((prop, value)));
            }
        }
    }
    let states: Vec<Option<&str>> = std::iter::once(None)
        .chain(in_order(comp).into_iter().map(Some))
        .collect();
    let mut out = Vec::new();
    for variant in variants {
        for &state in &states {
            let mut props = Map::new();
            // A text it needs is given where it is used.
            for (name, def) in &comp.props {
                if def.default.is_none() && def.kind == PropType::String {
                    props.insert(name.clone(), json!("Text"));
                }
            }
            if let Some((prop, value)) = variant {
                props.insert(prop.clone(), json!(value));
            }
            let names: Vec<&str> = state.into_iter().flat_map(|s| s.split(AND)).collect();
            out.push(Look {
                component: comp,
                file: &loaded.path,
                state,
                variant: variant.map(|(prop, value)| format!("{prop}={value}")),
                instance: json!({
                    "type": "instance", "component": comp.id, "visible": true,
                    "props": props, "states": names,
                }),
            });
        }
    }
    out
}
