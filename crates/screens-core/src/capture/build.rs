//! The layers of a page as layers of a screen, each with the place the browser
//! gave it. `layout` then finds the auto layout that puts them there.

use super::dark::Seen;
use super::link::{InDark, Linker, Place, variables};
use super::pictures::{Picture, Pictures};
use super::{
    Capture, Flow, Layer, LayerKind, Links, Lost, Report, Run, Unclear, Width, css_color, layout,
};
use crate::model::*;
use crate::project::Project;
use crate::resolve::{Rect, TextMeasurer};
use crate::svg;
use crate::tokens::Typography;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Frames in frames, at most. A file's JSON can only nest so deep, and no design
/// needs this many.
const MAX_DEPTH: usize = 40;
/// Boxes in boxes that are followed on the page.
const MAX_PAGE_DEPTH: usize = 300;
/// How far apart two edges can be and still be the same one.
const SAME: f64 = 1.0;
/// Stands in for what can't be drawn.
const PLACEHOLDER: &str = "#e5e5e5";

/// What the widths of a page have in common, so that a part of it is the same
/// layer in each: `Layer::number` says which part one is.
#[derive(Default)]
pub(super) struct Shared {
    /// Boxes that are a frame at some width, and so at every one.
    keep: HashSet<usize>,
    /// Pictures that have a box around them at some width.
    boxed: HashSet<usize>,
    /// Outermost boxes that aren't only what is around everything.
    stays: HashSet<usize>,
    /// The ids of a part's layers, by what each is for.
    ids: HashMap<(usize, String), String>,
    /// Those in a drawing.
    drawings: HashMap<usize, BTreeSet<String>>,
    taken: BTreeSet<String>,
    pub files: BTreeMap<String, Vec<u8>>,
}

impl Shared {
    /// Forgets the layers and keeps what each part turned out to be, to go
    /// through every width again. Says how much that is: it only grows.
    pub fn again(&mut self) -> usize {
        self.ids.clear();
        self.drawings.clear();
        self.taken.clear();
        self.files.clear();
        self.keep.len() + self.boxed.len() + self.stays.len()
    }
}

/// A layer with its place on the page.
pub(super) struct Plan {
    /// Everything but where it is and how big.
    pub node: Node,
    /// The part of the page it is.
    pub number: Option<usize>,
    pub at: Rect,
    pub kids: Vec<Plan>,
    /// Out of the flow, where it is.
    pub apart: bool,
    pub z: f64,
    pub flow: Option<Flow>,
    /// Padding and border together: top, right, bottom and left.
    pub inside: [f64; 4],
    pub links: Links,
    pub words: Option<Words>,
    pub mode: layout::Mode,
}

/// What laying out a text needs to know.
pub(super) struct Words {
    pub ink: f64,
    pub lines: usize,
    pub align: TextAlign,
    /// Keep the browser's width, as the font here is narrower.
    pub pinned: bool,
    /// How much wider one line is here than in the browser, once it is known not
    /// to fit there. It then takes the width it needs.
    pub grew: Option<f64>,
}

pub(super) struct Maker<'a> {
    capture: &'a Capture,
    kids: Vec<Vec<usize>>,
    measurer: &'a dyn TextMeasurer,
    pub shared: Shared,
    pub linker: Linker,
    pictures: Pictures<'a>,
    lost: BTreeMap<String, (usize, Vec<String>)>,
    /// Fonts that text asks for and that aren't here.
    fonts: BTreeMap<String, Vec<String>>,
    pub notes: Vec<String>,
}

impl<'a> Maker<'a> {
    pub fn new(
        project: &'a Project,
        capture: &'a Capture,
        screen: &str,
        measurer: &'a dyn TextMeasurer,
        mut shared: Shared,
    ) -> Self {
        let (kids, _) = super::align::tree(capture);
        shared.taken.insert("page".into());
        let files = std::mem::take(&mut shared.files);
        let lost = capture.lost.iter().map(|(k, n)| (k.clone(), (*n, vec![])));
        let mut maker = Maker {
            capture,
            kids,
            measurer,
            shared,
            linker: Linker::new(project, capture.width),
            pictures: Pictures::new(project, capture, screen, files),
            lost: lost.collect(),
            fonts: BTreeMap::new(),
            notes: Vec::new(),
        };
        if capture.cut {
            maker.lose("cut", None);
        }
        maker
    }

    pub fn page_fill(&mut self) -> ColorValue {
        let place = Place {
            layer: "",
            field: "fill",
            variables: &self.capture.fill_links,
            dark: self
                .capture
                .in_dark
                .as_ref()
                .map(|(color, variables)| InDark {
                    color: Some(color),
                    variables,
                }),
        };
        let fill = self.linker.color(&self.capture.fill, &place);
        fill.unwrap_or_else(|| ColorValue("#ffffff".into()))
    }

