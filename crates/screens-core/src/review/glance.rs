//! What changed on a screen, short enough to take in while working: which
//! layers to point out on the canvas, and how many.
//!
//! This folds the layer comparisons a [`Review`] makes into what a person can
//! see and select. A layer inside an instance counts as the instance, and a
//! layer that only made room for another change is told apart from one that
//! was edited.

use super::{Drawn, LayoutState, Pair, Place, Review, ScreenState, document};
use crate::breakpoints::screen_in_state;
use crate::diff::{LayerState, ScreenDiff, title};
use crate::model::{Modes, Node};
use crate::resolve::{Rect, ResolvedNode};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// How many titles a [`Glance`] names.
const NAMED: usize = 3;

/// A layer to point out on the canvas.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Mark {
    /// A layer of the screen itself, never one inside an instance.
    pub id: String,
    pub title: String,
    pub state: LayerState,
    /// Where it is now or, when it is gone, where it was, in screen points.
    pub rect: Rect,
    /// It only moved or changed size to make room for another change.
    pub moved: bool,
}

/// How many layers are different, at any breakpoint and in any mode.
#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GlanceCounts {
    pub added: usize,
    pub changed: usize,
    pub removed: usize,
    /// Only made room for another change. Not part of `changed`.
    pub moved: usize,
}

/// A layer by name, for a short list.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct GlanceLayer {
    pub title: String,
    pub state: LayerState,
}

/// One of a screen's layouts, as in [`super::Layout`].
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GlanceLayout {
    /// `None` for the base design.
    pub breakpoint: Option<String>,
    /// The state of the screen, or `None` for its normal design.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen_state: Option<String>,
    pub state: LayoutState,
}

/// What is different on one screen.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Glance {
    /// The screen to open, or `None` when it is deleted or can't be read.
    pub id: Option<String>,
    /// As in [`super::ScreenChange`], and so are `name`, `state`,
    /// `different`, `causes` and `modes`.
    pub path: String,
    pub name: String,
    pub state: ScreenState,
    pub different: bool,
    /// Zero for a new or deleted screen, which is one change.
    pub layers: GlanceCounts,
    /// The first few layers edited.
    pub named: Vec<GlanceLayer>,
    /// What is different about the screen itself: `name`, `size`, `fill`...
    pub fields: BTreeSet<String>,
    pub layouts: Vec<GlanceLayout>,
    pub causes: Vec<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub modes: BTreeMap<String, Vec<String>>,
    /// Everything different is in `modes`, so nothing shows in the modes the
    /// screen is set to.
    pub only_in_modes: bool,
    /// The file can't be read now, so nothing else is known.
    pub unreadable: bool,
    #[serde(skip)]
    looks: Vec<Look>,
}

/// The marks for one layout in one token mode.
#[derive(Clone, Debug, PartialEq)]
struct Look {
    breakpoint: Option<String>,
    screen_state: Option<String>,
    /// `None` for the modes the screen is set to.
    mode: Option<(String, String)>,
    marks: Vec<Mark>,
}

impl Glance {
    /// The layers to point out when the screen is shown at `place`, such as a
    /// breakpoint, with token `modes` previewed. Layers that made room are left out, unless
    /// there is nothing else, as when only a gap changed.
    pub fn marks<'p>(&self, place: impl Into<Place<'p>>, modes: &Modes) -> Vec<Mark> {
        let place = place.into();
        let here = || {
            self.looks.iter().filter(|l| {
                l.breakpoint.as_deref() == place.breakpoint
                    && l.screen_state.as_deref() == place.state
            })
        };
        let previewed: Vec<&Look> = here()
            .filter(|l| {
                let mode = l.mode.as_ref();
                mode.is_some_and(|(c, m)| modes.get(c) == Some(m))
            })
            .collect();
        let looks = if previewed.is_empty() {
            here().filter(|l| l.mode.is_none()).collect()
        } else {
            previewed
        };
        let mut seen = HashSet::new();
        let mut marks: Vec<Mark> = looks
            .iter()
            .flat_map(|l| &l.marks)
            .filter(|m| seen.insert(&m.id))
            .cloned()
            .collect();
        if marks.iter().any(|m| !m.moved) {
            marks.retain(|m| !m.moved);
        }
        marks
    }
}

