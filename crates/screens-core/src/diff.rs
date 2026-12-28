//! What changed between two versions of a screen, layer by layer.
//!
//! This compares [`ResolvedScreen`]s: what a person sees, after tokens,
//! components, breakpoints and auto layout. A token edit therefore shows up on
//! every layer it recolors, and a token renamed to the same value shows up
//! nowhere. It knows nothing about where the two versions came from, so it
//! serves a review against the last commit (see [`crate::review`]) as well as
//! a before and after around an agent's edit.

use crate::color::Color;
use crate::colorspace::{ColorSpace, SpaceColor};
use crate::model::{Modes, NodeType};
use crate::resolve::{Rect, ResolvedNode, ResolvedScreen, ResolvedText};
use serde::Serialize;
use std::collections::{BTreeSet, HashMap, HashSet};

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum LayerState {
    Added,
    Changed,
    Removed,
}

/// One field that is different, with both values as short text for people.
/// `None` means the field was not set, or is not any more.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FieldChange {
    /// A stable name, as fields are named in the format where there is one:
    /// `fill`, `text`, `style.fontSize`, `a11y.label`, `position`, `size`...
    pub field: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

/// One layer that is different.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LayerChange {
    /// As in [`ResolvedNode::id`]: `instanceId/nodeId` inside an instance.
    pub id: String,
    /// What to call it: its name, else its text, else its id.
    pub title: String,
    pub kind: NodeType,
    /// The component, when the layer is an instance.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub component: Option<String>,
    pub state: LayerState,
    /// Where it was and is, in screen points.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before: Option<Rect>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after: Option<Rect>,
    /// For a layer added or removed: how many layers inside came or went with
    /// it. They are counted here instead of being listed one by one.
    pub contains: usize,
    /// For a layer added or removed: it is in both files, but hidden in one.
    /// Only known to callers that have the documents; [`compare`] says false.
    pub hidden: bool,
    /// Only its position or size changed, which is often auto layout making
    /// room for another change rather than an edit to this layer.
    pub layout_only: bool,
    /// What is different, for a changed layer.
    pub fields: Vec<FieldChange>,
}

/// Everything that is different between two versions of a screen.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ScreenDiff {
    /// Changes to the screen itself: `name`, `size`, `fill`, and
    /// `modes.<collection>` for a token mode it sets.
    pub fields: Vec<FieldChange>,
    /// Added and changed layers in paint order, then removed ones.
    pub layers: Vec<LayerChange>,
}

impl ScreenDiff {
    pub fn is_empty(&self) -> bool {
        self.fields.is_empty() && self.layers.is_empty()
    }
}

/// A layer with what comparing it needs from its surroundings.
struct Placed<'a> {
    node: &'a ResolvedNode,
    /// Index of the parent layer in the same list, or `None` at the top.
    parent: Option<usize>,
    /// Position among its siblings.
    index: usize,
}

/// Ids are unique in a valid screen. In an invalid one, the second `x` of one
/// version is compared with the second `x` of the other.
type Key<'a> = (&'a str, usize);

struct Layers<'a> {
    placed: Vec<Placed<'a>>,
    keys: Vec<Key<'a>>,
    by_key: HashMap<Key<'a>, usize>,
}

impl<'a> Layers<'a> {
    fn new(screen: &'a ResolvedScreen) -> Self {
        fn go<'a>(nodes: &'a [ResolvedNode], parent: Option<usize>, out: &mut Vec<Placed<'a>>) {
            for (index, node) in nodes.iter().enumerate() {
                out.push(Placed {
                    node,
                    parent,
                    index,
                });
                go(&node.children, Some(out.len() - 1), out);
            }
        }
        let mut placed = Vec::new();
        go(&screen.children, None, &mut placed);
        let mut seen: HashMap<&str, usize> = HashMap::new();
        let keys: Vec<Key> = placed
            .iter()
            .map(|p| {
                let n = seen.entry(&p.node.id).or_default();
                *n += 1;
                (p.node.id.as_str(), *n)
            })
            .collect();
        let by_key = keys.iter().enumerate().map(|(i, k)| (*k, i)).collect();
        Layers {
            placed,
            keys,
            by_key,
        }
    }

    fn parent_key(&self, i: usize) -> Option<Key<'a>> {
        self.placed[i].parent.map(|p| self.keys[p])
    }

    fn parent_title(&self, i: usize) -> Option<String> {
        self.placed[i].parent.map(|p| title(self.placed[p].node))
    }
}