    /// The whole page, as one frame with everything in it.
    pub fn page(&mut self) -> Option<Plan> {
        let at = Rect {
            x: 0.0,
            y: 0.0,
            w: self.capture.width,
            h: self.capture.height,
        };
        let tops: Vec<usize> = (0..self.capture.layers.len())
            .filter(|&i| self.capture.layers[i].parent < 0)
            .collect();
        let mut kids = Vec::new();
        for i in tops {
            kids.extend(self.layer(i, 0, 1));
        }
        // The body, when it is only what is around everything.
        let mut inside = [0.0; 4];
        let mut flow = None;
        if let [body] = &mut kids[..]
            && body.node.kind == NodeType::Frame
            && body.node.a11y.is_none()
            && body.node.stroke.is_none()
            && (body.node.fill.is_none() || body.node.id == "body")
            && body.at.x.abs() <= SAME
            && body.at.y.abs() <= SAME
            && !body.kids.is_empty()
            && body.number.is_none_or(|n| !self.shared.stays.contains(&n))
        {
            inside = body.inside;
            flow = body.flow.take();
            kids = std::mem::take(&mut kids[0].kids);
        } else {
            self.shared
                .stays
                .extend(kids.iter().filter_map(|k| k.number));
        }
        if kids.is_empty() {
            return None;
        }
        let mut node = Node::new("page", NodeType::Frame);
        node.name = Some("Page".into());
        Some(self.frame(node, at, kids, true, inside, flow, Links::new()))
    }

    fn lose(&mut self, kind: &str, layer: Option<&str>) {
        let (count, layers) = self.lost.entry(kind.to_owned()).or_default();
        *count += 1;
        if let Some(id) = layer
            && !layers.iter().any(|l| l == id)
        {
            layers.push(id.to_owned());
        }
    }

    /// The id of a layer for `part` of what is on the page, such as `text`. It
    /// has one from another width, or gets one from words that nothing has yet.
    fn id(&mut self, layer: &Layer, part: &str, words: &str, or: &str) -> String {
        let key = (layer.number, part.to_owned());
        if let Some(id) = self.shared.ids.get(&key) {
            return id.clone();
        }
        let base = slug(words, or);
        let more = (2..).map(|n| format!("{base}-{n}"));
        let mut all = std::iter::once(base.clone()).chain(more);
        let id = all.find(|id| !self.shared.taken.contains(id));
        let id = id.expect("numbers never run out");
        self.shared.taken.insert(id.clone());
        self.shared.ids.insert(key, id.clone());
        id
    }

    /// What a layer of the page becomes: nothing when there is nothing to see or
    /// read, and what is in it when the box itself does nothing.
    fn layer(&mut self, i: usize, page_depth: usize, depth: usize) -> Vec<Plan> {
        let capture = self.capture;
        let layer = &capture.layers[i];
        if page_depth > MAX_PAGE_DEPTH {
            self.lose("cut", None);
            return Vec::new();
        }
        match layer.kind {
            LayerKind::Text => self.text(layer).into_iter().collect(),
            LayerKind::Picture => vec![self.picture(layer)],
            LayerKind::Control => vec![self.control(layer)],
            LayerKind::Embed => vec![self.stand_in(layer, "embed")],
            LayerKind::Box => self.boxed(i, layer, page_depth, depth),
        }
    }

    fn boxed(&mut self, i: usize, layer: &Layer, page_depth: usize, depth: usize) -> Vec<Plan> {
        let at = rect(layer);
        let mut kids = Vec::new();
        for kid in self.kids[i].clone() {
            kids.extend(self.layer(kid, page_depth + 1, depth + 1));
        }
        if layer.clip && at.w > 0.0 && at.h > 0.0 {
            let before = kids.len();
            kids.retain(|k| !k.at.is_apart_from(&at));
            for _ in kids.len()..before {
                self.lose("scrolledAway", None);
            }
        }
        let a11y = semantics(layer);
        let role = a11y.as_ref().and_then(|a| a.role);
        let acts = role.is_some_and(Role::is_interactive);
        let painted = layer.fill.is_some() || layer.borders.is_some();
        let has_size = at.w >= 0.5 && at.h >= 0.5;
        let says = !layer.lost.is_empty() || layer.opacity.is_some();
        let keep = self.shared.keep.contains(&layer.number) && depth <= MAX_DEPTH;
        if kids.is_empty() && (!has_size || !(painted || acts || says || keep)) {
            return kids;
        }
        let deep = depth > MAX_DEPTH;
        if (!has_size && !keep) || deep {
            for kind in &layer.lost {
                self.lose(kind, None);
            }
            if deep && (painted || role.is_some()) {
                self.lose("flattened", None);
            }
            return kids;
        }
        // A box around one thing of the same size only says what that is.
        let plain = !painted && layer.opacity.is_none();
        if plain
            && !keep
            && let [kid] = &mut kids[..]
        {
            let same = near(&kid.at, &at);
            let words = kid.words.is_some() && kid.node.a11y.is_none();
            if same && (a11y.is_none() || words) {
                if a11y.is_some() {
                    kid.node.a11y = a11y;
                }
                kid.apart |= is_apart(layer);
                kid.z = kid.z.max(layer.z.unwrap_or(0.0));
                let id = kid.node.id.clone();
                for kind in &layer.lost {
                    self.lose(kind, Some(&id));
                }
                self.note_place(layer, &id);
                return kids;
            }
        }
        self.shared.keep.insert(layer.number);
        let id = self.box_id(layer, role, &kids);
        let mut node = Node::new(id, NodeType::Frame);
        node.a11y = a11y;
        kids.extend(self.paint(&mut node, layer));
        self.lose_all(layer, &node.id);
        self.note_place(layer, &node.id.clone());
        let mut plan = self.frame(
            node,
            at,
            kids,
            layer.clip,
            layer.inside.unwrap_or_default(),
            layer.flow.clone(),
            layer.links.clone(),
        );
        plan.number = Some(layer.number);
        plan.apart = is_apart(layer);
        plan.z = layer.z.unwrap_or(0.0);
        vec![plan]
    }