impl Review<'_> {
    /// The files of the screens that could look different, in the project's
    /// screen order, then deleted ones. Cheap: nothing is laid out yet.
    pub fn candidate_paths(&self) -> Vec<String> {
        self.candidates().map(|p| p.path().to_owned()).collect()
    }

    /// What is different on the screen with its file at `path`, or `None`
    /// when its file is the same and it looks the same.
    pub fn glance(&self, path: &str) -> Option<Glance> {
        let pair = self.find(path).ok()?;
        let mut looks = Vec::new();
        let mut fields = BTreeSet::new();
        let mut shows = false;
        let (screen, layouts) = self.summary_with(pair, &mut |place, mode, diff, before, after| {
            // All of a new screen or breakpoint is new, which is not worth
            // an outline around every layer.
            let (Drawn::Screen(_), Drawn::Screen(now)) = (before, after) else {
                return;
            };
            shows |= mode.is_none() && !diff.is_empty();
            fields.extend(diff.fields.iter().map(|f| f.field.clone()));
            let shown: HashMap<&str, &ResolvedNode> =
                if diff.layers.iter().any(|l| l.id.contains('/')) {
                    let layers = now.walk().into_iter();
                    layers.map(|(n, _)| (n.id.as_str(), n)).collect()
                } else {
                    HashMap::new()
                };
            looks.push(Look {
                breakpoint: place.breakpoint.map(str::to_owned),
                screen_state: place.state.map(str::to_owned),
                mode: mode.map(|(c, m)| (c.to_owned(), m.to_owned())),
                marks: fold(diff, &shown, || self.edited(pair, place)),
            });
        });
        if !screen.different && screen.state == ScreenState::Affected {
            return None;
        }
        let mut all: Vec<Mark> = Vec::new();
        let mut at: HashMap<String, usize> = HashMap::new();
        for mark in looks.iter().flat_map(|l| &l.marks) {
            match at.get(&mark.id) {
                // Made room at one breakpoint, edited at another.
                Some(&i) if all[i].moved => all[i] = mark.clone(),
                Some(_) => {}
                None => {
                    at.insert(mark.id.clone(), all.len());
                    all.push(mark.clone());
                }
            }
        }
        let count = |state| all.iter().filter(|m| !m.moved && m.state == state).count();
        Some(Glance {
            id: match &pair.after {
                Some(f) => f.screen.clone().ok(),
                None => None,
            },
            layers: GlanceCounts {
                added: count(LayerState::Added),
                changed: count(LayerState::Changed),
                removed: count(LayerState::Removed),
                moved: all.iter().filter(|m| m.moved).count(),
            },
            named: all
                .iter()
                .filter(|m| !m.moved)
                .take(NAMED)
                .map(|m| GlanceLayer {
                    title: m.title.clone(),
                    state: m.state,
                })
                .collect(),
            fields,
            only_in_modes: !shows
                && !screen.modes.is_empty()
                && layouts.iter().all(|l| {
                    // A new or removed breakpoint shows by itself.
                    matches!(l.state, LayoutState::Same | LayoutState::Changed)
                }),
            layouts: layouts
                .into_iter()
                .map(|l| GlanceLayout {
                    breakpoint: l.breakpoint,
                    screen_state: l.screen_state,
                    state: l.state,
                })
                .collect(),
            unreadable: pair.after.as_ref().is_some_and(|f| f.screen.is_err()),
            path: screen.path,
            name: screen.name,
            state: screen.state,
            different: screen.different,
            causes: screen.causes,
            modes: screen.modes,
            looks,
        })
    }

    /// The layers stored differently at a breakpoint or in a state, apart from the layers
    /// inside them.
    fn edited(&self, pair: &Pair, place: Place) -> HashSet<String> {
        fn go(nodes: &[Node], out: &mut HashMap<String, serde_json::Value>) {
            for n in nodes {
                go(&n.children, out);
                let mut own = n.clone();
                own.children.clear();
                out.insert(n.id.clone(), serde_json::to_value(own).unwrap_or_default());
            }
        }
        let stored = |file, project| {
            let mut out = HashMap::new();
            if let Some((screen, project)) = document(file, project)
                && let Ok((at, _)) =
                    screen_in_state(project, &screen.id, place.breakpoint, place.state)
            {
                go(&at.screen.children, &mut out);
            }
            out
        };
        let before = stored(&pair.before, self.before.project());
        let after = stored(&pair.after, Some(self.after));
        after
            .into_iter()
            .filter(|(id, node)| before.get(id) != Some(node))
            .map(|(id, _)| id)
            .collect()
    }
}

/// The layers of a diff as marks. `shown` has the instances now, and `edited` the layers whose own fields in the file changed.
fn fold(
    diff: &ScreenDiff,
    shown: &HashMap<&str, &ResolvedNode>,
    edited: impl FnOnce() -> HashSet<String>,
) -> Vec<Mark> {
    let edited = if diff.layers.iter().any(|l| l.layout_only) {
        edited()
    } else {
        HashSet::new()
    };
    let mut marks: Vec<Mark> = Vec::new();
    let mut at: HashMap<&str, usize> = HashMap::new();
    for layer in &diff.layers {
        let owner = layer.id.split('/').next().unwrap_or(&layer.id);
        let inside = owner.len() != layer.id.len();
        // A layer moved by hand has only its position to show for it.
        let moved = layer.layout_only && !edited.contains(owner);
        if let Some(&i) = at.get(owner) {
            marks[i].moved &= moved;
            continue;
        }
        let (title, state, rect) = if inside {
            let Some(instance) = shown.get(owner) else {
                continue;
            };
            (title(instance), LayerState::Changed, Some(instance.rect))
        } else {
            let rect = layer.after.or(layer.before);
            (layer.title.clone(), layer.state, rect)
        };
        let Some(rect) = rect else { continue };
        at.insert(owner, marks.len());
        marks.push(Mark {
            id: owner.to_owned(),
            title,
            state,
            rect,
            moved,
        });
    }
    marks
}