/// Compares two versions of a screen. Layers are matched by id.
pub fn compare(before: &ResolvedScreen, after: &ResolvedScreen) -> ScreenDiff {
    compare_with(before, after, &|_| false)
}

/// Like [`compare`], where `image_changed` says whether the image file at a
/// `src` is different although its path is the same.
pub fn compare_with(
    before: &ResolvedScreen,
    after: &ResolvedScreen,
    image_changed: &dyn Fn(&str) -> bool,
) -> ScreenDiff {
    let mut screen = Fields::default();
    screen.text("name", &before.name, &after.name);
    screen.text(
        "size",
        &size(before.width, before.height),
        &size(after.width, after.height),
    );
    screen.modes(&before.own_modes, &after.own_modes);
    screen.color("fill", Some(before.background), Some(after.background));

    let (old, new) = (Layers::new(before), Layers::new(after));
    let reordered = reordered(&old, &new);
    let mut layers = Vec::new();
    for (i, key) in new.keys.iter().enumerate() {
        let Some(&j) = old.by_key.get(key) else {
            layers.extend(whole(&new, i, &old, LayerState::Added));
            continue;
        };
        let (b, a) = (old.placed[j].node, new.placed[i].node);
        let mut fields = Fields::default();
        if b.kind != a.kind {
            fields.text("type", &word(&b.kind), &word(&a.kind));
        }
        fields.option("name", b.name.clone(), a.name.clone());
        fields.option("component", b.component.clone(), a.component.clone());
        fields.modes(&b.modes, &a.modes);
        let same_parent = old.parent_key(j) == new.parent_key(i);
        if !same_parent {
            fields.push("parent", old.parent_title(j), new.parent_title(i));
        } else if reordered.contains(key) {
            fields.text(
                "order",
                &(old.placed[j].index + 1).to_string(),
                &(new.placed[i].index + 1).to_string(),
            );
        }
        look(b, a, &mut fields, image_changed);
        // Opacity includes the ancestors'. A faded group is one change, not
        // one for each layer in it.
        let own = |l: &Layers, k: usize| {
            let above = l.placed[k].parent.map_or(1.0, |p| l.placed[p].node.opacity);
            let shown = l.placed[k].node.opacity;
            if above > 0.0 { shown / above } else { 1.0 }
        };
        let (ob, oa) = (own(&old, j), own(&new, i));
        if (ob - oa).abs() > 0.001 {
            let percent = |v: f32| format!("{}%", number(f64::from(v) * 100.0));
            fields.text("opacity", &percent(ob), &percent(oa));
        }
        let content = fields.0.len();
        // Layers that only came along when their parent moved did not change.
        let origin = |l: &Layers, k: usize| match l.placed[k].parent {
            Some(p) if same_parent => {
                let (r, p) = (l.placed[k].node.rect, l.placed[p].node.rect);
                (r.x - p.x, r.y - p.y)
            }
            _ => (l.placed[k].node.rect.x, l.placed[k].node.rect.y),
        };
        let ((bx, by), (ax, ay)) = (origin(&old, j), origin(&new, i));
        if moved(bx, ax) || moved(by, ay) {
            let at = |x: f64, y: f64| format!("{}, {}", number(x), number(y));
            fields.text("position", &at(bx, by), &at(ax, ay));
        }
        if moved(b.rect.w, a.rect.w) || moved(b.rect.h, a.rect.h) {
            fields.text("size", &size(b.rect.w, b.rect.h), &size(a.rect.w, a.rect.h));
        }
        if !fields.0.is_empty() {
            layers.push(LayerChange {
                id: a.id.clone(),
                title: title(a),
                kind: a.kind,
                component: a.component.clone(),
                state: LayerState::Changed,
                before: Some(b.rect),
                after: Some(a.rect),
                contains: 0,
                hidden: false,
                layout_only: content == 0,
                fields: fields.0,
            });
        }
    }
    for (j, key) in old.keys.iter().enumerate() {
        if !new.by_key.contains_key(key) {
            layers.extend(whole(&old, j, &new, LayerState::Removed));
        }
    }
    ScreenDiff {
        fields: screen.0,
        layers,
    }
}