    fn lose_all(&mut self, layer: &Layer, id: &str) {
        for kind in &layer.lost {
            self.lose(kind, Some(id));
        }
    }

    /// What stays in place while the page scrolls goes in the screen's behavior.
    fn note_place(&mut self, layer: &Layer, id: &str) {
        match layer.position.as_deref() {
            Some("fixed") => self
                .notes
                .push(format!("`{id}` stays in place while the page scrolls.")),
            Some("sticky") => self.notes.push(format!(
                "`{id}` scrolls with the page until it reaches an edge, and stays there."
            )),
            _ => {}
        }
    }

    #[allow(clippy::too_many_arguments)] // Each is one fact about the frame.
    fn frame(
        &mut self,
        mut node: Node,
        at: Rect,
        mut kids: Vec<Plan>,
        clips: bool,
        inside: [f64; 4],
        flow: Option<Flow>,
        links: Links,
    ) -> Plan {
        // Behind everything, in the order of layers too.
        kids.sort_by_key(|k| !(k.apart && k.z < 0.0));
        // One in front of a layer that comes after it.
        let covers = |i: usize| {
            let k = &kids[i];
            let later = kids[i + 1..].iter();
            k.apart && k.z > 0.0 && later.clone().any(|o| o.z < k.z && overlap(&k.at, &o.at))
        };
        let front: Vec<usize> = (0..kids.len()).filter(|&i| covers(i)).collect();
        for i in front.into_iter().rev() {
            let kid = kids.remove(i);
            let id = kid.node.id.clone();
            self.lose("order", Some(&id));
            kids.push(kid);
        }
        if !clips && kids.iter().any(|k| sticks_out(k, &at)) {
            node.clip = Some(false);
        }
        Plan {
            node,
            number: None,
            at,
            kids,
            apart: false,
            z: 0.0,
            flow,
            inside,
            links,
            words: None,
            mode: layout::Mode::Flow,
        }
    }

    fn leaf(&self, node: Node, layer: &Layer) -> Plan {
        Plan {
            node,
            number: Some(layer.number),
            at: rect(layer),
            kids: Vec::new(),
            apart: is_apart(layer),
            z: layer.z.unwrap_or(0.0),
            flow: None,
            inside: [0.0; 4],
            links: Links::new(),
            words: None,
            mode: layout::Mode::Flow,
        }
    }

    fn box_id(&mut self, layer: &Layer, role: Option<Role>, kids: &[Plan]) -> String {
        fn first_words(plan: &Plan) -> Option<&str> {
            let text = plan.node.text.as_deref();
            text.or_else(|| plan.kids.iter().find_map(first_words))
        }
        // One a person wrote, not `:r1:` or `radix-12`.
        let own = layer.id.as_deref().filter(|id| {
            id.len() <= 32
                && id.starts_with(|c: char| c.is_ascii_alphabetic())
                && !id.contains(|c: char| c.is_ascii_digit() || c == ':')
        });
        let words = own.or(layer.label.as_deref());
        let words = words.or_else(|| match role {
            Some(r) if r.is_interactive() => kids.iter().find_map(first_words),
            _ => None,
        });
        let or = match layer.tag.as_str() {
            "nav" => "navigation",
            "ul" | "ol" => "list",
            "li" => "item",
            "a" => "link",
            tag @ ("header" | "main" | "footer" | "section" | "article" | "aside" | "form"
            | "button" | "table" | "body" | "dialog" | "fieldset") => tag,
            "tr" => "row",
            "td" | "th" => "cell",
            "input" | "textarea" => "field",
            "select" => "menu",
            _ => "frame",
        };
        self.id(layer, "frame", words.unwrap_or(or), or)
    }

