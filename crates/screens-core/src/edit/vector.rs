//! Edits to vector paths: drawing one, changing its anchors, turning shapes
//! into paths and combining them. All of them take the screen resolved, as
//! people and the canvas work where things are drawn, and store the path data
//! from its own corner with `x` and `y` for where that is.

use super::*;
use crate::model::FillRule;
use crate::path::{AnchorId, BooleanOp, PathData, PathEdit, PathOps, round2};

fn invalid(field: &str, reason: impl Into<String>) -> EditError {
    EditError::Invalid {
        field: field.into(),
        reason: reason.into(),
    }
}

/// A path drawn at `data` as it is stored in `frame` (the screen for `None`):
/// its data from its own corner, and its `x` and `y`. `flipped` says that the
/// layer is drawn turned around, so the data is stored the other way.
fn stored(
    data: &PathData,
    frame: Option<&ResolvedNode>,
    flipped: bool,
) -> Result<(String, f64, f64), EditError> {
    let b = data
        .bounds()
        .filter(|_| data.has_extent())
        .ok_or_else(|| invalid("d", "a path needs at least two points apart"))?;
    let data = data.translated(-b.x, -b.y);
    let d = if flipped { data.mirrored() } else { data }.to_d();
    let (x, y) = frame.map_or((b.x, b.y), |f| f.place_of(b));
    Ok((d, round2(x), round2(y)))
}

/// Adds a path drawn at `data`, in screen points. `node` has everything but
/// its place and shape. In auto layout, the layout places it. `resolved` is
/// the screen at `breakpoint`; the rest is as for [`insert_node_at`].
#[allow(clippy::too_many_arguments)] // The place, the layer and its shape.
pub fn add_path(
    project: &mut Project,
    screen_id: &str,
    resolved: &ResolvedScreen,
    parent: Option<&str>,
    index: Option<usize>,
    mut node: Node,
    data: &PathData,
    breakpoint: Option<&str>,
) -> Result<(), EditError> {
    node.slot = choose_slot(project, screen_id, parent, node.slot.as_deref())?;
    let frame = parent
        .map(|p| place_id(project, screen_id, p, node.slot.as_deref()))
        .and_then(|p| resolved_node(&resolved.children, &p));
    let mirrored = node.mirror.unwrap_or(frame.is_some_and(|f| f.mirrored));
    let flipped = mirrored && resolved.right_to_left;
    let (d, x, y) = stored(data, frame, flipped)?;
    node.kind = NodeType::Path;
    node.d = Some(d);
    let in_layout = frame.is_some_and(|f| f.spacing.is_some()) && node.absolute != Some(true);
    if !in_layout {
        node.x = Some(NumValue::Num(x));
        node.y = Some(NumValue::Num(y));
    }
    insert_node_at(project, screen_id, parent, index, node, breakpoint)
}

/// The id on the resolved screen of the frame that layers in `parent`, or in
/// one of its slots, are placed from.
fn place_id(project: &Project, screen_id: &str, parent: &str, slot: Option<&str>) -> String {
    let screen = project.screens.get(screen_id);
    let node = screen.and_then(|s| find_ref(&s.doc.children, parent));
    node.map_or_else(
        || parent.to_owned(),
        |n| Slots::of(project).frame_id(n, slot),
    )
}