/// Every layer of a screen that is only in one version, as added or removed.
pub fn all_layers(screen: &ResolvedScreen, state: LayerState) -> ScreenDiff {
    let mut other = screen.clone();
    other.children.clear();
    match state {
        LayerState::Removed => compare(screen, &other),
        _ => compare(&other, screen),
    }
}

/// The change for a layer only in `here`, or `None` when its parent is only
/// in `here` too, and so already stands for it.
fn whole(here: &Layers, i: usize, there: &Layers, state: LayerState) -> Option<LayerChange> {
    let missing = |k: usize| !there.by_key.contains_key(&here.keys[k]);
    if here.placed[i].parent.is_some_and(missing) {
        return None;
    }
    // Layers are in paint order, so the ones inside follow their parent.
    let mut inside = HashSet::from([i]);
    for (k, layer) in here.placed.iter().enumerate().skip(i + 1) {
        match layer.parent {
            Some(p) if inside.contains(&p) => {
                if missing(k) {
                    inside.insert(k);
                }
            }
            // Past the end of this layer's children.
            p if p.is_none_or(|p| p < i) => break,
            _ => {}
        }
    }
    let node = here.placed[i].node;
    let added = state == LayerState::Added;
    Some(LayerChange {
        id: node.id.clone(),
        title: title(node),
        kind: node.kind,
        component: node.component.clone(),
        state,
        before: (!added).then_some(node.rect),
        after: added.then_some(node.rect),
        contains: inside.len() - 1,
        hidden: false,
        layout_only: false,
        fields: Vec::new(),
    })
}

/// Layers that swapped places with siblings. Adding or removing a layer does
/// not reorder the others, and dragging one past three is one move, not four.
fn reordered<'a>(old: &Layers<'a>, new: &Layers<'a>) -> HashSet<Key<'a>> {
    let mut siblings: HashMap<Option<usize>, Vec<(usize, usize)>> = HashMap::new();
    for (i, key) in new.keys.iter().enumerate() {
        if let Some(&j) = old.by_key.get(key)
            && old.parent_key(j) == new.parent_key(i)
        {
            siblings
                .entry(new.placed[i].parent)
                .or_default()
                .push((i, old.placed[j].index));
        }
    }
    let mut out = HashSet::new();
    for group in siblings.into_values() {
        if group.is_sorted_by_key(|(_, was)| *was) {
            continue;
        }
        // The longest run still in its old order stayed; the rest moved.
        let mut best: Vec<(usize, Option<usize>)> = Vec::with_capacity(group.len());
        for (k, (_, was)) in group.iter().enumerate() {
            let prev = (0..k)
                .filter(|&p| group[p].1 < *was)
                .max_by_key(|&p| best[p].0);
            best.push((prev.map_or(1, |p| best[p].0 + 1), prev));
        }
        let mut stayed = HashSet::new();
        let mut at = (0..best.len()).max_by_key(|&k| best[k].0);
        while let Some(k) = at {
            stayed.insert(k);
            at = best[k].1;
        }
        for (k, (i, _)) in group.iter().enumerate() {
            if !stayed.contains(&k) {
                out.insert(new.keys[*i]);
            }
        }
    }
    out
}