    /// Sets the fill, border and corners. Sides that differ become lines.
    fn paint<'l>(&mut self, node: &mut Node, layer: &'l Layer) -> Vec<Plan> {
        let id = node.id.clone();
        let dark = layer.in_dark.as_deref();
        let place = |field, from, color: Option<&'l str>| Place {
            layer: &id,
            field,
            variables: variables(&layer.links, from),
            dark: dark.map(|d| InDark {
                color,
                variables: variables(&d.links, from),
            }),
        };
        let dark_fill = dark.and_then(|d| d.fill.as_deref());
        if let Some(fill) = &layer.fill {
            let place = place("fill", "background", dark_fill);
            node.fill = self.linker.color(fill, &place);
        } else if dark_fill.is_some() {
            self.linker.dark.raw.insert(id.clone());
        }
        node.opacity = layer.opacity.map(|o| o.clamp(0.0, 1.0));
        if let Some(radii) = &layer.radii {
            let largest = radii.iter().copied().fold(0.0, f64::max);
            // A square has no other corners than a circle's then.
            node.radius = Some(self.linker.size(largest, &place("radius", "radius", None)));
            if radii.iter().any(|r| (r - largest).abs() > SAME) {
                self.lose("corners", Some(&id));
            }
        }
        let dark_borders = dark.and_then(|d| d.borders.as_ref());
        let Some(borders) = &layer.borders else {
            if dark_borders.is_some() {
                self.linker.dark.raw.insert(id.clone());
            }
            return Vec::new();
        };
        let dark_border = |side: usize| Some(dark_borders?[side].as_ref()?.1.as_str());
        if let [Some(first), ..] = borders
            && borders.iter().all(|b| b.as_ref() == Some(first))
        {
            let stroke = place("stroke", "border", dark_border(0));
            node.stroke = self.linker.color(&first.1, &stroke);
            let place = place("strokeWidth", "borderWidth", None);
            let width = self.linker.size(first.0, &place);
            node.stroke_width = Some(width);
            return Vec::new();
        }
        let at = rect(layer);
        let mut lines = Vec::new();
        for (i, border) in borders.iter().enumerate() {
            let Some((width, color)) = border else {
                continue;
            };
            let side = ["top", "right", "bottom", "left"][i];
            let mut line = Node::new(
                self.id(layer, side, &format!("{id}-{side}-line"), "line"),
                NodeType::Rect,
            );
            let place = place("fill", "border", dark_border(i));
            line.fill = self.linker.color(color, &place);
            let across = Rect { h: *width, ..at };
            let down = Rect { w: *width, ..at };
            let at = match i {
                0 => across,
                1 => Rect {
                    x: at.x + at.w - width,
                    ..down
                },
                2 => Rect {
                    y: at.y + at.h - width,
                    ..across
                },
                _ => down,
            };
            let mut plan = self.leaf(line, layer);
            plan.number = None;
            plan.at = at;
            plan.apart = true;
            plan.z = 0.0;
            lines.push(plan);
        }
        lines
    }

    // MARK: Text

    fn text(&mut self, layer: &Layer) -> Option<Plan> {
        let runs = &layer.runs;
        let base = runs.iter().max_by_key(|r| r.text.chars().count())?;
        let all: String = runs.iter().map(|r| r.text.as_str()).collect();
        if all.trim().is_empty() {
            return None;
        }
        let id = self.id(layer, "text", &all, "text");
        let mut node = Node::new(id.clone(), NodeType::Text);
        let family = self.family(&base.family, &id);
        let size = base.size.clamp(1.0, 1000.0);
        let line_height = (layer.line_height / size * 1000.0).round() / 1000.0;
        let look = Typography {
            font_family: Some(family.clone()),
            font_size: Some(size),
            font_weight: Some(base.weight),
            line_height: Some(line_height),
        };
        let mut style = TextStyle::default();
        match self.linker.typography(&look, &id) {
            Some(token) => style.typography = Some(token),
            None => {
                let place = Place {
                    layer: &id,
                    field: "style.fontSize",
                    variables: variables(&base.links, "fontSize"),
                    dark: None,
                };
                style.font_family = Some(family);
                style.font_size = Some(self.linker.size(size, &place));
                style.font_weight = Some(base.weight.into());
                style.line_height = Some(line_height.into());
            }
        }
        style.color = self.text_color(base, &id);
        style.font_style = base.italic.then_some(FontStyle::Italic);
        style.underline = (base.underline && base.link.is_none()).then_some(true);
        // As they are on the page, whichever way it reads.
        let align = match (layer.align.trim_start_matches("-webkit-"), layer.rtl) {
            ("center", _) => TextAlign::Center,
            ("right", _) | ("end", false) | ("start" | "justify", true) => TextAlign::End,
            _ => TextAlign::Start,
        };
        if layer.align == "justify" {
            self.lose("justified", Some(&id));
        }
        style.align = (align != TextAlign::Start).then_some(align);
        let (text, spans) = self.marked(runs, base, &all, &id);
        node.text = Some(text);
        node.spans = spans;
        node.style = Some(style);
        let kinds: BTreeSet<&String> = runs.iter().flat_map(|r| &r.lost).collect();
        for kind in kinds {
            self.lose(kind, Some(&id));
        }
        let mut plan = self.leaf(node, layer);
        plan.words = Some(Words {
            ink: layer.ink,
            lines: layer.lines,
            align,
            pinned: false,
            grew: None,
        });
        Some(plan)
    }

    fn text_color(&mut self, run: &Run, id: &str) -> Option<ColorValue> {
        let place = Place {
            layer: id,
            field: "style.color",
            variables: variables(&run.links, "color"),
            dark: run.in_dark.as_ref().map(|(color, links)| InDark {
                color: Some(color),
                variables: variables(links, "color"),
            }),
        };
        self.linker.color(&run.color, &place)
    }

    /// The words with marks around links and what looks different.
    fn marked(
        &mut self,
        runs: &[Run],
        base: &Run,
        all: &str,
        id: &str,
    ) -> (String, BTreeMap<String, Span>) {
        // Braces are how a text refers to a string, which a page's never does.
        let plain = |text: &str| text.replace("{strings.", "{\u{2060}strings.");
        let mut text = String::new();
        let mut spans: BTreeMap<String, Span> = BTreeMap::new();
        let mut i = 0;
        while i < runs.len() {
            let link = runs[i].link;
            let group = match link {
                Some(_) => runs[i..].iter().take_while(|r| r.link == link).count(),
                None => 1,
            };
            let around = &runs[i];
            let style = self.difference(base, around, id);
            let outer = (link.is_some() || style.is_some()).then(|| {
                let span = Span {
                    link: link.is_some().then_some(true),
                    style,
                };
                // Each link is one of its own, even when two look the same.
                name_span(&mut spans, span, all, link.is_some())
            });
            text += &outer.as_ref().map_or(String::new(), |n| format!("<{n}>"));
            for run in &runs[i..i + group] {
                let inner = self.difference(around, run, id).map(|style| {
                    let span = Span {
                        link: None,
                        style: Some(style),
                    };
                    name_span(&mut spans, span, all, false)
                });
                match inner {
                    Some(n) => text += &format!("<{n}>{}</{n}>", plain(&run.text)),
                    None => text += &plain(&run.text),
                }
            }
            text += &outer.map_or(String::new(), |n| format!("</{n}>"));
            i += group;
        }
        (text, spans)
    }

    /// What `run` has different from the words around it.
    fn difference(&mut self, around: &Run, run: &Run, id: &str) -> Option<SpanStyle> {
        let other_size = (around.size - run.size).abs() > 0.5;
        if other_size || around.family != run.family {
            self.lose("mixedType", Some(id));
        }
        // The browser underlines a link by itself, so it says so either way.
        let underline = |r: &Run| r.underline;
        let mut style = SpanStyle {
            font_weight: (around.weight != run.weight).then(|| run.weight.into()),
            font_style: (around.italic != run.italic).then_some(if run.italic {
                FontStyle::Italic
            } else {
                FontStyle::Normal
            }),
            underline: (underline(around) != underline(run)).then_some(run.underline),
            ..Default::default()
        };
        if run.link.is_some() && around.link.is_none() && run.underline {
            style.underline = Some(true);
        }
        if around.color != run.color {
            style.color = self.text_color(run, id);
        }
        (style != SpanStyle::default()).then_some(style)
    }

    /// The font a list of them comes down to: the first that the page brought or
    /// that is here.
    fn family(&mut self, list: &str, id: &str) -> String {
        let here = |name: &str| self.measurer.has_font(name);
        for name in list.split(',') {
            let name = name.trim().trim_matches(['"', '\'']);
            let generic = match name.to_ascii_lowercase().as_str() {
                "-apple-system" | "blinkmacsystemfont" | "system-ui" | "ui-sans-serif" => {
                    return "system-ui".into();
                }
                // What browsers on a Mac show.
                "sans-serif" => ["Helvetica", "sans-serif"],
                "serif" | "ui-serif" => ["Times", "serif"],
                "monospace" | "ui-monospace" => ["Menlo", "monospace"],
                "" | "cursive" | "fantasy" | "ui-rounded" => continue,
                _ => ["", ""],
            };
            if !generic[1].is_empty() {
                let [first, or] = generic;
                return if here(first) { first } else { or }.to_owned();
            }
            let brought = self.capture.web_fonts.iter().any(|f| f == name);
            if here(name) {
                return name.to_owned();
            }
            if brought {
                let layers = self.fonts.entry(name.to_owned()).or_default();
                layers.push(id.to_owned());
                return name.to_owned();
            }
        }
        "system-ui".into()
    }

    // MARK: Pictures and controls

    fn picture(&mut self, layer: &Layer) -> Plan {
        if let Some(text) = &layer.svg {
            return self.svg(layer, text);
        }
        let picture = match &layer.image {
            Some(key) => self.pictures.get(key),
            None => Picture::Missing,
        };
        let path = match picture {
            Picture::File(path) => path,
            Picture::Svg(text) => {
                let (at, [w, h]) = (rect(layer), layer.natural.unwrap_or([0.0; 2]));
                let start = text.find("<svg").unwrap_or(0);
                let size = if w >= 1.0 && h >= 1.0 {
                    (w, h)
                } else {
                    (at.w, at.h)
                };
                // At its own size, in one of the size it is shown at.
                let whole = format!(
                    r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {} {}">{}</svg>"#,
                    at.w,
                    at.h,
                    size.0,
                    size.1,
                    &text[start..]
                );
                return self.svg(layer, &whole);
            }
            Picture::Unsupported => return self.stand_in(layer, "imageKind"),
            Picture::Missing => return self.stand_in(layer, "image"),
        };
        let words = layer.label.as_deref().unwrap_or("image");
        let id = self.id(layer, "image", words, "image");
        let mut node = Node::new(id.clone(), NodeType::Image);
        node.src = Some(path);
        node.a11y = picture_a11y(layer);
        let at = rect(layer);
        let shown = shown_size(layer, &at);
        let shown = shown.or_else(|| {
            let boxed = self.shared.boxed.contains(&layer.number);
            boxed.then_some((at.w, at.h))
        });
        let lines = self.paint(&mut node, layer);
        self.lose_all(layer, &id);
        let Some((w, h)) = shown else {
            if !lines.is_empty() {
                self.lose("imageBorder", Some(&id));
            }
            return self.leaf(node, layer);
        };
        // Another shape than its box: larger and cropped, or smaller inside.
        self.shared.boxed.insert(layer.number);
        let around = self.id(layer, "box", &format!("{id}-box"), "box");
        let mut frame = Node::new(around, NodeType::Frame);
        frame.fill = node.fill.take();
        frame.radius = node.radius.take();
        frame.stroke = node.stroke.take();
        frame.stroke_width = node.stroke_width.take();
        frame.opacity = node.opacity.take();
        let mut kid = self.leaf(node, layer);
        kid.at = Rect {
            x: at.x + (at.w - w) / 2.0,
            y: at.y + (at.h - h) / 2.0,
            w,
            h,
        };
        kid.apart = true;
        let mut kids = vec![kid];
        kids.extend(lines);
        let mut plan = self.frame(frame, at, kids, true, [0.0; 4], None, Links::new());
        plan.apart = is_apart(layer);
        plan
    }

    fn svg(&mut self, layer: &Layer, text: &str) -> Plan {
        let words = layer.label.as_deref().unwrap_or("icon");
        let id = self.id(layer, "drawing", words, "icon");
        let ink = layer.color.as_ref().and_then(|color| {
            let place = Place {
                layer: &id,
                field: "fill",
                variables: variables(&layer.links, "color"),
                dark: layer.in_dark.as_ref().map(|d| InDark {
                    color: d.color.as_deref(),
                    variables: variables(&d.links, "color"),
                }),
            };
            Some(self.linker.color(color, &place)?.0)
        });
        // The same at another width has the same ids.
        let own = self.shared.drawings.get(&layer.number);
        let taken =
            |id: &str| self.shared.taken.contains(id) && own.is_none_or(|own| !own.contains(id));
        let options = svg::ImportOptions {
            id: id.clone(),
            name: None,
            label: layer.label.clone().filter(|_| !layer.hidden),
            ink,
            tokens: self.linker.tokens(),
            taken: &taken,
        };
        let Ok(imported) = svg::import(text, &options) else {
            return self.stand_in(layer, "drawing");
        };
        let mut node = imported.node;
        fn ids(node: &Node, all: &mut BTreeSet<String>) {
            all.insert(node.id.clone());
            node.children.iter().for_each(|c| ids(c, all));
        }
        let mut inside = BTreeSet::new();
        ids(&node, &mut inside);
        self.shared.taken.extend(inside.iter().cloned());
        let known = self.shared.drawings.entry(layer.number).or_default();
        known.extend(inside);
        node.opacity = layer.opacity;
        if !imported.warnings.is_empty() {
            self.lose("drawingDetail", Some(&id));
        }
        self.leaf(node, layer)
    }

    /// A gray box in the place of something that can't be drawn.
    fn stand_in(&mut self, layer: &Layer, why: &str) -> Plan {
        let what = match layer.tag.as_str() {
            "video" => "video",
            "canvas" => "canvas",
            "iframe" | "object" | "embed" => "embedded page",
            _ => "image",
        };
        let words = layer.label.as_deref().unwrap_or(what);
        let id = self.id(layer, "stand-in", words, "image");
        let mut node = Node::new(id.clone(), NodeType::Rect);
        self.paint(&mut node, layer);
        node.fill = Some(ColorValue(PLACEHOLDER.into()));
        node.a11y = picture_a11y(layer);
        self.lose(why, Some(&id));
        self.leaf(node, layer)
    }

    /// A control the browser draws, as a simple shape of its size.
    fn control(&mut self, layer: &Layer) -> Plan {
        let input = layer.input.as_deref().unwrap_or(&layer.tag);
        let words = layer.label.as_deref().unwrap_or(input);
        let id = self.id(layer, "control", words, "control");
        let at = rect(layer);
        let round = input == "radio";
        let mut node = Node::new(id.clone(), NodeType::Frame);
        let accent = layer.accent.as_deref().and_then(css_color);
        let accent = accent.map_or("#0075ff".to_owned(), |(text, _)| text);
        let on = layer.checked || matches!(input, "range" | "progress" | "meter");
        node.fill = Some(ColorValue(if on { accent } else { "#ffffff".into() }));
        node.stroke = Some(ColorValue("#767676".into()));
        node.stroke_width = Some(1.0.into());
        let radius = if round || input == "range" {
            at.h.min(at.w) / 2.0
        } else {
            3.0
        };
        node.radius = Some(radius.into());
        node.a11y = semantics(layer);
        self.lose("control", Some(&id));
        self.leaf(node, layer)
    }

    // MARK: The report

    /// What is known about the page once it is laid out, and what the widths
    /// share, for the next one.
    pub fn finish(self) -> (Made, Shared) {
        let mut lost = self.lost;
        let dark = self.linker.dark.clone();
        for (kind, layers) in [("darkRaw", &dark.raw), ("darkSwapped", &dark.swapped)] {
            if !layers.is_empty() {
                let ids = layers.iter().filter(|l| !l.is_empty()).cloned();
                lost.insert(kind.into(), (layers.len(), ids.collect()));
            }
        }
        let fonts = self.fonts.into_iter().map(|(font, layers)| Lost {
            kind: "webFont".into(),
            text: format!(
                "The web font {font}. Add its file to assets/ if its license lets you, and the text uses it."
            ),
            count: layers.len(),
            layers,
        });
        let lost = lost.into_iter().map(|(kind, (count, layers))| Lost {
            text: sentence(&kind).to_owned(),
            kind,
            count,
            layers,
        });
        let made = Made {
            lost: fonts.chain(lost).collect(),
            counts: self.linker.counts.clone(),
            unclear: self.linker.unclear(),
            dark,
            notes: self.notes,
        };
        let mut shared = self.shared;
        shared.files = self.pictures.files;
        (made, shared)
    }
}

