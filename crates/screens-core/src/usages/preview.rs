//! Pictures of a component on its own, and of one place that uses it.
//!
//! Only screens can be drawn, so a component is put on a screen made for the
//! purpose, and a template is read as a screen. Nothing is written.

use super::{
    COMPONENT_STATE, Finder, Layout, PlaceKind, STATE, UnknownComponent, component_layouts,
    screen_layouts,
};
use crate::model::{FORMAT_VERSION, Modes, Node, Screen};
use crate::project::{Loaded, Project};
use crate::resolve::{
    Rect, ResolvedNode, ResolvedScreen, TextMeasurer, View, resolve_screen_locale, resolve_view,
};
use serde::Serialize;
use serde_json::json;
use std::collections::{BTreeMap, HashMap};

/// How wide a component that fills its parent is shown: a phone.
const WIDTH: f64 = 390.0;
/// Around each component, with room for its label above it.
const MARGIN: f64 = 40.0;

/// Which layer to show the use of, as [`super::component_usages`] lists it.
pub struct At<'a> {
    pub kind: PlaceKind,
    pub id: &'a str,
    pub layer: &'a str,
    pub through: Option<&'a str>,
}

/// Something to point out in the picture.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Mark {
    /// The variant shown, as `prop=value`. `None` is the default props, or the
    /// use that was asked for.
    pub label: Option<String>,
    /// The state it is in, when one was asked for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    pub rect: Rect,
}

pub struct Preview {
    pub screen: ResolvedScreen,
    /// The breakpoint or prop value shown: the first layout where the use can
    /// be seen. `None` is the base design, or the default props.
    pub layout: Option<String>,
    /// The use, or the component once for each of its variants. Empty when no
    /// layout shows the use.
    pub marks: Vec<Mark>,
}

/// The component with its default props, then once for each variant and state.
/// With a `state`, that one alone, after the normal look of each variant.
pub fn preview_component(
    project: &Project,
    component: &str,
    state: Option<&str>,
    modes: &Modes,
    locale: Option<&str>,
    measurer: &dyn TextMeasurer,
) -> Result<Preview, String> {
    let doc = &project
        .components
        .get(component)
        .ok_or_else(|| UnknownComponent(component.to_owned()).to_string())?
        .doc;
    let labels: Vec<Option<String>> = component_layouts(doc)
        .into_iter()
        .map(|l| l.label)
        // An option without overrides of its own looks like the default.
        .filter(|l| match l.as_ref().and_then(|l| l.split_once('=')) {
            Some((prop, value)) => doc
                .variants
                .get(prop)
                .is_some_and(|by_value| by_value.contains_key(value)),
            None => true,
        })
        .collect();
    let looks: Vec<Shown> = match state {
        None => labels.into_iter().map(|label| (label, None)).collect(),
        Some(name) => labels
            .into_iter()
            .filter(|l| !l.as_ref().is_some_and(|l| l.starts_with(COMPONENT_STATE)))
            .flat_map(|label| [(label.clone(), None), (label, Some(name.to_owned()))])
            .collect(),
    };
    let screen = on_a_screen(project, component, &looks, modes, locale, measurer)?;
    let marks = looks.into_iter().enumerate().filter_map(|(i, look)| {
        let rect = find(&screen, &instance_id(i))?.rect;
        let (label, state) = look;
        Some(Mark { label, state, rect })
    });
    Ok(Preview {
        marks: marks.collect(),
        layout: None,
        screen,
    })
}

