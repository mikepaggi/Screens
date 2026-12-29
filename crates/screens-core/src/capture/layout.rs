//! Finds the auto layout that puts a page's layers where the browser had them.
//!
//! Each frame's layout is worked out from where its layers are, with the page's
//! CSS to settle what positions can't tell, such as a space that is there because
//! the frame is centered. Then the screen is laid out for real. Where the result
//! differs from the browser, a frame first gets its size, and at last its layers'
//! positions, so what doesn't fit one frame stays auto layout in the others.

use super::build::Plan;
use super::link::{Linker, Place, tidy, variables};
use crate::model::*;
use crate::project::{Loaded, Project};
use crate::resolve::{Rect, TextMeasurer, View, resolve_view};
use std::collections::HashMap;

/// How exactly a frame is told where its layers are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Mode {
    /// Auto layout, as large as what is in it where that comes out right.
    Flow,
    /// Auto layout with the browser's size.
    Sized,
    /// Positions.
    Placed,
}

/// How much of the screen is auto layout.
#[derive(Default)]
pub(super) struct Shape {
    pub frames: usize,
    pub auto_layout: usize,
    pub moved: usize,
}

/// How far from the browser's position a layer may be, in points.
const SLACK: f64 = 2.0;
/// Between two places in one frame, less, as frames in frames add up.
const NEAR: f64 = 1.5;
/// Rounds of laying out. Each settles at least one frame, and most take a few.
const ROUNDS: usize = 60;

/// Puts the page in the screen.
pub(super) fn fit(
    project: &Project,
    screen: &mut Screen,
    page: &mut Plan,
    linker: &mut Linker,
    measurer: &dyn TextMeasurer,
) -> Shape {
    let mut trial = project.detached();
    let id = screen.id.clone();
    let mut lay_out = |page: &Plan, screen: &mut Screen| -> HashMap<String, Rect> {
        screen.children = vec![emit(page, None, false)];
        let loaded = Loaded {
            path: format!("{}/{id}.json", Area::Production.dir()),
            doc: screen.clone(),
        };
        trial.screens.insert(id.clone(), loaded);
        let resolved = resolve_view(&trial, &id, &View::default(), measurer);
        let Ok((resolved, _)) = resolved else {
            return HashMap::new();
        };
        let all = resolved.walk().into_iter();
        all.map(|(n, _)| (n.id.clone(), n.rect)).collect()
    };
    let mut places = lay_out(page, screen);
    for round in 0..ROUNDS {
        if !correct(page, &places) {
            break;
        }
        if round == ROUNDS - 2 {
            place_all(page);
        }
        places = lay_out(page, screen);
    }
    let mut shape = Shape::default();
    if let [root] = &mut screen.children[..] {
        measure(page, root, &places, &mut shape);
        link(page, root, linker);
    }
    shape
}

// MARK: Correcting

/// Gives frames whose layers aren't where they should be a stricter mode, from
/// the inside out. Says whether any changed.
fn correct(plan: &mut Plan, places: &HashMap<String, Rect>) -> bool {
    let mut changed = false;
    for kid in &mut plan.kids {
        changed |= correct(kid, places);
    }
    changed |= loosen(plan, places);
    // What is in it may still move, so its turn comes later.
    if changed || plan.kids.is_empty() || plan.mode == Mode::Placed {
        return changed;
    }
    let Some(own) = places.get(&plan.node.id) else {
        return false;
    };
    let grown = grown(plan);
    let off = plan.kids.iter().any(|kid| {
        places.get(&kid.node.id).is_some_and(|r| {
            let x = (r.x - own.x) - (kid.at.x - plan.at.x);
            let y = (r.y - own.y) - (kid.at.y - plan.at.y);
            x.abs() > NEAR + grown || y.abs() > NEAR
        })
    });
    let resized = (own.w - plan.at.w).abs() > NEAR + grown || (own.h - plan.at.h).abs() > NEAR;
    if !off && !resized {
        return false;
    }
    match plan.mode {
        Mode::Flow => {
            plan.mode = Mode::Sized;
            for kid in &mut plan.kids {
                let found = places.get(&kid.node.id);
                if let (Some(words), Some(r)) = (&mut kid.words, found)
                    && words.lines <= 1
                    && r.w < kid.at.w - 0.5
                {
                    words.pinned = true;
                }
            }
            true
        }
        // A frame that fills has the wrong size when the one around it does.
        Mode::Sized if off => {
            plan.mode = Mode::Placed;
            true
        }
        _ => false,
    }
}