/// What came of one width of a page.
pub(super) struct Made {
    lost: Vec<Lost>,
    counts: BTreeMap<String, (usize, usize)>,
    unclear: Vec<Unclear>,
    pub dark: Seen,
    pub notes: Vec<String>,
}

impl Made {
    /// Adds what a wider one has more of.
    pub fn add(&mut self, wider: Made) {
        for theirs in wider.lost {
            let same = |l: &&mut Lost| l.kind == theirs.kind && l.text == theirs.text;
            let Some(ours) = self.lost.iter_mut().find(same) else {
                self.lost.push(theirs);
                continue;
            };
            if theirs.layers.is_empty() {
                ours.count = ours.count.max(theirs.count);
            }
            for layer in theirs.layers {
                if !ours.layers.contains(&layer) {
                    ours.count += 1;
                    ours.layers.push(layer);
                }
            }
        }
        for theirs in wider.unclear {
            let same = |u: &&mut Unclear| {
                u.field == theirs.field && u.value == theirs.value && u.tokens == theirs.tokens
            };
            let Some(ours) = self.unclear.iter_mut().find(same) else {
                self.unclear.push(theirs);
                continue;
            };
            for layer in theirs.layers {
                if !ours.layers.contains(&layer) {
                    ours.layers.push(layer);
                }
            }
        }
        for (layer, counts) in wider.counts {
            self.counts.entry(layer).or_insert(counts);
        }
        self.dark.add(&wider.dark);
        for note in wider.notes {
            if !self.notes.contains(&note) {
                self.notes.push(note);
            }
        }
    }