/// How a layer is drawn and read out, apart from where it is.
fn look(b: &ResolvedNode, a: &ResolvedNode, out: &mut Fields, image: &dyn Fn(&str) -> bool) {
    if let (Some(b), Some(a)) = (&b.text, &a.text) {
        out.text("text", &b.content, &a.content);
        out.text("style.fontFamily", &b.font_family, &a.font_family);
        out.number("style.fontSize", Some(b.font_size), Some(a.font_size));
        out.number("style.fontWeight", Some(b.font_weight), Some(a.font_weight));
        out.text(
            "style.fontStyle",
            &word(&b.font_style),
            &word(&a.font_style),
        );
        out.number("style.lineHeight", Some(b.line_height), Some(a.line_height));
        out.color("style.color", Some(b.color), Some(a.color));
        out.text("style.align", &word(&b.align), &word(&a.align));
        if b.underline != a.underline {
            let (b, a) = (yes_no(b.underline), yes_no(a.underline));
            out.text("style.underline", &b, &a);
        }
        spans(b, a, out);
    }
    out.color("fill", b.fill, a.fill);
    out.color("stroke", b.stroke.map(|s| s.0), a.stroke.map(|s| s.0));
    out.number("strokeWidth", b.stroke.map(|s| s.1), a.stroke.map(|s| s.1));
    let color = |n: &ResolvedNode| n.outline.map(|o| o.color);
    out.color("outline.color", color(b), color(a));
    let width = |n: &ResolvedNode| n.outline.map(|o| o.width);
    out.number("outline.width", width(b), width(a));
    let offset = |n: &ResolvedNode| n.outline.map(|o| o.offset);
    out.number("outline.offset", offset(b), offset(a));
    let states = |n: &ResolvedNode| (!n.states.is_empty()).then(|| n.states.join(", "));
    out.option("states", states(b), states(a));
    out.number("radius", Some(b.radius), Some(a.radius));
    if let (Some(b), Some(a)) = (&b.path, &a.path) {
        // Path data says little to people, so only that it changed.
        if b.d != a.d {
            out.push("d", None, None);
        }
        out.text("fillRule", &word(&b.fill_rule), &word(&a.fill_rule));
        out.text("strokeCap", &word(&b.stroke_cap), &word(&a.stroke_cap));
        out.text("strokeJoin", &word(&b.stroke_join), &word(&a.stroke_join));
    }
    if b.kind == a.kind && b.clip != a.clip {
        out.text("clip", &yes_no(b.clip), &yes_no(a.clip));
    }
    // Seen only in right-to-left languages, so nothing else here shows it.
    let mirror = |n: &ResolvedNode| n.mirror.map(yes_no);
    out.option("mirror", mirror(b), mirror(a));
    if b.layout_wrap != a.layout_wrap {
        let (b, a) = (yes_no(b.layout_wrap), yes_no(a.layout_wrap));
        out.text("layout.wrap", &b, &a);
    }
    out.option("src", b.src.clone(), a.src.clone());
    if let Some(src) = a.src.as_deref()
        && b.src == a.src
        && image(src)
    {
        out.push("image", None, None);
    }
    let repeat = |n: &ResolvedNode| n.playback.and_then(|p| p.repeat).map(yes_no);
    out.option("playback.loop", repeat(b), repeat(a));
    let still = |n: &ResolvedNode| n.playback.and_then(|p| p.still);
    out.number("playback.still", still(b), still(a));
    let (b, a) = (&b.a11y, &a.a11y);
    out.option(
        "a11y.role",
        b.role.map(|r| word(&r)),
        a.role.map(|r| word(&r)),
    );
    out.option("a11y.label", b.label.clone(), a.label.clone());
    out.option("a11y.hint", b.hint.clone(), a.hint.clone());
    let hidden = |v: Option<bool>| v.unwrap_or(false);
    if hidden(b.hidden) != hidden(a.hidden) {
        let (b, a) = (yes_no(hidden(b.hidden)), yes_no(hidden(a.hidden)));
        out.text("a11y.hidden", &b, &a);
    }
    let text = |v: Option<i32>| v.map(|v| v.to_string());
    out.option(
        "a11y.level",
        text(b.level.map(i32::from)),
        text(a.level.map(i32::from)),
    );
    out.option("a11y.order", text(b.order), text(a.order));
}