/// Changes a path's anchors, whose positions are in screen points. The rest
/// of the path stays where it is drawn. Returns the anchors to select.
///
/// The new data has the size the path is drawn at, so a `width` or `height`
/// that stretched it goes; `fill` stays, as the layout decides that size.
pub fn edit_path_at(
    project: &mut Project,
    screen_id: &str,
    resolved: &ResolvedScreen,
    node_id: &str,
    edits: &[PathEdit],
    breakpoint: Option<&str>,
) -> Result<Vec<AnchorId>, EditError> {
    check_editable(node_id)?;
    let (at, _) = breakpoints::screen_at(project, screen_id, breakpoint)?;
    let children = at.screen.children;
    let node = find_ref(&children, node_id).ok_or_else(|| EditError::NoNode(node_id.into()))?;
    if node.kind != NodeType::Path {
        return Err(invalid(
            "node",
            format!("`{node_id}` is not a path; convert it to one first"),
        ));
    }
    let shown = resolved_node(&resolved.children, node_id)
        .and_then(|n| Some((n.path.as_ref()?, n.flipped)))
        .ok_or_else(|| invalid("node", format!("`{node_id}` is not drawn here")))?;
    let (shown, flipped) = shown;
    let mut data = shown.data.clone();
    let mut selected = Vec::new();
    for edit in edits {
        selected = data.apply(edit).map_err(|e| invalid("edits", e))?;
    }
    if data.is_empty() {
        return Err(invalid(
            "edits",
            "that leaves no path; remove the layer instead",
        ));
    }
    let (parent, _) = locate(&children, node_id, None).expect("just found");
    let slot = node.slot.as_deref();
    let frame = parent
        .map(|p| place_id(project, screen_id, &p, slot))
        .and_then(|p| resolved_node(&resolved.children, &p));
    let (d, x, y) = stored(&data, frame, flipped)?;
    let mut fields = vec![("d", Json::from(d))];
    if placed_by_layout(&Slots::of(project), &children, node_id) == Some(false) {
        fields.push(("x", Json::from(x)));
        fields.push(("y", Json::from(y)));
    }
    let current = serde_json::to_value(node).expect("nodes serialize");
    fields.retain(|(field, value)| match (&current[*field], value) {
        (Json::Number(a), Json::Number(b)) => a.as_f64() != b.as_f64(),
        (a, b) => a != b,
    });
    for (field, size) in [("width", &node.width), ("height", &node.height)] {
        let keyword = matches!(size, Some(NumValue::Ref(s)) if s == FILL || s == HUG);
        if size.is_some() && !keyword {
            // At a breakpoint, leaving it out would mean the narrower one's.
            let natural = breakpoint.map_or(Json::Null, |_| Json::from(HUG));
            fields.push((field, natural));
        }
    }
    for (field, value) in fields {
        set_field_at(project, screen_id, node_id, field, value, breakpoint)?;
    }
    Ok(selected)
}

/// The outline of a layer that has one, in screen points.
fn outline(n: &ResolvedNode, inset: f64) -> Result<(PathData, FillRule), EditError> {
    match (n.kind, &n.path) {
        (NodeType::Path, Some(p)) => Ok((p.data.clone(), p.fill_rule)),
        (NodeType::Rect | NodeType::Ellipse, _) => {
            let r = Rect {
                x: n.rect.x + inset,
                y: n.rect.y + inset,
                w: (n.rect.w - 2.0 * inset).max(0.0),
                h: (n.rect.h - 2.0 * inset).max(0.0),
            };
            let radius = (n.radius - inset).max(0.0);
            let ellipse = n.kind == NodeType::Ellipse;
            Ok((PathData::from_shape(r, radius, ellipse), FillRule::Nonzero))
        }
        _ => Err(invalid(
            "node",
            format!("`{}` is not a rect, an ellipse or a path", n.id),
        )),
    }
}

/// What breakpoints can set on a shape that no longer means the same once it
/// is another path.
const SHAPE_FIELDS: &[&str] = &["d", "fillRule", "radius", "x", "y", "width", "height"];

/// Turns a rect or an ellipse into a path that looks the same, to edit its
/// points. `resolved` is the base design, as every breakpoint shares a layer's
/// type.
pub fn convert_to_path(
    project: &mut Project,
    screen_id: &str,
    resolved: &ResolvedScreen,
    node_id: &str,
) -> Result<(), EditError> {
    check_editable(node_id)?;
    let shown = resolved_node(&resolved.children, node_id)
        .ok_or_else(|| EditError::NoNode(node_id.to_owned()))?;
    if shown.kind == NodeType::Path {
        return Ok(());
    }
    let slots = Slots::of(project);
    with_screen(project, screen_id, |screen| {
        let in_layout = placed_by_layout(&slots, &screen.children, node_id) == Some(true);
        let (parent, _) = locate(&screen.children, node_id, None)
            .ok_or_else(|| EditError::NoNode(node_id.to_owned()))?;
        let slot = find_ref(&screen.children, node_id).and_then(|n| n.slot.as_deref());
        let frame = parent
            .and_then(|p| find_ref(&screen.children, &p))
            .and_then(|p| resolved_node(&resolved.children, &slots.frame_id(p, slot)));
        // A shape's stroke is inside its box and a path's is on its outline,
        // so the outline moves in. In auto layout the box must keep its size.
        let inset = match shown.stroke {
            Some((_, w)) if !in_layout => w / 2.0,
            _ => 0.0,
        };
        let (data, _) = outline(shown, inset)?;
        let (d, x, y) = stored(&data, frame, shown.flipped)?;
        let node = find(&mut screen.children, node_id).expect("just located");
        node.kind = NodeType::Path;
        node.d = Some(d);
        node.radius = None;
        if !in_layout {
            node.x = Some(NumValue::Num(x));
            node.y = Some(NumValue::Num(y));
        }
        for size in [&mut node.width, &mut node.height] {
            if !matches!(size, Some(NumValue::Ref(s)) if s == FILL) {
                *size = None;
            }
        }
        for entry in screen.breakpoints.values_mut() {
            if let Some(fields) = entry.overrides.get_mut(node_id) {
                fields.remove("radius");
                prune(entry, node_id);
            }
        }
        Ok(())
    })
}

