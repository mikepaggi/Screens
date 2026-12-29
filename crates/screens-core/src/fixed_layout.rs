//! Finds layers placed by hand that could be auto layout.
//!
//! A screen drawn from an app's code can look right and still be a set of
//! coordinates: nothing makes room when a panel is resized, and it doesn't read
//! like the stacks it came from. This only looks at screens linked to their
//! source, as placing layers freely is a fine way to sketch.

use crate::diagnostic::Diagnostic;
use crate::model::*;
use crate::project::Project;
use crate::resolve::{Rect, TextMeasurer, View, resolve_view};
use std::collections::HashMap;

pub const FIXED_LAYOUT: &str = "fixed-layout";

/// How far two layers may overlap and still be next to each other, in points.
const SLACK: f64 = 1.0;

/// How layers that don't overlap are arranged.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fits {
    Row,
    Column,
    /// Rows in columns, or columns in rows.
    Both,
}

/// Warns for each frame, and for the screen itself, that places layers by hand
/// though they fit in rows and columns.
pub fn check(project: &Project, screen_id: &str, measurer: &dyn TextMeasurer) -> Vec<Diagnostic> {
    let Some(loaded) = project.screen(screen_id) else {
        return Vec::new();
    };
    let screen = &loaded.doc;
    if screen.code.as_ref().is_none_or(|c| c.source.is_none()) {
        return Vec::new();
    }
    let mut groups = Vec::new();
    // Shapes beside the page are something drawn on it, not its parts.
    let parts = screen.children.iter().filter(|n| counts(n) && !is_shape(n));
    if parts.count() > 1 {
        groups.push((None, screen.children.as_slice()));
    }
    collect(&screen.children, &mut groups);
    if groups.is_empty() {
        return Vec::new();
    }
    let Ok((resolved, _)) = resolve_view(project, screen_id, &View::default(), measurer) else {
        return Vec::new();
    };
    let places: HashMap<&str, Rect> = resolved
        .walk()
        .into_iter()
        .map(|(n, _)| (n.id.as_str(), n.rect))
        .collect();
    let found = groups.into_iter().filter_map(|(frame, layers)| {
        let rects: Vec<Rect> = layers
            .iter()
            .filter(|n| counts(n))
            .filter_map(|n| places.get(n.id.as_str()).copied())
            .collect();
        let d = warning(frame, rects.len(), fits(&rects)?);
        Some(d.in_file(&loaded.path))
    });
    found.collect()
}

fn warning(frame: Option<&str>, count: usize, fits: Fits) -> Diagnostic {
    let arranged = match fits {
        Fits::Row => "a row",
        Fits::Column => "a column",
        Fits::Both => "rows and columns",
    };
    let fix = match (frame, fits) {
        (None, _) => "put them in one frame with `layout`, and frames in it where needed",
        (_, Fits::Both) => {
            "give it `layout`, and put its layers in frames with `layout` of their own"
        }
        _ => "give it `layout`",
    };
    let place = frame.map_or("the screen".to_owned(), |id| format!("`{id}`"));
    let message = format!(
        "{place} places {count} layers by hand that fit in {arranged}; {fix}, so that they make room for each other"
    );
    let d = Diagnostic::warning(FIXED_LAYOUT, message);
    match frame {
        Some(id) => d.at_node(id),
        None => d,
    }
}

/// The frames without auto layout that hold something to lay out.
fn collect<'a>(layers: &'a [Node], out: &mut Vec<(Option<&'a str>, &'a [Node])>) {
    for n in layers {
        // Drawn as one picture, where places are the point.
        let picture = n.a11y.as_ref().is_some_and(|a| a.role == Some(Role::Image));
        if picture || n.visible == Some(false) {
            continue;
        }
        if n.kind == NodeType::Frame && n.layout.is_none() && is_candidate(&n.children) {
            out.push((Some(&n.id), &n.children));
        }
        collect(&n.children, out);
    }
}

/// Several layers, and not just shapes: those are a drawing, such as an icon.
fn is_candidate(layers: &[Node]) -> bool {
    layers.iter().filter(|n| counts(n)).count() > 1
        && layers.iter().any(|n| counts(n) && !is_shape(n))
}

fn is_shape(n: &Node) -> bool {
    matches!(n.kind, NodeType::Rect | NodeType::Ellipse | NodeType::Path)
}

fn counts(n: &Node) -> bool {
    n.visible != Some(false)
}

/// How layers at `rects` are arranged, or `None` when some overlap. Lines
/// between them don't count, nor does a layer behind all the others.
fn fits(rects: &[Rect]) -> Option<Fits> {
    let mut solid: Vec<Rect> = rects
        .iter()
        .copied()
        .filter(|r| r.w > SLACK && r.h > SLACK)
        .collect();
    let behind = |r: &Rect| solid.iter().all(|o| r.contains_rect(o, SLACK));
    if solid.len() > 2
        && let Some(i) = solid.iter().position(behind)
    {
        solid.remove(i);
    }
    if solid.len() < 2 {
        return None;
    }
    if split(&solid, true).len() == solid.len() {
        return Some(Fits::Row);
    }
    if split(&solid, false).len() == solid.len() {
        return Some(Fits::Column);
    }
    comes_apart(&solid).then_some(Fits::Both)
}

/// Whether cutting straight across, again and again, leaves single layers.
fn comes_apart(rects: &[Rect]) -> bool {
    rects.len() < 2
        || [true, false].into_iter().any(|row| {
            let parts = split(rects, row);
            parts.len() > 1 && parts.iter().all(|p| comes_apart(p))
        })
}

/// The groups with clear space between them, side by side or one above another.
fn split(rects: &[Rect], row: bool) -> Vec<Vec<Rect>> {
    let along = |r: &Rect| {
        if row {
            (r.x, r.x + r.w)
        } else {
            (r.y, r.y + r.h)
        }
    };
    let mut sorted = rects.to_vec();
    sorted.sort_by(|a, b| along(a).0.total_cmp(&along(b).0));
    let mut parts: Vec<Vec<Rect>> = Vec::new();
    let mut end = f64::NEG_INFINITY;
    for r in sorted {
        let (from, to) = along(&r);
        match parts.last_mut() {
            Some(part) if from < end - SLACK => part.push(r),
            _ => parts.push(vec![r]),
        }
        end = end.max(to);
    }
    parts
}