/// Lets a line that its box is too narrow for, as fonts differ a little, take the
/// width it needs. It would go to a second line, and be cut off there.
fn loosen(plan: &mut Plan, places: &HashMap<String, Rect>) -> bool {
    let Some(rect) = places.get(&plan.node.id) else {
        return false;
    };
    let Some(words) = &mut plan.words else {
        return false;
    };
    let wider = rect.w - plan.at.w;
    if words.grew.is_none() && words.lines <= 1 && !words.pinned {
        // One that already has the width it needs may still have to move.
        let cut = rect.h > plan.at.h * 1.5;
        words.grew = (cut || wider > 0.5).then_some(wider.max(0.0));
        return words.grew.is_some();
    }
    match &mut words.grew {
        Some(grew) if (*grew - wider).abs() > 0.1 && wider > 0.0 => {
            *grew = wider;
            true
        }
        _ => false,
    }
}

/// How much wider than in the browser a layer may be, for the lines in it.
fn grown(plan: &Plan) -> f64 {
    let own = plan.words.as_ref().and_then(|w| w.grew).unwrap_or(0.0);
    own + plan.kids.iter().map(grown).sum::<f64>()
}

fn place_all(plan: &mut Plan) {
    plan.mode = Mode::Placed;
    plan.kids.iter_mut().for_each(place_all);
}

fn is_off(plan: &Plan, found: Option<&Rect>) -> bool {
    found.is_some_and(|r| (r.x - plan.at.x).abs() > SLACK || (r.y - plan.at.y).abs() > SLACK)
}

/// How many layers aren't where the browser had them. `name` gives the id that a
/// layer has in the screen. One that isn't shown at all counts too.
pub(super) fn off(
    plan: &Plan,
    places: &HashMap<String, Rect>,
    name: &dyn Fn(&str) -> String,
) -> usize {
    let found = places.get(&name(&plan.node.id));
    let kids = plan.kids.iter().map(|kid| off(kid, places, name));
    usize::from(found.is_none() || is_off(plan, found)) + kids.sum::<usize>()
}

fn measure(plan: &Plan, node: &Node, places: &HashMap<String, Rect>, shape: &mut Shape) {
    shape.moved += usize::from(is_off(plan, places.get(&plan.node.id)));
    if plan.kids.iter().filter(|k| !k.apart).count() > 1 {
        shape.frames += 1;
        shape.auto_layout += usize::from(node.layout.is_some());
    }
    for (kid, node) in plan.kids.iter().zip(&node.children) {
        measure(kid, node, places, shape);
    }
}

// MARK: Finding a layout

struct Arranged {
    layout: Layout,
    gap: f64,
    /// Top, right, bottom and left.
    padding: [f64; 4],
    /// Whether each layer in the flow fills the frame across.
    fills: Vec<bool>,
    /// Whether the frame is as large as what is in it.
    hugs_width: bool,
    hugs_height: bool,
}

/// One direction of a rect: where it starts, and its size.
fn along(r: &Rect, row: bool) -> (f64, f64) {
    if row { (r.x, r.w) } else { (r.y, r.h) }
}

/// The padding before and after, along a row or a column.
fn sides(inside: &[f64; 4], row: bool) -> (f64, f64) {
    let [top, right, bottom, left] = *inside;
    if row { (left, right) } else { (top, bottom) }
}

fn right(r: &Rect) -> f64 {
    r.x + r.w
}

fn spread(values: &[f64]) -> f64 {
    let max = values.iter().copied().fold(f64::MIN, f64::max);
    let min = values.iter().copied().fold(f64::MAX, f64::min);
    max - min
}

fn least(values: impl Iterator<Item = f64>) -> f64 {
    values.fold(f64::MAX, f64::min)
}