    pub fn report(self, screen: &Screen, widths: Vec<Width>) -> Report {
        fn count(nodes: &[Node]) -> usize {
            nodes.iter().map(|n| 1 + count(&n.children)).sum()
        }
        let first = widths.first();
        Report {
            layers: count(&screen.children),
            frames: first.map_or(0, |w| w.frames),
            auto_layout: first.map_or(0, |w| w.auto_layout),
            moved: widths.iter().map(|w| w.moved).sum(),
            linked: self.counts.values().map(|c| c.0).sum(),
            raw: self.counts.values().map(|c| c.1).sum(),
            unclear: self.unclear,
            lost: self.lost,
            widths,
        }
    }
}

/// What to tell a person about a kind of thing that was lost.
fn sentence(kind: &str) -> &'static str {
    match kind {
        "shadow" => "Shadows",
        "textShadow" => "Shadows of text",
        "gradient" => "Gradients",
        "pageBackground" => "The page's background picture or gradient",
        "backgroundImage" => "Background pictures",
        "filter" => "Blurs and other filters",
        "rotation" => "Rotation. The layer has the size of the space it takes",
        "addedText" => "Text that a stylesheet adds",
        "decoration" => "Decoration that a stylesheet adds",
        "bullet" => "Bullets and numbers of lists",
        "letterSpacing" => "Letter spacing",
        "strike" => "Lines through text",
        "wordBackground" => "A background behind some words of a text",
        "mixedType" => "Another font or size for some words of a text",
        "justified" => "Justified text, which is aligned to the start",
        "ellipsis" => "Text cut off with “…”, which is there in full",
        "corners" => "Corners that differ, which all have the largest radius",
        "dashes" => "Dashed and dotted borders, which are solid",
        "imageBorder" => "A border on some sides of a picture",
        "embed" => "Videos, canvases and embedded pages, which are gray boxes",
        "image" => "Pictures that couldn't be read, which are gray boxes",
        "imageKind" => "Pictures of a kind Screens can't show, which are gray boxes",
        "drawing" => "Drawings that couldn't be read, which are gray boxes",
        "drawingDetail" => "Some details of drawings, such as masks or text in them",
        "control" => "The browser's own look of controls, which are simple shapes",
        "menuArrow" => "The arrow of pop-up menus",
        "onlyRead" => "Text that only screen readers get",
        "scrolledAway" => "What is scrolled out of view inside a box",
        "order" => "The reading order of layers in front of others, which now come last",
        "flattened" => "Some boxes, as the page has too many inside each other",
        "darkRaw" => "Colors with no token that are others in dark mode, and stay the same here",
        "darkSwapped" => "Colors that dark mode takes from another token, which stay the same here",
        "cut" => "The rest of the page, as it has too many layers",
        _ => "Something Screens has no name for",
    }
}

