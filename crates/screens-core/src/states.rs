//! What a screen shows when it is not in its normal state, and what its
//! controls do. [`crate::breakpoints::screen_in_state`] applies a state; this
//! checks what a file says about states and behavior.

use crate::a11y::{A11yEntry, accessibility_tree};
use crate::diagnostic::Diagnostic;
use crate::model::{Area, Node, NodeType, Screen, ScreenState};
use crate::project::{Loaded, Project};
use crate::resolve::{EstimateMeasurer, ResolvedScreen, View, resolve_view};
use crate::spans::link_id;
use crate::validate::STATE_FOCUS;
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};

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

/// How far a screen has got with one state.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Progress {
    /// It has a look, on this screen or another.
    Designed,
    /// The screen only says when it happens.
    Described,
    /// The screen says why it never has it.
    NotNeeded,
    /// A suggested state that the screen says nothing about.
    NotMentioned,
}

/// Every suggested state and every other one the screen has, by name.
pub fn progress(screen: &Screen) -> BTreeMap<&str, Progress> {
    let missing = SUGGESTED_STATES.map(|name| (name, Progress::NotMentioned));
    let mut all = BTreeMap::from(missing);
    all.extend(screen.states.iter().map(|(name, state)| {
        let progress = match state {
            s if s.not_needed.is_some() => Progress::NotNeeded,
            s if s.is_designed() => Progress::Designed,
            _ => Progress::Described,
        };
        (name.as_str(), progress)
    }));
    all
}

/// What someone using a screen reader learns when a state appears.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Arrival {
    pub state: String,
    /// What is announced, in the language shown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub announce: Option<String>,
    /// The layer that gets focus. `None` leaves focus where it is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub focus: Option<Focus>,
    /// The controls that lead here and are then gone, so that whoever uses one
    /// loses their place: see [`lost_focus`]. Empty when `focus` says where
    /// they go.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub loses: Vec<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Focus {
    pub node: String,
    /// What is read there, if a screen reader reads that layer.
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub reads: Option<Reads>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Reads {
    pub role: crate::model::Role,
    pub name: String,
}

impl std::fmt::Display for Arrival {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.announce {
            Some(text) => write!(f, "Announces \"{text}\". ")?,
            None => write!(f, "Announces nothing. ")?,
        }
        match &self.focus {
            None if !self.loses.is_empty() => {
                let controls = quoted(&self.loses);
                write!(
                    f,
                    "Focus is lost after using {controls}, which this state hides."
                )
            }
            None => write!(f, "Focus stays where it is."),
            Some(Focus { node, reads: None }) => write!(f, "Focus moves to `{node}`."),
            Some(Focus {
                node,
                reads: Some(r),
            }) => write!(f, "Focus moves to `{node}`, \"{}\".", r.name),
        }
    }
}

/// `a`, or `a` and `b`.
fn quoted(ids: &[String]) -> String {
    let ids: Vec<String> = ids.iter().map(|id| format!("`{id}`")).collect();
    match ids.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => ids.concat(),
    }
}