fn arrange(plan: &Plan) -> Option<Arranged> {
    let kids: Vec<&Plan> = plan.kids.iter().filter(|k| !k.apart).collect();
    if kids.is_empty() || plan.mode == Mode::Placed {
        return None;
    }
    let follows = |row: bool| {
        kids.windows(2).all(|pair| {
            let (start, size) = along(&pair[0].at, row);
            along(&pair[1].at, row).0 >= start + size - 1.0
        })
    };
    let css_row = plan
        .flow
        .as_ref()
        .is_some_and(|f| f.display.contains("flex") && f.direction.starts_with("row"));
    let row = match kids.len() {
        1 => css_row,
        _ if follows(false) => false,
        _ if follows(true) => true,
        _ => return wrapped(plan, &kids),
    };
    let gaps: Vec<f64> = kids
        .windows(2)
        .map(|pair| {
            let (start, size) = along(&pair[0].at, row);
            along(&pair[1].at, row).0 - start - size
        })
        .collect();
    let apart = plan
        .flow
        .as_ref()
        .is_some_and(|f| f.justify == "space-between");
    if spread(&gaps) > 1.0 && kids.len() > 1 {
        return None;
    }
    let gap = gaps.iter().sum::<f64>() / gaps.len().max(1) as f64;
    let gap = tidy(gap.max(0.0));

    // Along the row or column.
    let (start, size) = along(&plan.at, row);
    let (css_before, css_after) = sides(&plan.inside, row);
    let before = along(&kids[0].at, row).0 - start;
    let last = along(&kids[kids.len() - 1].at, row);
    let after = start + size - last.0 - last.1;
    let slack = before - css_before > 1.5;
    let css = plan.flow.as_ref().map_or("", |f| f.justify.as_str());
    let centered = ((before - css_before) - (after - css_after)).abs() <= 1.5;
    let mut hugs_main = false;
    let (justify, pad_before, pad_after) = if apart && kids.len() > 1 && gap > 0.0 {
        (Justify::SpaceBetween, before, after)
    } else if slack && centered && css.contains("center") {
        (Justify::Center, css_before, css_after)
    } else if slack && css.ends_with("end") && (after - css_after).abs() <= 1.5 {
        (Justify::End, css_before, css_after)
    } else {
        // As much after as before, or as CSS says, is padding. More is a frame
        // that is larger than what is in it.
        hugs_main = after >= -0.5 && after <= css_after.max(before) + 1.0;
        let after = if hugs_main {
            after
        } else {
            css_after.min(after)
        };
        (Justify::Start, before, after)
    };
    let between = justify == Justify::SpaceBetween;

    // Across it.
    let (start, size) = along(&plan.at, !row);
    let (css_lead, css_trail) = sides(&plan.inside, !row);
    let ends: Vec<(f64, f64)> = kids
        .iter()
        .map(|k| {
            let (s, w) = along(&k.at, !row);
            (s - start, start + size - s - w)
        })
        .collect();
    let leads: Vec<f64> = ends.iter().map(|e| e.0).collect();
    let trails: Vec<f64> = ends.iter().map(|e| e.1).collect();
    let middles: Vec<f64> = ends
        .iter()
        .map(|(l, t)| (l - css_lead) - (t - css_trail))
        .collect();
    let in_middle = middles.iter().all(|m| m.abs() <= 2.0);
    let css = plan.flow.as_ref().map_or("", |f| f.align.as_str());
    let (lead, trail) = (least(leads.iter().copied()), least(trails.iter().copied()));
    let wide = |i: usize, inner: f64| along(&kids[i].at, !row).1 >= inner - 1.0;
    // Equal space around a line would leave it no room to be wider.
    let grew = kids.iter().any(|k| grown(k) > 0.0) && lead > css_lead + 2.0;
    let asked_center = in_middle && (css == "center" || grew);
    let (align, lead, trail) = if spread(&leads) <= 1.0 && !asked_center {
        let trail = if trail <= css_trail.max(lead) + 1.0 {
            trail
        } else {
            css_trail
        };
        (Align::Start, lead, trail)
    } else if in_middle {
        let fits = css_lead <= lead + 0.5 && css_trail <= trail + 0.5;
        let own = lead.min(trail);
        let (a, b) = if fits {
            (css_lead, css_trail)
        } else {
            (own, own)
        };
        (Align::Center, a, b)
    } else if spread(&trails) <= 1.0 {
        (Align::End, css_lead.min(lead), trail)
    } else {
        return None;
    };
    if lead < -0.5 || trail < -0.5 || pad_before < -0.5 || pad_after < -0.5 {
        return None;
    }
    let inner = size - lead - trail;
    let fills: Vec<bool> = (0..kids.len())
        .map(|i| {
            // A row makes a frame as tall as itself only when CSS does.
            let stretches = !row || (matches!(css, "normal" | "stretch") && is_box(kids[i]));
            let words = kids[i].words.as_ref();
            let can = !row && words.is_some_and(|w| w.grew.is_none()) || is_box(kids[i]);
            can && stretches && wide(i, inner) && !(row && kids.len() == 1 && hugs(kids[i]))
        })
        .collect();
    let widest = kids
        .iter()
        .zip(&fills)
        .filter(|(_, f)| !**f)
        .map(|(k, _)| along(&k.at, !row).1)
        .fold(0.0, f64::max);
    let hugs_across = (widest - inner).abs() <= 1.0;
    let (hugs_width, hugs_height) = if row {
        (hugs_main, hugs_across)
    } else {
        (hugs_across, hugs_main)
    };
    let (pad_before, pad_after) = (pad_before.max(0.0), pad_after.max(0.0));
    let (lead, trail) = (lead.max(0.0), trail.max(0.0));
    let padding = if row {
        [lead, pad_after, trail, pad_before]
    } else {
        [pad_before, trail, pad_after, lead]
    };
    Some(Arranged {
        layout: Layout {
            direction: if row {
                Direction::Row
            } else {
                Direction::Column
            },
            wrap: None,
            gap: None,
            padding: None,
            align: (align != Align::Start).then_some(align),
            justify: (justify != Justify::Start).then_some(justify),
        },
        gap: if between || kids.len() < 2 { 0.0 } else { gap },
        padding: padding.map(tidy),
        fills,
        hugs_width,
        hugs_height,
    })
}