/// Letters and digits with `-` between, from the first words of a text.
pub(super) fn slug(words: &str, or: &str) -> String {
    let mut out = String::new();
    let parts = words
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '\'' && c != '’')
        .map(|w| w.replace(['\'', '’'], "").to_ascii_lowercase())
        .filter(|w| !w.is_empty());
    for word in parts.take(5) {
        if !out.is_empty() && out.len() + word.len() > 28 {
            break;
        }
        if !out.is_empty() {
            out.push('-');
        }
        out.extend(word.chars().take(28));
    }
    if out.is_empty() { or.to_owned() } else { out }
}

fn name_span(spans: &mut BTreeMap<String, Span>, span: Span, all: &str, own: bool) -> String {
    if !own && let Some((name, _)) = spans.iter().find(|(_, s)| **s == span) {
        return name.clone();
    }
    let base = match &span.style {
        _ if span.link.is_some() => "link",
        Some(s) if s.font_weight.is_some() => "strong",
        Some(s) if s.font_style.is_some() => "em",
        _ => "part",
    };
    let names = std::iter::once(base.to_owned()).chain((2..).map(|n| format!("{base}-{n}")));
    let free = |n: &String| {
        let written = [format!("<{n}>"), format!("</{n}>")];
        !spans.contains_key(n) && !written.iter().any(|w| all.contains(w))
    };
    let name = names.into_iter().find(free).expect("numbers never run out");
    spans.insert(name.clone(), span);
    name
}