/// The controls whose behavior shows the state `name` and that are not there
/// once it does, at a breakpoint or the base design: the keyboard focus on one
/// is lost. Only those that can be used there, in the normal design or another
/// state. Empty when the state has a `focus`, or no design.
pub fn lost_focus(
    project: &Project,
    screen_id: &str,
    breakpoint: Option<&str>,
    name: &str,
) -> Vec<String> {
    let Some(screen) = project.screen(screen_id).map(|s| &s.doc) else {
        return Vec::new();
    };
    let state = screen.states.get(name);
    let Some(state) = state.filter(|s| s.is_designed() && s.focus.is_none()) else {
        return Vec::new();
    };
    let leads = screen.behavior.layers.iter();
    let leads = leads.filter(|(_, does)| does.shows.as_deref() == Some(name));
    let mut lost: Vec<&String> = leads.map(|(id, _)| id).collect();
    if lost.is_empty() {
        return Vec::new();
    }
    // What is shown doesn't depend on how wide text is.
    let shown = |state: Option<&str>| -> Option<HashSet<String>> {
        let view = View {
            breakpoint,
            state,
            ..View::default()
        };
        let (resolved, _) = resolve_view(project, screen_id, &view, &EstimateMeasurer).ok()?;
        let ids = resolved.walk().into_iter().flat_map(|(n, _)| {
            let links = n.text.iter().flat_map(|t| t.links());
            let links = links.map(|l| link_id(&n.id, &l.name));
            std::iter::once(n.id.clone()).chain(links)
        });
        Some(ids.collect())
    };
    // Another screen has none of this one's controls.
    if state.screen.is_none() {
        let Some(after) = shown(Some(name)) else {
            return Vec::new();
        };
        lost.retain(|id| !after.contains(*id));
        if lost.is_empty() {
            return Vec::new();
        }
    }
    let others = screen.states.keys().filter(|s| *s != name);
    let before: HashSet<String> = std::iter::once(None)
        .chain(others.map(|s| Some(s.as_str())))
        .filter_map(shown)
        .flatten()
        .collect();
    lost.retain(|id| before.contains(*id));
    lost.into_iter().cloned().collect()
}

/// Warns where a state takes away the control that led to it: once for each
/// state, at the first of `layouts` (the base design or a breakpoint) with it.
pub(crate) fn check_lost_focus(
    project: &Project,
    loaded: &Loaded<Screen>,
    layouts: &[Option<&String>],
) -> Vec<Diagnostic> {
    let screen = &loaded.doc;
    let found = screen.states.keys().filter_map(|name| {
        layouts.iter().find_map(|at| {
            let lost = lost_focus(project, &screen.id, at.map(String::as_str), name);
            let first = lost.first()?;
            let mut d = Diagnostic::warning(
                "a11y-state-focus-lost",
                format!(
                    "{} {} hidden in this state after leading to it, so keyboard focus is lost; add `focus` to say where it goes",
                    quoted(&lost),
                    if lost.len() == 1 { "is" } else { "are" }
                ),
            )
            .at_node(first)
            .in_state(name)
            .in_file(&loaded.path);
            d.breakpoint = at.cloned();
            Some(d)
        })
    });
    found.collect()
}

/// What happens for a screen reader as the state that `resolved` shows
/// appears. `None` for a screen in its normal design.
pub fn arrival(project: &Project, resolved: &ResolvedScreen) -> Option<Arrival> {
    let name = resolved.state.as_ref()?;
    let state = project.screen(&resolved.id)?.doc.states.get(name)?;
    let locale = resolved.locale.as_deref();
    let announce = state.announce.as_ref();
    let announce = announce.map(|text| project.strings.fill(text, locale).text.into_owned());
    let focus = state.focus.as_ref().map(|node| {
        let order = accessibility_tree(resolved);
        let entry = order.into_iter().find(|e| e.node == *node);
        let reads = entry.map(|A11yEntry { role, name, .. }| Reads { role, name });
        Focus {
            node: node.clone(),
            reads,
        }
    });
    let loses = lost_focus(project, &resolved.id, resolved.breakpoint.as_deref(), name);
    Some(Arrival {
        state: name.clone(),
        announce,
        focus,
        loses,
    })
}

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
/// layer `title` in the component of the instance `card`, and `legal/terms` the
/// link `terms` in the text `legal`.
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
    let outer = find(nodes, instance);
    let text = outer.filter(|n| n.kind == NodeType::Text);
    if let Some(text) = text {
        let span = text.spans.get(inner);
        return span.is_some_and(|s| s.link == Some(true));
    }
    let instance = outer.filter(|n| n.kind == NodeType::Instance);
    let component = instance.and_then(|n| project.components.get(n.component.as_ref()?));
    component.is_some_and(|c| has_layer(project, &c.doc.root.children, inner))
}
