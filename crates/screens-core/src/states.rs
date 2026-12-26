//! What a screen shows when it is not in its normal state, and what its
//! controls do. [`crate::breakpoints::screen_in_state`] applies a state; this
//! checks what a file says about states and behavior.

use crate::diagnostic::Diagnostic;
use crate::model::{Area, Node, NodeType, Screen, ScreenState};
use crate::project::{Loaded, Project};
use crate::validate::STATE_FOCUS;

/// The screen's own design. No entry in `states` can have this name.
pub const DEFAULT_STATE: &str = "default";

/// The suggested states. Their names say when they happen, so only others
/// need a `when`.
pub const SUGGESTED_STATES: [&str; 7] = [
    "loading",
    "empty",
    "error",
    "partial",
    "offline",
    "no-permission",
    "signed-out",
];

/// Whether something was written in a field.
fn said(text: &Option<String>) -> bool {
    text.as_deref().is_some_and(|t| !t.trim().is_empty())
}

/// Checks a screen's `states` and `behavior`, apart from how the states look.
pub(crate) fn check_screen(project: &Project, loaded: &Loaded<Screen>) -> Vec<Diagnostic> {
    let screen = &loaded.doc;
    let mut diags = Vec::new();
    for (name, state) in &screen.states {
        let found = check_state(project, screen, name, state);
        diags.extend(found.into_iter().map(|d| d.in_state(name)));
    }
    if loaded.area() == Area::Production {
        for name in &project.manifest.rules.required_states {
            let state = screen.states.get(name);
            let settled = state.is_some_and(|s| s.is_designed() || said(&s.not_needed));
            if !settled && name != DEFAULT_STATE {
                diags.push(Diagnostic::warning(
                    "state-missing",
                    format!(
                        "the project requires the state `{name}`; design it, or say why it is not needed with `notNeeded`"
                    ),
                ));
            }
        }
    }
    check_behavior(project, screen, &mut diags);
    diags.into_iter().map(|d| d.in_file(&loaded.path)).collect()
}

fn check_state(
    project: &Project,
    screen: &Screen,
    name: &str,
    state: &ScreenState,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let mut error = |code: &str, message: String| diags.push(Diagnostic::error(code, message));
    if name == DEFAULT_STATE {
        error(
            "state-name",
            "`default` is the screen's own design; give the state another name".into(),
        );
    }
    if state.not_needed.is_some() {
        let alone = ScreenState {
            not_needed: state.not_needed.clone(),
            ..ScreenState::default()
        };
        if !said(&state.not_needed) {
            error(
                "state-fields",
                "`notNeeded` must say why the screen never has the state".into(),
            );
        }
        if *state != alone {
            error(
                "state-fields",
                "a state with `notNeeded` can't have other fields".into(),
            );
        }
        return diags;
    }
    if state.screen.is_some() && !state.overrides.is_empty() {
        error(
            "state-fields",
            "a state has `overrides` or `screen`, not both".into(),
        );
    }
    if !said(&state.when) {
        if !SUGGESTED_STATES.contains(&name) {
            let known = SUGGESTED_STATES.join("`, `");
            error(
                "state-when",
                format!(
                    "`{name}` needs a `when` that says what causes it, as it is not one of the suggested states (`{known}`)"
                ),
            );
        } else if !state.is_designed() {
            error(
                "state-when",
                format!("`{name}` says nothing; add a `when`, a design or `notNeeded`"),
            );
        }
    }
    // The layers are those of the screen shown.
    let mut shown = Some(screen);
    if let Some(id) = &state.screen {
        shown = project.screen(id).map(|s| &s.doc);
        if shown.is_none() {
            error("state-screen", format!("there is no screen `{id}`"));
        } else if *id == screen.id {
            error(
                "state-screen",
                "a state can't show the screen it is on; use `overrides`".into(),
            );
        }
    }
    if let (Some(id), Some(shown)) = (&state.focus, shown)
        && !has_layer(project, &shown.children, id)
    {
        error(STATE_FOCUS, format!("`focus`: there is no layer `{id}`"));
    }
    if let Some(text) = &state.announce {
        for id in project.strings.fill(text, None).unknown {
            error(
                "unknown-string",
                format!("`announce`: there is no string `{id}`"),
            );
        }
    }
    if state.is_designed() && !said(&state.announce) && state.focus.is_none() {
        diags.push(Diagnostic::warning(
            "a11y-state-silent",
            "someone using a screen reader may not learn that the screen changed; add `announce`, or `focus` to move them there",
        ));
    }
    diags
}

fn check_behavior(project: &Project, screen: &Screen, diags: &mut Vec<Diagnostic>) {
    for (id, does) in &screen.behavior.layers {
        let mut error = |code: &str, message: String| {
            diags.push(Diagnostic::error(code, message).at_node(id));
        };
        if !has_layer(project, &screen.children, id) {
            error(
                "behavior-node",
                format!("`behavior` is about `{id}`, which is not a layer on this screen"),
            );
        }
        if let Some(to) = &does.goes_to
            && project.screen(to).is_none()
        {
            error(
                "behavior-screen",
                format!("`goesTo`: there is no screen `{to}`"),
            );
        }
        if let Some(shows) = does.shows.as_ref().filter(|s| *s != DEFAULT_STATE) {
            match screen.states.get(shows) {
                None => error(
                    "behavior-state",
                    format!("`shows`: this screen has no state `{shows}`"),
                ),
                Some(state) if state.not_needed.is_some() => error(
                    "behavior-state",
                    format!("`shows`: this screen says it does not need the state `{shows}`"),
                ),
                Some(_) => {}
            }
        }
    }
}

/// Whether there is a layer with this id, hidden or not. `card/title` is the
/// layer `title` in the component of the instance `card`.
fn has_layer(project: &Project, nodes: &[Node], id: &str) -> bool {
    fn find<'a>(nodes: &'a [Node], id: &str) -> Option<&'a Node> {
        nodes.iter().find_map(|n| {
            let here = (n.id == id).then_some(n);
            here.or_else(|| find(&n.children, id))
        })
    }
    if find(nodes, id).is_some() {
        return true;
    }
    let Some((instance, inner)) = id.split_once('/') else {
        return false;
    };
    let instance = find(nodes, instance).filter(|n| n.kind == NodeType::Instance);
    let component = instance.and_then(|n| project.components.get(n.component.as_ref()?));
    component.is_some_and(|c| has_layer(project, &c.doc.root.children, inner))
}