fn picture_a11y(layer: &Layer) -> Option<A11y> {
    if layer.hidden {
        return Some(A11y {
            hidden: Some(true),
            ..Default::default()
        });
    }
    // Without a label it is a problem of the app, which the checks then name.
    Some(A11y {
        role: Some(Role::Image),
        label: layer.label.clone(),
        ..Default::default()
    })
}

/// The role, name and heading level of a box.
fn semantics(layer: &Layer) -> Option<A11y> {
    if layer.hidden {
        return Some(A11y {
            hidden: Some(true),
            ..Default::default()
        });
    }
    let heading = |n: u8| (Some(Role::Heading), Some(n));
    let level = layer.level.map(|l| l.clamp(1.0, 6.0) as u8);
    let named = layer.label.is_some();
    let (role, level) = match layer.role.as_deref() {
        Some("button" | "menuitem") => (Some(Role::Button), None),
        Some("link") => (Some(Role::Link), None),
        Some("heading") => heading(level.unwrap_or(2)),
        Some("img" | "image") => (Some(Role::Image), None),
        Some("textbox" | "searchbox" | "combobox" | "spinbutton") => (Some(Role::TextField), None),
        Some("checkbox" | "menuitemcheckbox") => (Some(Role::Checkbox), None),
        Some("switch") => (Some(Role::Switch), None),
        Some("radio" | "menuitemradio") => (Some(Role::Radio), None),
        Some("slider") => (Some(Role::Slider), None),
        Some("tab") => (Some(Role::Tab), None),
        Some("list") => (Some(Role::List), None),
        Some("listitem") => (Some(Role::ListItem), None),
        Some("navigation") => (Some(Role::Navigation), None),
        Some("banner") => (Some(Role::Header), None),
        Some("main") => (Some(Role::Main), None),
        Some("contentinfo") => (Some(Role::Footer), None),
        Some("presentation" | "none") => (None, None),
        Some(
            "group" | "region" | "dialog" | "form" | "search" | "tablist" | "toolbar"
            | "radiogroup",
        ) if named => (Some(Role::Group), None),
        _ => match (layer.tag.as_str(), layer.input.as_deref()) {
            ("a", _) => (Some(Role::Link), None),
            ("button" | "summary" | "select", _) => (Some(Role::Button), None),
            ("input", Some("submit" | "button" | "reset" | "image" | "color" | "file")) => {
                (Some(Role::Button), None)
            }
            ("input", Some("checkbox")) => (Some(Role::Checkbox), None),
            ("input", Some("radio")) => (Some(Role::Radio), None),
            ("input", Some("range")) => (Some(Role::Slider), None),
            ("input" | "textarea", _) => (Some(Role::TextField), None),
            ("h1", _) => heading(level.unwrap_or(1)),
            ("h2", _) => heading(level.unwrap_or(2)),
            ("h3", _) => heading(level.unwrap_or(3)),
            ("h4", _) => heading(level.unwrap_or(4)),
            ("h5", _) => heading(level.unwrap_or(5)),
            ("h6", _) => heading(level.unwrap_or(6)),
            ("ul" | "ol", _) => (Some(Role::List), None),
            ("li", _) => (Some(Role::ListItem), None),
            ("nav", _) => (Some(Role::Navigation), None),
            ("main", _) => (Some(Role::Main), None),
            ("header", _) => (Some(Role::Header), None),
            ("footer", _) => (Some(Role::Footer), None),
            ("meter" | "progress", _) => (Some(Role::Image), None),
            ("section" | "form" | "fieldset" | "dialog", _) if named => (Some(Role::Group), None),
            _ => (None, None),
        },
    };
    role?;
    Some(A11y {
        role,
        label: layer.label.clone(),
        level,
        ..Default::default()
    })
}

/// How large a picture is drawn, when that isn't the size of its box.
fn shown_size(layer: &Layer, at: &Rect) -> Option<(f64, f64)> {
    let [w, h] = layer.natural?;
    if w < 1.0 || h < 1.0 || at.w < 1.0 || at.h < 1.0 {
        return None;
    }
    let (across, down) = (at.w / w, at.h / h);
    if (across / down - 1.0).abs() < 0.02 {
        return None;
    }
    let scale = match layer.fit.as_deref() {
        Some("cover") => across.max(down),
        Some("contain") => across.min(down),
        Some("none") => 1.0,
        Some("scale-down") => across.min(down).min(1.0),
        _ => return None,
    };
    Some(((w * scale).round(), (h * scale).round()))
}

fn rect(layer: &Layer) -> Rect {
    let [x, y, w, h] = layer.at;
    Rect {
        x,
        y,
        w: w.max(0.0),
        h: h.max(0.0),
    }
}

fn is_apart(layer: &Layer) -> bool {
    matches!(layer.position.as_deref(), Some("absolute" | "fixed"))
}

fn near(a: &Rect, b: &Rect) -> bool {
    let ends = |r: &Rect| [r.x, r.y, r.x + r.w, r.y + r.h];
    let pairs = ends(a).into_iter().zip(ends(b));
    pairs.into_iter().all(|(a, b)| (a - b).abs() <= SAME)
}

fn overlap(a: &Rect, b: &Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

/// Whether a layer, or what is seen of its own layers, is partly outside a box.
fn sticks_out(plan: &Plan, at: &Rect) -> bool {
    let sees_past = plan.node.clip == Some(false);
    !at.contains_rect(&plan.at, SAME) || (sees_past && plan.kids.iter().any(|k| sticks_out(k, at)))
}