/// Whether a layer's own size comes from what is in it, for a row of one.
fn hugs(plan: &Plan) -> bool {
    plan.mode == Mode::Flow && !plan.kids.is_empty()
}

/// Lines of layers, as a grid or a row that wraps.
fn wrapped(plan: &Plan, kids: &[&Plan]) -> Option<Arranged> {
    let flow = plan.flow.as_ref()?;
    if !flow.wrap && !flow.display.contains("grid") {
        return None;
    }
    let mut lines: Vec<Vec<&Plan>> = Vec::new();
    for kid in kids {
        match lines.last_mut() {
            Some(line) if kid.at.x >= line[line.len() - 1].at.x + 1.0 => line.push(kid),
            _ => lines.push(vec![kid]),
        }
    }
    let bottom = |line: &[&Plan]| {
        line.iter()
            .map(|k| k.at.y + k.at.h)
            .fold(f64::MIN, f64::max)
    };
    let mut gaps = Vec::new();
    for line in &lines {
        gaps.extend(line.windows(2).map(|p| p[1].at.x - right(&p[0].at)));
    }
    gaps.extend(lines.windows(2).map(|p| p[1][0].at.y - bottom(&p[0])));
    let starts: Vec<f64> = lines.iter().map(|l| l[0].at.x).collect();
    let level = lines.iter().all(|line| {
        let tops: Vec<f64> = line.iter().map(|k| k.at.y).collect();
        spread(&tops) <= 1.0
    });
    if !level || spread(&starts) > 1.0 || spread(&gaps) > 1.0 || gaps[0] < -0.5 {
        return None;
    }
    let gap = tidy(gaps[0].max(0.0));
    let left = starts[0] - plan.at.x;
    let widest = kids.iter().map(|k| right(&k.at)).fold(f64::MIN, f64::max);
    let trail = (right(&plan.at) - widest).clamp(0.0, left.max(plan.inside[1]).max(0.0));
    let edge = right(&plan.at) - trail;
    // Each line has to be full, or the next layer would be on it.
    let full = lines
        .windows(2)
        .all(|p| right(&p[0][p[0].len() - 1].at) + gap + p[1][0].at.w > edge + 0.5);
    let top = lines[0][0].at.y - plan.at.y;
    let after = plan.at.y + plan.at.h - bottom(&lines[lines.len() - 1]);
    if !full || left < -0.5 || top < -0.5 || after < -0.5 {
        return None;
    }
    Some(Arranged {
        layout: Layout {
            direction: Direction::Row,
            wrap: Some(true),
            gap: None,
            padding: None,
            align: None,
            justify: None,
        },
        gap,
        padding: [top.max(0.0), trail, after, left.max(0.0)].map(tidy),
        fills: vec![false; kids.len()],
        hugs_width: false,
        hugs_height: true,
    })
}

/// Whether a layer is a box that can have any width.
fn is_box(plan: &Plan) -> bool {
    match plan.node.kind {
        NodeType::Frame => plan.node.children.is_empty(),
        NodeType::Rect => true,
        _ => false,
    }
}

// MARK: Writing it down

const fn num(value: f64) -> Option<NumValue> {
    Some(NumValue::Num(value))
}