/// The parts of a text that look different. A name used several times is
/// compared by its first, as they share their look, and by all its words.
fn spans(b: &ResolvedText, a: &ResolvedText, out: &mut Fields) {
    let names: BTreeSet<&String> = b.spans.iter().chain(&a.spans).map(|s| &s.name).collect();
    for name in names {
        let of = |t: &ResolvedText| {
            let all = t.spans.iter().filter(|s| s.name == *name);
            let words: Vec<&str> = all.map(|s| s.text.as_str()).collect();
            (!words.is_empty()).then(|| words.join(", "))
        };
        let field = format!("spans.{name}");
        out.option(&field, of(b), of(a));
        let first = |t: &ResolvedText| t.spans.iter().position(|s| s.name == *name);
        let (Some(bi), Some(ai)) = (first(b), first(a)) else {
            continue;
        };
        let (bs, as_) = (&b.spans[bi], &a.spans[ai]);
        if bs.link != as_.link {
            let link = format!("{field}.link");
            out.text(&link, &yes_no(bs.link), &yes_no(as_.link));
        }
        let (bl, al) = (b.look("", Some(bs)), a.look("", Some(as_)));
        let (bt, at) = (b.look("", None), a.look("", None));
        let field = |part: &str| format!("{field}.style.{part}");
        // What it has from the whole text is reported there.
        if (bl.font_family, al.font_family) != (bt.font_family, at.font_family) {
            out.text(&field("fontFamily"), bl.font_family, al.font_family);
        }
        if (bl.font_size, al.font_size) != (bt.font_size, at.font_size) {
            out.number(&field("fontSize"), Some(bl.font_size), Some(al.font_size));
        }
        if (bl.font_weight, al.font_weight) != (bt.font_weight, at.font_weight) {
            let (b, a) = (Some(bl.font_weight), Some(al.font_weight));
            out.number(&field("fontWeight"), b, a);
        }
        if (bl.font_style, al.font_style) != (bt.font_style, at.font_style) {
            let (b, a) = (word(&bl.font_style), word(&al.font_style));
            out.text(&field("fontStyle"), &b, &a);
        }
        if (bl.color, al.color) != (bt.color, at.color) {
            out.color(&field("color"), Some(bl.color), Some(al.color));
        }
        if (bl.underline, al.underline) != (bt.underline, at.underline) {
            let (b, a) = (yes_no(bl.underline), yes_no(al.underline));
            out.text(&field("underline"), &b, &a);
        }
    }
}

/// Collects the fields that differ.
#[derive(Default)]
struct Fields(Vec<FieldChange>);

impl Fields {
    fn push(&mut self, field: &str, before: Option<String>, after: Option<String>) {
        self.0.push(FieldChange {
            field: field.into(),
            before,
            after,
        });
    }

    fn option(&mut self, field: &str, before: Option<String>, after: Option<String>) {
        if before != after {
            self.push(field, before, after);
        }
    }

    fn text(&mut self, field: &str, before: &str, after: &str) {
        if before != after {
            self.push(field, Some(before.into()), Some(after.into()));
        }
    }

    fn modes(&mut self, before: &Modes, after: &Modes) {
        let collections: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
        for c in collections {
            let get = |modes: &Modes| modes.get(c).cloned();
            self.option(&format!("modes.{c}"), get(before), get(after));
        }
    }

    fn number(&mut self, field: &str, before: Option<f64>, after: Option<f64>) {
        let same = match (before, after) {
            (Some(b), Some(a)) => !moved(b, a),
            (b, a) => b.is_none() && a.is_none(),
        };
        if !same {
            self.push(field, before.map(number), after.map(number));
        }
    }

    fn color(&mut self, field: &str, before: Option<Color>, after: Option<Color>) {
        if before == after {
            return;
        }
        let hex = |c: Option<Color>| c.map(|c| c.to_hex());
        let (b, a) = (hex(before), hex(after));
        if b != a {
            return self.push(field, b, a);
        }
        // Different colors that look the same in sRGB.
        let css =
            |c: Option<Color>| c.map(|c| SpaceColor::from_color(c, ColorSpace::DisplayP3).to_css());
        let (b, a) = (css(before), css(after));
        self.option(field, b, a);
    }
}

/// Layout sums can differ in the last bits; less than a hundredth of a point
/// is no change.
fn moved(before: f64, after: f64) -> bool {
    (before - after).abs() > 0.01
}

fn number(v: f64) -> String {
    let r = (v * 100.0).round() / 100.0;
    // Not "-0".
    (if r == 0.0 { 0.0 } else { r }).to_string()
}

fn size(w: f64, h: f64) -> String {
    format!("{} × {}", number(w), number(h))
}

fn yes_no(v: bool) -> String {
    if v { "yes" } else { "no" }.into()
}

/// An enum as the format writes it.
fn word<T: Serialize>(v: &T) -> String {
    match serde_json::to_value(v) {
        Ok(serde_json::Value::String(s)) => s,
        _ => String::new(),
    }
}

pub(crate) fn title(n: &ResolvedNode) -> String {
    let text = n.text.as_ref().map(|t| t.content.trim());
    n.name
        .as_deref()
        .or(text.filter(|t| !t.is_empty()))
        .unwrap_or(&n.id)
        .to_owned()
}