/// A place that uses the component, in the first layout that shows the use.
pub fn preview_use(
    project: &Project,
    component: &str,
    at: &At,
    modes: &Modes,
    locale: Option<&str>,
    measurer: &dyn TextMeasurer,
) -> Result<Preview, String> {
    if !project.components.contains_key(component) {
        return Err(UnknownComponent(component.to_owned()).to_string());
    }
    let mut templates;
    let mut drawn = project;
    if at.kind == PlaceKind::Template {
        templates = project.clone();
        templates.screens = std::mem::take(&mut templates.templates);
        drawn = &templates;
    }
    let layouts: Vec<Layout> = match at.kind {
        PlaceKind::Component => project
            .components
            .get(at.id)
            .map(|c| component_layouts(&c.doc))
            .unwrap_or_default(),
        _ => screen_layouts(drawn, at.id),
    };
    let mut finder = Finder {
        project,
        target: component,
        known: HashMap::new(),
    };
    let found = finder
        .uses(&layouts)
        .into_iter()
        .find(|u| u.id == at.layer && u.through.as_deref() == at.through)
        .ok_or_else(|| format!("`{}` does not use `{component}` in `{}`", at.id, at.layer))?;
    let mut using = layouts
        .iter()
        .map(|l| &l.label)
        .filter(|l| found.at.is_empty() || found.at.contains(l));
    let first = using.clone().next();
    let layout = using
        .find(|l| !found.hidden_at.contains(l))
        .or(first)
        .cloned()
        .flatten();

    let (screen, node) = if at.kind == PlaceKind::Component {
        let labels = [(layout.clone(), None)];
        let screen = on_a_screen(project, at.id, &labels, modes, locale, measurer)?;
        // The component's own root becomes the instance.
        let root = project.components[at.id].doc.root.id == at.layer;
        let instance = instance_id(0);
        let node = if root {
            instance
        } else {
            format!("{instance}/{}", at.layer)
        };
        (screen, node)
    } else {
        let state = layout.as_deref().and_then(|l| l.strip_prefix(STATE));
        let view = View {
            breakpoint: layout.as_deref().filter(|_| state.is_none()),
            state,
            modes: modes.clone(),
            locale,
            ..View::default()
        };
        let (screen, _) = resolve_view(drawn, at.id, &view, measurer).map_err(|e| e.to_string())?;
        (screen, at.layer.to_owned())
    };
    let marks = find(&screen, &node).map(|n| Mark {
        label: None,
        state: None,
        rect: n.rect,
    });
    Ok(Preview {
        marks: marks.into_iter().collect(),
        layout,
        screen,
    })
}

fn instance_id(i: usize) -> String {
    format!("preview-{i}")
}

fn find<'a>(screen: &'a ResolvedScreen, id: &str) -> Option<&'a ResolvedNode> {
    let mut nodes = screen.walk().into_iter().map(|(n, _)| n);
    nodes.find(|n| n.id == id)
}

/// A layout of a component, and a state to show it in.
type Shown = (Option<String>, Option<String>);

/// A screen with the component under itself once for each layout, no larger
/// than they need. It has the first screen's background, which the component's
/// colors are likely made for.
fn on_a_screen(
    project: &Project,
    component: &str,
    layouts: &[Shown],
    modes: &Modes,
    locale: Option<&str>,
    measurer: &dyn TextMeasurer,
) -> Result<ResolvedScreen, String> {
    let instances: Vec<_> = layouts
        .iter()
        .enumerate()
        .map(|(i, (layout, state))| {
            let labeled = layout.as_ref().and_then(|l| l.strip_prefix(COMPONENT_STATE));
            let state = state.as_deref().or(labeled);
            let states: Vec<&str> = state.into_iter().flat_map(|s| s.split('+')).collect();
            let props = layout.as_ref().and_then(|l| l.split_once('='));
            let props: BTreeMap<&str, &str> = props.into_iter().collect();
            // Shown even if the component hides itself until it is needed.
            json!({ "id": instance_id(i), "type": "instance", "component": component, "props": props, "states": states, "visible": true })
        })
        .collect();
    let stack: Node = serde_json::from_value(json!({
        "id": "preview", "type": "frame", "x": MARGIN, "y": MARGIN, "width": WIDTH, "clip": false,
        "layout": { "direction": "column", "gap": MARGIN }, "children": instances,
    }))
    .map_err(|e| e.to_string())?;
    let id = "preview".to_owned();
    let mut alone = project.clone();
    let fill = project
        .ordered_screens()
        .first()
        .and_then(|s| s.doc.fill.clone());
    alone.screens.clear();
    let mut doc = Screen {
        format: FORMAT_VERSION.to_owned(),
        id: id.clone(),
        name: String::new(),
        explores: None,
        explores_version: None,
        view: None,
        platform: None,
        description: None,
        width: WIDTH + 2.0 * MARGIN,
        height: WIDTH,
        fill,
        modes: Modes::new(),
        code: None,
        children: vec![stack],
        breakpoints: BTreeMap::new(),
        states: BTreeMap::new(),
        behavior: Default::default(),
        comments: Vec::new(),
    };
    let mut resolve = |doc: &Screen| {
        let loaded = Loaded {
            path: String::new(),
            doc: doc.clone(),
        };
        alone.screens.insert(id.clone(), loaded);
        resolve_screen_locale(&alone, &id, None, modes, locale, measurer)
            .map(|(screen, _)| screen)
            .map_err(|e| e.to_string())
    };
    // Laid out once for their sizes, then again on a screen that fits them.
    let first = resolve(&doc)?;
    let (mut right, mut bottom) = (0f64, 0f64);
    for i in 0..layouts.len() {
        if let Some(n) = find(&first, &instance_id(i)) {
            right = right.max(n.rect.x + n.rect.w);
            bottom = bottom.max(n.rect.y + n.rect.h);
        }
    }
    doc.width = right.max(MARGIN) + MARGIN;
    doc.height = bottom.max(MARGIN) + MARGIN;
    resolve(&doc)
}