/// Combines sibling shapes into one path. The bottom one becomes the result,
/// so its id, colors and place among the layers stay, and the others go.
/// `resolved` is the base design. Returns the id of the result.
pub fn combine_nodes(
    project: &mut Project,
    screen_id: &str,
    resolved: &ResolvedScreen,
    node_ids: &[String],
    op: BooleanOp,
    engine: &dyn PathOps,
) -> Result<String, EditError> {
    let loaded = project
        .screens
        .get(screen_id)
        .ok_or_else(|| EditError::NoScreen(screen_id.to_owned()))?;
    let mut places: Vec<(usize, &String)> = Vec::new();
    let mut place: Option<(Option<String>, Option<&str>)> = None;
    for id in node_ids {
        check_editable(id)?;
        let (p, i) = locate(&loaded.doc.children, id, None)
            .ok_or_else(|| EditError::NoNode(id.to_owned()))?;
        let slot = find_ref(&loaded.doc.children, id).and_then(|n| n.slot.as_deref());
        let here = (p, slot);
        if place.as_ref().is_some_and(|other| *other != here) {
            return Err(invalid(
                "nodes",
                "only layers in the same frame can be combined",
            ));
        }
        place = Some(here);
        if !places.iter().any(|(j, _)| *j == i) {
            places.push((i, id));
        }
    }
    if places.len() < 2 {
        return Err(invalid("nodes", "name at least two layers to combine"));
    }
    places.sort_unstable();
    let shapes = places
        .iter()
        .map(|(_, id)| {
            let n = resolved_node(&resolved.children, id)
                .ok_or_else(|| invalid("nodes", format!("`{id}` is hidden")))?;
            outline(n, 0.0)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let (data, rule) = engine
        .combine(op, &shapes)
        .ok_or_else(|| invalid("nodes", "these shapes could not be combined"))?;
    if !data.has_extent() {
        return Err(invalid("nodes", "nothing would be left of these shapes"));
    }
    let (parent, slot) = place.unwrap_or_default();
    let frame = parent
        .map(|p| place_id(project, screen_id, &p, slot))
        .and_then(|p| resolved_node(&resolved.children, &p));
    let flipped = resolved_node(&resolved.children, places[0].1).is_some_and(|n| n.flipped);
    let (d, x, y) = stored(&data, frame, flipped)?;
    let slots = Slots::of(project);
    let keep = places[0].1.clone();
    for (_, id) in &places[1..] {
        remove_node(project, screen_id, id)?;
    }
    with_screen(project, screen_id, |screen| {
        let in_layout = placed_by_layout(&slots, &screen.children, &keep) == Some(true);
        let node = find(&mut screen.children, &keep).expect("it was located");
        node.kind = NodeType::Path;
        node.d = Some(d);
        node.fill_rule = (rule != FillRule::default()).then_some(rule);
        (node.radius, node.width, node.height) = (None, None, None);
        if !in_layout {
            node.x = Some(NumValue::Num(x));
            node.y = Some(NumValue::Num(y));
        }
        for entry in screen.breakpoints.values_mut() {
            if let Some(fields) = entry.overrides.get_mut(&keep) {
                fields.retain(|field, _| !SHAPE_FIELDS.contains(&field.as_str()));
                prune(entry, &keep);
            }
        }
        Ok(())
    })?;
    Ok(keep)
}