/// The layer with its place and size. `around` is the frame it is in, when it
/// has to be placed there, and `fills` whether it fills that across.
fn emit(plan: &Plan, around: Option<(&Rect, bool)>, fills: bool) -> Node {
    let mut node = plan.node.clone();
    if let Some((frame, in_flow)) = around {
        node.x = num(tidy(plan.at.x - frame.x));
        node.y = num(tidy(plan.at.y - frame.y));
        node.absolute = in_flow.then_some(true);
        if let Some(grew) = plan.words.as_ref().and_then(|w| w.grew) {
            // A line at the end of its frame stays there, and one in the middle too.
            let (before, after) = (plan.at.x - frame.x, right(frame) - right(&plan.at));
            let share = if (before - after).abs() <= 2.0 {
                0.5
            } else {
                f64::from(u8::from(after < before))
            };
            node.x = num(tidy(before - grew * share));
        }
    }
    let (width, height) = (num(tidy(plan.at.w)), num(tidy(plan.at.h)));
    if let Some(words) = &plan.words {
        let one_line = words.lines <= 1 && !words.pinned;
        let from_start = words.align == TextAlign::Start || (words.ink - plan.at.w).abs() <= 1.5;
        if words.grew.is_some() {
            return node;
        }
        node.width = match () {
            () if one_line && from_start => None,
            // Rounded up, or the last word can go to a line of its own.
            () => num(plan.at.w.ceil()),
        };
        if fills {
            node.width = Some(NumValue::Ref(FILL.into()));
        }
        return node;
    }
    (node.width, node.height) = (width, height);
    let arranged = arrange(plan);
    if let Some(found) = &arranged {
        let hugs = plan.mode == Mode::Flow && plan.node.id != "page";
        if hugs && found.hugs_width && !fills {
            node.width = Some(NumValue::Ref(HUG.into()));
        }
        if hugs && found.hugs_height {
            node.height = Some(NumValue::Ref(HUG.into()));
        }
        let mut layout = found.layout.clone();
        layout.gap = (found.gap > 0.0).then_some(NumValue::Num(found.gap));
        layout.padding = padding(found.padding.map(NumValue::Num));
        node.layout = Some(layout);
    }
    if fills {
        node.width = Some(NumValue::Ref(FILL.into()));
    }
    if plan.kids.is_empty() {
        return node;
    }
    let mut fill = arranged.iter().flat_map(|a| &a.fills);
    let row = arranged
        .as_ref()
        .is_some_and(|a| a.layout.direction == Direction::Row);
    node.children = plan
        .kids
        .iter()
        .map(|kid| {
            if kid.apart || arranged.is_none() {
                return emit(kid, Some((&plan.at, arranged.is_some())), false);
            }
            let fills = *fill.next().unwrap_or(&false);
            let mut child = emit(kid, None, fills && !row);
            if fills && row {
                child.height = Some(NumValue::Ref(FILL.into()));
            }
            child
        })
        .collect();
    node
}

fn padding(sides: [NumValue; 4]) -> Option<Padding> {
    let is_zero = |v: &NumValue| *v == NumValue::Num(0.0);
    if sides.iter().all(is_zero) {
        return None;
    }
    if sides.iter().all(|s| *s == sides[0]) {
        let [all, ..] = sides;
        return Some(Padding::All(all));
    }
    let [top, right, bottom, left] = sides.map(|s| (!is_zero(&s)).then_some(s));
    Some(Padding::Sides(Sides {
        top,
        right,
        bottom,
        left,
    }))
}

/// Replaces spacing by the project's tokens, now that it is final.
fn link(plan: &Plan, node: &mut Node, linker: &mut Linker) {
    if let Some(layout) = &mut node.layout {
        let mut token = |value: &NumValue, field, from| match value {
            NumValue::Num(n) => {
                let place = Place {
                    layer: &plan.node.id,
                    field,
                    variables: variables(&plan.links, from),
                    dark: None,
                };
                linker.size(*n, &place)
            }
            other => other.clone(),
        };
        if let Some(gap) = &mut layout.gap {
            *gap = token(gap, "layout.gap", "gap");
        }
        match &mut layout.padding {
            Some(Padding::All(all)) => *all = token(all, "layout.padding", "padding"),
            Some(Padding::Sides(s)) => {
                let sides = [&mut s.top, &mut s.right, &mut s.bottom, &mut s.left];
                for value in sides.into_iter().flatten() {
                    *value = token(value, "layout.padding", "padding");
                }
            }
            None => {}
        }
    }
    for (kid, node) in plan.kids.iter().zip(&mut node.children) {
        link(kid, node, linker);
    }
}
