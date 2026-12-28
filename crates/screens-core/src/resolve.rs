//! Turns a screen into absolute geometry with every token, prop and component
//! resolved. Validation, accessibility checks and renderers all work from this.

use crate::breakpoints::{BreakpointError, screen_in_state};
use crate::color::Color;
use crate::component_states;
use crate::diagnostic::Diagnostic;
use crate::model::*;
use crate::modes;
use crate::path::{PathData, Point};
use crate::project::Project;
use crate::slots;
use crate::spans;
use crate::strings::is_right_to_left;
use crate::tokens::{TokenSet, Typography};
use serde::Serialize;
use serde_json::{Map, Value as Json};
use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

/// How deep components can be nested, which also ends one that uses itself.
pub(crate) const MAX_COMPONENT_DEPTH: usize = 16;

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Default)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn contains_point(&self, px: f64, py: f64) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }

    /// Whether this fills a screen of the given size, edge to edge.
    pub fn covers_screen(&self, width: f64, height: f64) -> bool {
        self.contains_point(0.0, 0.0) && self.contains_point(width, height)
    }

    /// Whether `other` is inside this, give or take `slack` on each side.
    pub fn contains_rect(&self, other: &Rect, slack: f64) -> bool {
        other.x >= self.x - slack
            && other.y >= self.y - slack
            && other.x + other.w <= self.x + self.w + slack
            && other.y + other.h <= self.y + self.h + slack
    }

    /// Whether no part of `other` is inside this.
    pub fn is_apart_from(&self, other: &Rect) -> bool {
        other.x >= self.x + self.w
            || other.y >= self.y + self.h
            || other.x + other.w <= self.x
            || other.y + other.h <= self.y
    }

    /// The part of this that is inside `other`, if any.
    pub fn intersect(&self, other: &Rect) -> Option<Rect> {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        let w = (self.x + self.w).min(other.x + other.w) - x;
        let h = (self.y + self.h).min(other.y + other.h) - y;
        (w > 0.0 && h > 0.0).then_some(Rect { x, y, w, h })
    }

    pub fn center(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
}

/// The space an auto layout frame puts around and between its children, in
/// points, and where the gaps are, so a canvas can offer them to drag.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Spacing {
    pub gap: f64,
    /// As the design names the sides: right to left, `left` is on the right.
    pub padding: Insets,
    /// The frame is laid out right to left.
    pub right_to_left: bool,
    /// The gaps between children next to each other, then between lines when
    /// they wrap. Those `space-between` stretches past `gap` are left out, as
    /// `gap` does not set their size.
    pub gaps: Vec<Gap>,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
pub struct Insets {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Gap {
    pub rect: Rect,
    /// It separates layers side by side, so its width is the gap; otherwise
    /// they are above each other and its height is.
    pub horizontal: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedText {
    pub content: String,
    pub font_family: String,
    pub font_size: f64,
    pub font_weight: f64,
    pub font_style: FontStyle,
    /// Multiplier of the font size.
    pub line_height: f64,
    pub color: Color,
    pub align: TextAlign,
    /// Text wraps at the node width when one is set.
    pub wrap: bool,
    /// Lines run and start from the right, so `align: start` is the right.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub right_to_left: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub underline: bool,
    /// The parts with a look of their own, one around others before those.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub spans: Vec<ResolvedSpan>,
}

/// Part of a text with a look of its own, or a link. It has its whole look,
/// what it takes from the text around it included.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedSpan {
    pub name: String,
    pub text: String,
    /// The bytes of the content it is.
    #[serde(skip)]
    pub at: Range<usize>,
    pub font_family: String,
    pub font_size: f64,
    pub font_weight: f64,
    pub font_style: FontStyle,
    pub color: Color,
    pub underline: bool,
    pub link: bool,
    /// Where a link is on the screen, one for each line it is on. Empty when
    /// text is measured without fonts.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rects: Vec<Rect>,
}

/// Some of a text's letters, which all look the same.
#[derive(Clone, Debug, PartialEq)]
pub struct TextRun<'a> {
    pub text: &'a str,
    pub font_family: &'a str,
    pub font_size: f64,
    pub font_weight: f64,
    pub font_style: FontStyle,
    pub color: Color,
    pub underline: bool,
    /// The innermost span it is in.
    pub span: Option<&'a ResolvedSpan>,
}

impl TextRun<'_> {
    /// Whether two runs differ in nothing but color.
    pub fn same_shape(&self, other: &TextRun) -> bool {
        self.font_family == other.font_family
            && self.font_size == other.font_size
            && self.font_weight == other.font_weight
            && self.font_style == other.font_style
            && self.underline == other.underline
    }
}

impl ResolvedText {
    /// The look of the letters in `span`, or of those in none.
    pub fn look<'a>(&'a self, text: &'a str, span: Option<&'a ResolvedSpan>) -> TextRun<'a> {
        match span {
            None => TextRun {
                text,
                font_family: &self.font_family,
                font_size: self.font_size,
                font_weight: self.font_weight,
                font_style: self.font_style,
                color: self.color,
                underline: self.underline,
                span,
            },
            Some(s) => TextRun {
                text,
                font_family: &s.font_family,
                font_size: s.font_size,
                font_weight: s.font_weight,
                font_style: s.font_style,
                color: s.color,
                underline: s.underline,
                span,
            },
        }
    }

    /// The text in pieces that each look the same, in order. None is empty,
    /// so an empty text has none.
    pub fn runs(&self) -> Vec<TextRun<'_>> {
        self.runs_in(0..self.content.len())
    }

    /// [`ResolvedText::runs`] of some of the content's bytes.
    pub fn runs_in(&self, part: Range<usize>) -> Vec<TextRun<'_>> {
        let mut ends = vec![part.start, part.end];
        for s in &self.spans {
            let inside = [s.at.start, s.at.end].into_iter();
            ends.extend(inside.filter(|at| part.contains(at)));
        }
        ends.sort_unstable();
        ends.dedup();
        let pieces = ends.windows(2).map(|w| {
            // A later span is inside an earlier one, or apart from it.
            let mut spans = self.spans.iter().rev();
            let span = spans.find(|s| s.at.start <= w[0] && w[1] <= s.at.end);
            self.look(&self.content[w[0]..w[1]], span)
        });
        pieces.collect()
    }

    /// Some of the content's bytes as a text of their own.
    pub fn slice(&self, part: Range<usize>) -> ResolvedText {
        let spans = self.spans.iter().filter_map(|s| {
            let start = s.at.start.max(part.start);
            let end = s.at.end.min(part.end);
            (start < end).then(|| ResolvedSpan {
                at: start - part.start..end - part.start,
                text: self.content[start..end].to_owned(),
                ..s.clone()
            })
        });
        ResolvedText {
            content: self.content[part.clone()].to_owned(),
            spans: spans.collect(),
            ..self.clone()
        }
    }

    /// The largest font size in it, which decides how tall its lines can be.
    pub fn largest_size(&self) -> f64 {
        let sizes = self.spans.iter().map(|s| s.font_size);
        sizes.fold(self.font_size, f64::max)
    }

    pub fn links(&self) -> impl Iterator<Item = &ResolvedSpan> {
        self.spans.iter().filter(|s| s.link)
    }
}

/// A path where it is drawn: moved and stretched into its layer's box.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedPath {
    /// In screen points. Not in the resolved tree's JSON; the `path` command
    /// gives the anchors of one layer.
    #[serde(skip)]
    pub data: PathData,
    /// The path data as stored.
    pub d: String,
    pub fill_rule: FillRule,
    pub stroke_cap: StrokeCap,
    pub stroke_join: StrokeJoin,
}

/// A line around a layer, outside it.
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
pub struct ResolvedOutline {
    pub color: Color,
    pub width: f64,
    pub offset: f64,
}

/// A frame that an instance on the screen can put layers in.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct ResolvedSlot {
    pub name: String,
    /// How its auto layout places the layers. `None` when it has none, and they
    /// are placed at their own `x` and `y`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub direction: Option<Direction>,
    /// Whether that auto layout flows onto new lines.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub wrap: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedNode {
    /// Unique within the screen; nodes inside instances are `instanceId/nodeId`.
    pub id: String,
    pub kind: NodeType,
    pub name: Option<String>,
    pub rect: Rect,
    pub radius: f64,
    pub fill: Option<Color>,
    pub stroke: Option<(Color, f64)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outline: Option<ResolvedOutline>,
    /// Opacity including all ancestors.
    pub opacity: f32,
    pub clip: bool,
    /// The layer's own `mirror`, to compare; `mirrored` has what comes of it.
    #[serde(skip)]
    pub mirror: Option<bool>,
    /// Turned around in right-to-left languages, by its own `mirror` or that
    /// of a layer around it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub mirrored: bool,
    /// It is turned around here: `mirrored`, in a right-to-left language. Its
    /// drawing is flipped, and what auto layout doesn't place in it has `x`
    /// from the right edge.
    #[serde(skip)]
    pub flipped: bool,
    /// An auto layout frame whose children flow onto new lines.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub layout_wrap: bool,
    /// Set for auto layout frames. Not in the resolved tree's JSON, which
    /// agents read whole; the `spacing` command gives it for one frame.
    #[serde(skip)]
    pub spacing: Option<Spacing>,
    pub text: Option<ResolvedText>,
    pub src: Option<String>,
    /// How the image plays, if it moves and says so.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub playback: Option<Playback>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<ResolvedPath>,
    pub a11y: A11y,
    /// The language of the layer's label, or else its text, when that is not
    /// the screen's `locale`: text with no translation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
    /// Component id when this node is the root of an instance.
    pub component: Option<String>,
    /// The states this instance shows, in the order they apply.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<String>,
    /// What a screen reader announces as those states appear.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub announce: Option<String>,
    /// The slot this frame is, when an instance on the screen can fill it. The
    /// instance is the first part of `id`. Layers in it whose ids are in the
    /// instance too are the component's default content.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slot: Option<ResolvedSlot>,
    /// The token modes set here, by collection, which what is inside inherits.
    #[serde(skip_serializing_if = "Modes::is_empty")]
    pub modes: Modes,
    pub children: Vec<ResolvedNode>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedScreen {
    pub id: String,
    pub name: String,
    pub file: String,
    /// The breakpoint shown, or `None` for the base design.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub breakpoint: Option<String>,
    /// The state shown, or `None` for the normal design.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    /// The language shown, when one was asked for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locale: Option<String>,
    /// Laid out right to left, as the language shown is written.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub right_to_left: bool,
    /// The mode of every token collection, for layers that do not set one.
    #[serde(skip_serializing_if = "Modes::is_empty")]
    pub modes: Modes,
    /// The modes the screen sets itself, which `modes` includes.
    #[serde(skip_serializing_if = "Modes::is_empty")]
    pub own_modes: Modes,
    /// How much larger than designed all text is: 2 at 200%.
    #[serde(skip_serializing_if = "is_designed_size")]
    pub text_scale: f64,
    pub width: f64,
    pub height: f64,
    pub background: Color,
    pub children: Vec<ResolvedNode>,
}

fn is_designed_size(scale: &f64) -> bool {
    *scale == 1.0
}

/// Checks how much larger to show text, such as 2 for 200%, and rounds it to a
/// whole percent, which is what file names say.
pub fn text_scale(asked: f64) -> Result<f64, String> {
    if (0.5..=4.0).contains(&asked) {
        Ok((asked * 100.0).round() / 100.0)
    } else {
        Err(format!(
            "the text scale must be from 0.5 to 4, such as 2 for text at 200%, not {asked}"
        ))
    }
}

/// The frame a layer is placed in, and what the layer takes from it.
#[derive(Clone, Copy)]
struct Around {
    rect: Rect,
    opacity: f32,
    mirrored: bool,
    flipped: bool,
}

impl Around {
    /// Around the top level layers of a screen.
    const SCREEN: Around = Around {
        rect: Rect {
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
        },
        opacity: 1.0,
        mirrored: false,
        flipped: false,
    };
}

/// Where a box goes in a frame that is at `frame`, from its own `x` and `y`:
/// in a flipped one, `x` is the distance between their right edges.
fn place_in(frame: Rect, flipped: bool, x: f64, y: f64, w: f64, h: f64) -> Rect {
    let x = if flipped { frame.w - x - w } else { x };
    Rect {
        x: frame.x + x,
        y: frame.y + y,
        w,
        h,
    }
}

/// The other way round: the `x` and `y` of a box that is at `rect`.
pub(crate) fn place_from(frame: Rect, flipped: bool, rect: Rect) -> (f64, f64) {
    let x = if flipped {
        frame.x + frame.w - rect.x - rect.w
    } else {
        rect.x - frame.x
    };
    (x, rect.y - frame.y)
}

impl ResolvedNode {
    /// The `x` and `y` that put a layer drawn at `rect` where it is, when it
    /// is in this frame and no auto layout places it.
    pub fn place_of(&self, rect: Rect) -> (f64, f64) {
        place_from(self.rect, self.flipped, rect)
    }

    /// Whether the layer paints at a point: anywhere in its box, or for a path
    /// inside its fill or on its stroke.
    pub fn paints_at(&self, x: f64, y: f64) -> bool {
        match &self.path {
            None => self.rect.contains_point(x, y),
            Some(path) => {
                let p = Point::new(x, y);
                let stroke = self.stroke.map_or(0.0, |(_, w)| w / 2.0);
                (self.fill.is_some() && path.data.contains(p, path.fill_rule))
                    || (stroke > 0.0 && path.data.distance(p) <= stroke)
            }
        }
    }
}

impl ResolvedScreen {
    /// Every node in paint order (parents before children, earlier siblings first).
    pub fn walk(&self) -> Vec<(&ResolvedNode, usize)> {
        fn go<'a>(n: &'a ResolvedNode, depth: usize, out: &mut Vec<(&'a ResolvedNode, usize)>) {
            out.push((n, depth));
            for c in &n.children {
                go(c, depth + 1, out);
            }
        }
        let mut out = Vec::new();
        for n in &self.children {
            go(n, 0, &mut out);
        }
        out
    }
}

pub const DEFAULT_FONT_FAMILY: &str = "Inter";
pub const DEFAULT_FONT_SIZE: f64 = 16.0;

/// Measures text for layout. Renderers provide a real one so layout and pixels
/// agree; [`EstimateMeasurer`] is a font-free fallback for tools and tests.
pub trait TextMeasurer {
    /// Size of `text` laid out with no width limit, or wrapped at `max_width`.
    fn measure(&self, text: &ResolvedText, max_width: Option<f64>) -> (f64, f64);

    /// Whether text in this font family is measured in it, and not in another
    /// one standing in for it. One that uses no fonts can't tell, and says yes.
    fn has_font(&self, _family: &str) -> bool {
        true
    }

    /// Where `text` ends up when it is drawn in a box `width` wide, to check
    /// that it fits. `ink` asks for [`TextFit::ink`] too, which takes longer and
    /// few texts need. `None` from one that only guesses at widths: whether text
    /// fits can come down to a point, so a guess would be wrong too often.
    fn fit(&self, _text: &ResolvedText, _width: f64, _ink: bool) -> Option<TextFit> {
        None
    }

    /// Where some of the content's bytes are when it is drawn in a box `width`
    /// wide, from the box's top left corner: one for each line they are on.
    /// Empty from one that only guesses at widths.
    fn places(&self, _text: &ResolvedText, _width: f64, _part: Range<usize>) -> Vec<Rect> {
        Vec::new()
    }

    /// The frame an image file that moves is shown as where nothing moves, as
    /// a PNG file for a layer of `size` points. `None` from one that can't play
    /// it.
    fn still(&self, _file: &Path, _at: Option<f64>, _size: (f64, f64)) -> Option<Vec<u8>> {
        None
    }
}

/// Text as it is drawn in its box, for checking that it fits.
#[derive(Clone, Debug, PartialEq)]
pub struct TextFit {
    /// The width of the longest line and the height of all lines.
    pub width: f64,
    pub height: f64,
    /// What the letters cover, from the box's top left corner, if asked for.
    /// `None` too when there is nothing to see.
    pub ink: Option<Rect>,
    pub broken: Option<BrokenWord>,
}

/// A word that did not fit on a line of its own.
#[derive(Clone, Debug, PartialEq)]
pub struct BrokenWord {
    /// The first one in the text.
    pub word: String,
    /// How many line ends are inside words, in the whole text.
    pub breaks: usize,
}

/// Approximates glyphs as 0.55em wide. Deterministic, needs no fonts.
pub struct EstimateMeasurer;

impl TextMeasurer for EstimateMeasurer {
    fn measure(&self, t: &ResolvedText, max_width: Option<f64>) -> (f64, f64) {
        let mut lines = 0.0;
        let mut widest: f64 = 0.0;
        let mut start = 0;
        for line in t.content.split('\n') {
            let runs = t.runs_in(start..start + line.len());
            start += line.len() + 1;
            let wide = |r: &TextRun| r.text.chars().count() as f64 * (r.font_size * 0.55);
            let w: f64 = runs.iter().map(wide).sum();
            match max_width {
                Some(m) if m > 0.0 && w > m => {
                    lines += (w / m).ceil();
                    widest = widest.max(m);
                }
                _ => {
                    lines += 1.0;
                    widest = widest.max(w);
                }
            }
        }
        (widest, lines * t.largest_size() * t.line_height)
    }
}

/// How a node is sized along one axis.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Dim {
    Fixed(f64),
    Hug,
    Fill,
}

struct Ctx<'a> {
    project: &'a Project,
    measurer: &'a dyn TextMeasurer,
    /// The language to show, or `None` for the source.
    locale: Option<&'a str>,
    /// That language is written right to left.
    rtl: bool,
    /// What every font size is multiplied by.
    text_scale: f64,
    file: String,
    diags: Vec<Diagnostic>,
    /// The tokens in the screen's modes.
    tokens: Arc<TokenSet>,
    /// The tokens for layers that are in other modes than the screen, by id.
    /// Empty for most screens.
    other_tokens: HashMap<String, Arc<TokenSet>>,
    /// The frames that are slots of the screen's own instances, by id.
    slots: HashMap<String, String>,
    /// The states of each instance that shows some, and what they announce.
    states: HashMap<String, (Vec<String>, Option<String>)>,
    /// Above zero while measuring, so repeated passes do not repeat diagnostics.
    quiet: u32,
    /// The paint being resolved is a path's.
    in_path: bool,
    /// What [`intrinsic`] said, as a layer is asked for its size again for each
    /// frame around it. By the layer's address, which stays the same while the
    /// screen is laid out, and the widths as bits.
    sizes: HashMap<Asked, (f64, f64)>,
}

/// A layer, and the `avail_w` and `force_w` that [`intrinsic`] was given.
type Asked = (*const Node, Option<u64>, Option<u64>);

impl Ctx<'_> {
    /// The tokens in the modes of a layer.
    fn tokens(&self, node: &str) -> &TokenSet {
        if self.other_tokens.is_empty() {
            return &self.tokens;
        }
        self.other_tokens.get(node).unwrap_or(&self.tokens)
    }

    /// The modes inside a layer that sets some: its own over its parent's.
    fn enter(&mut self, node: &Node, parent: &Modes) -> Option<Modes> {
        if node.modes.is_empty() {
            return None;
        }
        for (collection, mode) in &node.modes {
            if let Some((code, message)) = self.project.modes.problem(collection, mode) {
                self.push(Diagnostic::error(code, message), &node.id);
            }
        }
        let mut modes = parent.clone();
        modes::apply(&self.project.modes, &mut modes, &node.modes);
        Some(modes)
    }

    /// Notes which tokens a layer uses, when they are not the screen's.
    fn use_modes(&mut self, node: &str, modes: &Modes, screen: &Modes) {
        if modes != screen {
            let tokens = self.project.tokens_in(modes);
            self.other_tokens.insert(node.to_owned(), tokens);
        }
    }

    fn push(&mut self, d: Diagnostic, node: &str) {
        if self.quiet == 0 {
            self.diags.push(d.in_file(&self.file).at_node(node));
        }
    }

    /// A field's text with its references to strings replaced.
    fn string(&mut self, text: &str, node: &str, field: &str) -> String {
        let filled = self.project.strings.fill(text, self.locale);
        for id in filled.unknown {
            let message = match self.project.strings.source() {
                Some(file) => format!("`{field}`: {} has no string `{id}`", file.path),
                None => format!(
                    "`{field}`: there is no string `{id}`, as the project has no string files"
                ),
            };
            self.push(Diagnostic::error("unknown-string", message), node);
        }
        filled.text.into_owned()
    }

    fn raw_value(&mut self, node: &str, field: &str, shown: &str) {
        if self.project.manifest.rules.strict_tokens {
            let message = format!("`{field}` uses raw value {shown}; use a design token");
            let d = match Area::of(&self.file) {
                Some(Area::Exploration) => Diagnostic::warning(
                    "raw-value",
                    format!("{message} before this becomes a production screen"),
                ),
                _ => Diagnostic::error("raw-value", message),
            };
            self.push(d, node);
        }
    }

    /// Warns when a token's scopes leave out the field it is used in.
    fn check_scope(&mut self, node: &str, field: &str, path: &str) {
        let Some(token) = self.tokens(node).get(path) else {
            return;
        };
        if token.fits(field) || (self.in_path && token.fits("style.color")) {
            return;
        }
        let scope = crate::tokens::field_scope(field).map_or("", |s| s.name);
        let allowed = match token.scopes.as_deref().unwrap_or_default() {
            [] => "no field".to_owned(),
            list => list.join(", "),
        };
        let d = Diagnostic::warning(
            "token-scope",
            format!("`{field}` uses `{path}`, which is scoped to {allowed}, not {scope}"),
        );
        self.push(d, node);
    }

    /// An image's file and the accessible name its token gives it. A token that
    /// can't be read gives an empty path, which draws as a missing image.
    fn image(&mut self, src: &str, node: &str) -> (String, Option<String>) {
        let Some(path) = token_ref(src) else {
            return (src.to_owned(), None);
        };
        self.check_scope(node, "src", path);
        self.tokens(node).image(path).unwrap_or_else(|e| {
            self.push(Diagnostic::error("token", format!("`src`: {e}")), node);
            (String::new(), None)
        })
    }

    fn color(&mut self, v: &ColorValue, node: &str, field: &str) -> Color {
        if let Some(path) = token_ref(&v.0) {
            self.check_scope(node, field, path);
            match self.tokens(node).color(path) {
                Ok(c) => c,
                Err(e) => {
                    self.push(Diagnostic::error("token", format!("`{field}`: {e}")), node);
                    Color::MISSING
                }
            }
        } else if let Some(c) = Color::parse(&v.0) {
            self.raw_value(node, field, &v.0);
            c
        } else {
            self.push(
                Diagnostic::error(
                    "bad-value",
                    format!(
                        "`{field}` must be a CSS color (hex, oklch(), color(display-p3 …)…) or a {{token}}, found `{}`",
                        v.0
                    ),
                ),
                node,
            );
            Color::MISSING
        }
    }

    /// `tokened` fields should use tokens and are flagged under `strictTokens`.
    fn num(&mut self, v: &NumValue, node: &str, field: &str, tokened: bool) -> f64 {
        match v {
            NumValue::Num(n) => {
                if tokened {
                    self.raw_value(node, field, &n.to_string());
                }
                *n
            }
            NumValue::Ref(s) => match token_ref(s) {
                Some(path) => {
                    self.check_scope(node, field, path);
                    let r = if field.ends_with("fontWeight") || field.ends_with("lineHeight") {
                        self.tokens(node).number(path)
                    } else {
                        self.tokens(node).dimension(path)
                    };
                    r.unwrap_or_else(|e| {
                        self.push(Diagnostic::error("token", format!("`{field}`: {e}")), node);
                        0.0
                    })
                }
                None => {
                    self.push(
                        Diagnostic::error(
                            "bad-value",
                            format!("`{field}` must be a number or a {{token}}, found `{s}`"),
                        ),
                        node,
                    );
                    0.0
                }
            },
        }
    }

    /// The parts of a typography token, for a field that takes only those.
    fn typography(&mut self, v: &Option<String>, node: &str, field: &str) -> Option<Typography> {
        let v = v.as_deref()?;
        let Some(path) = token_ref(v) else {
            let message = format!("`{field}` must be a {{token}}");
            self.push(Diagnostic::error("bad-value", message), node);
            return None;
        };
        match self.tokens(node).typography(path) {
            Ok(t) => Some(t),
            Err(e) => {
                self.push(Diagnostic::error("token", format!("`{field}`: {e}")), node);
                None
            }
        }
    }

    fn opt_num(
        &mut self,
        v: &Option<NumValue>,
        node: &str,
        field: &str,
        tokened: bool,
    ) -> Option<f64> {
        v.as_ref().map(|v| self.num(v, node, field, tokened))
    }

    /// Width or height, accepting the `hug` and `fill` keywords.
    fn dim(&mut self, v: &Option<NumValue>, n: &Node, field: &str) -> Dim {
        match v {
            Some(NumValue::Ref(s)) if s == HUG => Dim::Hug,
            Some(NumValue::Ref(s)) if s == FILL => Dim::Fill,
            Some(v) => Dim::Fixed(self.num(v, &n.id, field, false)),
            // Text and frames size to their content unless told otherwise.
            // A path without a size has that of its path data.
            None if matches!(n.kind, NodeType::Text | NodeType::Frame | NodeType::Path) => Dim::Hug,
            None => Dim::Fixed(0.0),
        }
    }

    fn padding(&mut self, n: &Node, layout: &Layout) -> [f64; 4] {
        match &layout.padding {
            None => [0.0; 4],
            Some(Padding::All(v)) => [self.num(v, &n.id, "layout.padding", true); 4],
            Some(Padding::Sides(s)) => {
                let mut side = |v: &Option<NumValue>, name: &str| {
                    self.opt_num(v, &n.id, &format!("layout.padding.{name}"), true)
                        .unwrap_or(0.0)
                };
                [
                    side(&s.top, "top"),
                    side(&s.right, "right"),
                    side(&s.bottom, "bottom"),
                    side(&s.left, "left"),
                ]
            }
        }
    }

    fn gap(&mut self, n: &Node, layout: &Layout) -> f64 {
        self.opt_num(&layout.gap, &n.id, "layout.gap", true)
            .unwrap_or(0.0)
    }
}

/// Resolves one screen with estimated text metrics. Use
/// [`resolve_screen_with`] and a renderer's measurer when layout must match pixels.
pub fn resolve_screen(
    project: &Project,
    screen_id: &str,
) -> Option<(ResolvedScreen, Vec<Diagnostic>)> {
    resolve_screen_with(project, screen_id, &EstimateMeasurer)
}

/// Resolves one screen's base design. Problems are reported as diagnostics
/// and replaced with visible fallbacks (magenta, zero) so the screen can still
/// be drawn.
pub fn resolve_screen_with(
    project: &Project,
    screen_id: &str,
    measurer: &dyn TextMeasurer,
) -> Option<(ResolvedScreen, Vec<Diagnostic>)> {
    resolve_screen_at(project, screen_id, None, measurer).ok()
}

/// Resolves a screen at one of its breakpoints, or its base design for `None`.
pub fn resolve_screen_at(
    project: &Project,
    screen_id: &str,
    breakpoint: Option<&str>,
    measurer: &dyn TextMeasurer,
) -> Result<(ResolvedScreen, Vec<Diagnostic>), BreakpointError> {
    resolve_screen_in(project, screen_id, breakpoint, &Modes::new(), measurer)
}

/// Like [`resolve_screen_at`], previewing other token modes. `preview` takes
/// the place of the modes the screen uses; frames and components that set a
/// mode themselves keep it. Collections and modes the design system does not
/// have are ignored: check them with [`modes::ModeSystem::named`] first.
pub fn resolve_screen_in(
    project: &Project,
    screen_id: &str,
    breakpoint: Option<&str>,
    preview: &Modes,
    measurer: &dyn TextMeasurer,
) -> Result<(ResolvedScreen, Vec<Diagnostic>), BreakpointError> {
    resolve_screen_locale(project, screen_id, breakpoint, preview, None, measurer)
}

/// Like [`resolve_screen_in`], in another language, or the source language for
/// `None`. Check it with [`crate::strings::Strings::locale`] first: one the
/// project does not have shows the source text.
pub fn resolve_screen_locale(
    project: &Project,
    screen_id: &str,
    breakpoint: Option<&str>,
    preview: &Modes,
    locale: Option<&str>,
    measurer: &dyn TextMeasurer,
) -> Result<(ResolvedScreen, Vec<Diagnostic>), BreakpointError> {
    resolve_screen_scaled(
        project, screen_id, breakpoint, preview, locale, 1.0, measurer,
    )
}

/// Like [`resolve_screen_locale`], with all text `scale` times its size: see
/// [`View::text_scale`].
pub fn resolve_screen_scaled(
    project: &Project,
    screen_id: &str,
    breakpoint: Option<&str>,
    preview: &Modes,
    locale: Option<&str>,
    scale: f64,
    measurer: &dyn TextMeasurer,
) -> Result<(ResolvedScreen, Vec<Diagnostic>), BreakpointError> {
    let view = View {
        breakpoint,
        modes: preview.clone(),
        locale,
        text_scale: scale,
        ..View::default()
    };
    resolve_view(project, screen_id, &view, measurer)
}

/// How to show a screen. The default is its normal design in its own modes.
#[derive(Clone, Debug)]
pub struct View<'a> {
    /// One of the screen's breakpoints, or its base design.
    pub breakpoint: Option<&'a str>,
    /// One of the screen's designed states, or its normal design. It goes on
    /// top of the breakpoint.
    pub state: Option<&'a str>,
    /// Token modes to preview: see [`resolve_screen_in`].
    pub modes: Modes,
    /// A language, or the source language: see [`resolve_screen_locale`].
    pub locale: Option<&'a str>,
    /// How many times its size all text is, as for someone who set their
    /// device to larger text. Check it with [`text_scale`] first. Only font
    /// sizes change, and line heights with them, as those are multiples of the
    /// font size. Layers that hug or fill make room, and everything with a
    /// size of its own keeps it, the screen included.
    pub text_scale: f64,
}

impl Default for View<'_> {
    fn default() -> Self {
        View {
            breakpoint: None,
            state: None,
            modes: Modes::new(),
            locale: None,
            text_scale: 1.0,
        }
    }
}

/// Resolves a screen as `view` says.
pub fn resolve_view(
    project: &Project,
    screen_id: &str,
    view: &View,
    measurer: &dyn TextMeasurer,
) -> Result<(ResolvedScreen, Vec<Diagnostic>), BreakpointError> {
    let View {
        breakpoint,
        state,
        locale,
        text_scale: scale,
        ..
    } = *view;
    let (at, bp_diags) = screen_in_state(project, screen_id, breakpoint, state)?;
    let loaded = &project.screens[screen_id];
    let screen = &at.screen;
    let mut screen_modes = modes::screen_modes(project, screen, at.breakpoint.as_ref());
    modes::apply(&project.modes, &mut screen_modes, &view.modes);
    let mut ctx = Ctx {
        tokens: project.tokens_in(&screen_modes),
        other_tokens: HashMap::new(),
        slots: HashMap::new(),
        states: HashMap::new(),
        project,
        measurer,
        locale,
        rtl: is_right_to_left(locale.unwrap_or(&project.strings.source_locale)),
        text_scale: scale,
        file: loaded.path.clone(),
        diags: Vec::new(),
        quiet: 0,
        in_path: false,
        sizes: HashMap::new(),
    };
    let background = screen
        .fill
        .as_ref()
        .map(|f| ctx.color(f, &screen.id, "fill"))
        .unwrap_or(Color::WHITE);
    let expanded: Vec<Node> = screen
        .children
        .iter()
        .filter_map(|n| expand_tree(&mut ctx, n, 0, &screen_modes, &screen_modes))
        .collect();
    let children = expanded
        .iter()
        .map(|n| resolve_node(&mut ctx, n, Around::SCREEN, None))
        .collect();
    let resolved = ResolvedScreen {
        id: screen.id.clone(),
        name: screen.name.clone(),
        file: loaded.path.clone(),
        breakpoint: breakpoint.map(str::to_owned),
        state: at.state.clone(),
        locale: locale.map(str::to_owned),
        right_to_left: ctx.rtl,
        modes: screen_modes,
        own_modes: screen.modes.clone(),
        text_scale: scale,
        width: screen.width,
        height: screen.height,
        background,
        children,
    };
    let mut diags = bp_diags;
    diags.extend(ctx.diags);
    if let Some(name) = breakpoint {
        for d in &mut diags {
            d.breakpoint.get_or_insert_with(|| name.to_owned());
        }
    }
    if at.state.is_some() {
        diags.iter_mut().for_each(|d| d.state.clone_from(&at.state));
    }
    Ok((resolved, diags))
}

/// Replaces every instance with its component's nodes and drops nodes with
/// `visible: false`. Instances that cannot be expanded stay as instances and
/// are drawn as placeholders. `modes` are the parent's, and `screen` the
/// screen's, which need no noting down.
fn expand_tree(
    ctx: &mut Ctx,
    node: &Node,
    depth: usize,
    modes: &Modes,
    screen: &Modes,
) -> Option<Node> {
    if node.visible == Some(false) {
        return None;
    }
    if node.kind == NodeType::Instance {
        return match expand_instance(ctx, node, &node.id, depth) {
            Some(n) if n.visible == Some(false) => None,
            Some(mut n) => {
                let own = ctx.enter(&n, modes);
                let modes = own.as_ref().unwrap_or(modes);
                ctx.use_modes(&n.id, modes, screen);
                n.component = node.component.clone();
                n.children = n
                    .children
                    .iter()
                    .filter_map(|c| expand_tree(ctx, c, depth + 1, modes, screen))
                    .collect();
                Some(n)
            }
            None => {
                let own = ctx.enter(node, modes);
                ctx.use_modes(&node.id, own.as_ref().unwrap_or(modes), screen);
                Some(node.clone())
            }
        };
    }
    // Other layers can't set modes, which validation reports.
    let own = match node.kind {
        NodeType::Frame => ctx.enter(node, modes),
        _ => None,
    };
    let modes = own.as_ref().unwrap_or(modes);
    ctx.use_modes(&node.id, modes, screen);
    let mut n = node.clone();
    n.children = node
        .children
        .iter()
        .filter_map(|c| expand_tree(ctx, c, depth, modes, screen))
        .collect();
    Some(n)
}

/// The size a node wants. `avail_w` limits hugging text and fill widths;
/// `force_w` fixes the width (a parent layout decided it).
fn intrinsic(ctx: &mut Ctx, n: &Node, avail_w: Option<f64>, force_w: Option<f64>) -> (f64, f64) {
    let asked: Asked = (
        std::ptr::from_ref(n),
        avail_w.map(f64::to_bits),
        force_w.map(f64::to_bits),
    );
    if let Some(size) = ctx.sizes.get(&asked) {
        return *size;
    }
    ctx.quiet += 1;
    let size = intrinsic_inner(ctx, n, avail_w, force_w);
    ctx.quiet -= 1;
    ctx.sizes.insert(asked, size);
    size
}

fn intrinsic_inner(
    ctx: &mut Ctx,
    n: &Node,
    avail_w: Option<f64>,
    force_w: Option<f64>,
) -> (f64, f64) {
    let wd = match force_w {
        Some(w) => Dim::Fixed(w),
        None => ctx.dim(&n.width, n, "width"),
    };
    let hd = ctx.dim(&n.height, n, "height");
    match n.kind {
        NodeType::Text => {
            let t = resolve_text(ctx, n, &n.id);
            let w = match wd {
                Dim::Fixed(v) => v,
                Dim::Hug => {
                    let natural = ctx.measurer.measure(&t, None).0;
                    avail_w.map_or(natural, |a| natural.min(a))
                }
                Dim::Fill => avail_w.unwrap_or_else(|| ctx.measurer.measure(&t, None).0),
            };
            let h = match hd {
                Dim::Fixed(v) => v,
                _ => ctx.measurer.measure(&t, Some(w)).1,
            };
            (w, h)
        }
        NodeType::Path => {
            let natural = path_data(n).and_then(|p| p.bounds()).unwrap_or_default();
            let w = match wd {
                Dim::Fixed(v) => v,
                Dim::Hug => natural.w,
                Dim::Fill => avail_w.unwrap_or(natural.w),
            };
            let h = match hd {
                Dim::Fixed(v) => v,
                _ => natural.h,
            };
            (w, h)
        }
        NodeType::Frame if n.layout.is_some() => {
            let layout = n.layout.clone().unwrap();
            let [pt, pr, pb, pl] = ctx.padding(n, &layout);
            let gap = ctx.gap(n, &layout);
            let row = layout.direction == Direction::Row;
            let flow: Vec<&Node> = n
                .children
                .iter()
                .filter(|c| c.absolute != Some(true))
                .collect();
            let gaps = |count: usize| gap * count.saturating_sub(1) as f64;
            // Lines side by side, each as wide as its widest child.
            let across =
                |lines: &[Line]| lines.iter().map(|l| l.cross).sum::<f64>() + gaps(lines.len());
            let w = match (wd, avail_w, hd) {
                (Dim::Fixed(v), ..) | (Dim::Fill, Some(v), _) => v,
                (_, _, Dim::Fixed(h)) if !row && wraps(&layout) => {
                    // Columns next to each other, as many as the height needs.
                    let inner_avail = avail_w.map_or(f64::INFINITY, |a| a - pl - pr);
                    let inner_h = (h - pt - pb).max(0.0);
                    let lines = size_children(ctx, n, &layout, inner_avail, Some(inner_h));
                    across(&lines) + pl + pr
                }
                _ => {
                    // Hugging: the content's natural width.
                    let inner_avail = avail_w.map(|a| a - pl - pr);
                    let widths = flow
                        .iter()
                        .map(|c| intrinsic(ctx, c, if row { None } else { inner_avail }, None).0);
                    let content = if row {
                        let one_line = widths.sum::<f64>() + gaps(flow.len());
                        match inner_avail {
                            // No wider than there is room for, then wrap.
                            Some(a) if wraps(&layout) => one_line.min(a.max(0.0)),
                            _ => one_line,
                        }
                    } else {
                        widths.fold(0.0, f64::max)
                    };
                    content + pl + pr
                }
            };
            let h = match hd {
                Dim::Fixed(v) => v,
                _ => {
                    // Heights depend on the widths the layout hands out, so
                    // size the children the way placing them will.
                    let lines = size_children(ctx, n, &layout, (w - pl - pr).max(0.0), None);
                    let content = if row {
                        across(&lines)
                    } else {
                        // With no height to run out of, a column is one line.
                        let items = lines.iter().flat_map(|l| &l.items);
                        items.map(|i| i.main).sum::<f64>() + gaps(flow.len())
                    };
                    content + pt + pb
                }
            };
            (w, h)
        }
        _ => {
            // Without auto layout, content size is the bounding box of the children.
            let needs_bounds = !matches!(wd, Dim::Fixed(_)) || !matches!(hd, Dim::Fixed(_));
            let (mut bw, mut bh): (f64, f64) = (0.0, 0.0);
            if needs_bounds {
                for c in &n.children {
                    let x = ctx.opt_num(&c.x, &c.id, "x", false).unwrap_or(0.0);
                    let y = ctx.opt_num(&c.y, &c.id, "y", false).unwrap_or(0.0);
                    let (cw, ch) = intrinsic(ctx, c, None, None);
                    bw = bw.max(x + cw);
                    bh = bh.max(y + ch);
                }
            }
            let w = match wd {
                Dim::Fixed(v) => v,
                Dim::Fill => avail_w.unwrap_or(bw),
                Dim::Hug => bw,
            };
            let h = match hd {
                Dim::Fixed(v) => v,
                _ => bh,
            };
            (w, h)
        }
    }
}

/// A path node's shape as stored. Validation reports data that can't be read.
fn path_data(n: &Node) -> Option<PathData> {
    PathData::parse(n.d.as_deref()?).ok()
}

/// A flow child of a layout frame, sized along the layout's main and cross axes.
struct Item {
    index: usize,
    main: f64,
    cross: f64,
    /// Takes a share of the free space on the main axis.
    fill: bool,
    /// Takes the whole cross size of its line.
    stretch: bool,
}

/// Children next to each other on the main axis. A layout that does not wrap
/// has one line.
struct Line {
    items: Vec<Item>,
    /// The cross size of its largest child.
    cross: f64,
}

/// Layout sums can be off in the last bits. A child that misses the end of
/// the line by less than this still fits, so a frame that hugs its children
/// never wraps them.
const WRAP_SLACK: f64 = 0.01;

fn wraps(layout: &Layout) -> bool {
    layout.wrap == Some(true)
}

/// Sizes a layout frame's flow children for a content box `inner_w` wide and
/// `inner_h` tall, on the lines they go on. `inner_h` is `None` while the
/// frame's height hugs its content: fill and stretch children then take their
/// own height. Measuring and placing both use this, so a frame is always as
/// big as what it holds.
fn size_children(
    ctx: &mut Ctx,
    n: &Node,
    layout: &Layout,
    inner_w: f64,
    inner_h: Option<f64>,
) -> Vec<Line> {
    let gap = ctx.gap(n, layout);
    let row = layout.direction == Direction::Row;
    let align = layout.align.unwrap_or_default();
    let inner_main = if row { Some(inner_w) } else { inner_h };
    // The length children wrap at, if they do.
    let wrap_at = inner_main.filter(|_| wraps(layout));
    let mut items = Vec::new();
    ctx.quiet += 1;
    for (index, c) in n.children.iter().enumerate() {
        if c.absolute == Some(true) {
            continue;
        }
        let wd = ctx.dim(&c.width, c, "width");
        let hd = ctx.dim(&c.height, c, "height");
        let (main_dim, cross_dim) = if row { (wd, hd) } else { (hd, wd) };
        let stretch = cross_dim == Dim::Fill
            || (align == Align::Stretch && !matches!(cross_dim, Dim::Fixed(_)));
        // The child's own width when it hugs or fills a wrapping layout: its
        // content's, but no wider than the frame.
        let own_width = |ctx: &mut Ctx| match wd {
            Dim::Fill => intrinsic(ctx, c, None, None).0.min(inner_w),
            _ => intrinsic(ctx, c, Some(inner_w), None).0,
        };
        let fill = main_dim == Dim::Fill && inner_main.is_some();
        let (main, cross) = if row {
            // Main axis is width; height may depend on it, so it is settled below.
            let main = match main_dim {
                Dim::Fixed(v) => v,
                _ if wrap_at.is_some() => own_width(ctx),
                Dim::Hug => intrinsic(ctx, c, None, None).0,
                Dim::Fill => f64::NAN,
            };
            let cross = match inner_h {
                Some(h) if stretch && wrap_at.is_none() => h,
                _ => f64::NAN,
            };
            (main, cross)
        } else {
            let cross = match cross_dim {
                Dim::Fixed(v) => v,
                _ if wrap_at.is_some() => own_width(ctx),
                _ if stretch => inner_w,
                _ => intrinsic(ctx, c, Some(inner_w), None).0,
            };
            let main = match main_dim {
                Dim::Fixed(v) => v,
                _ if fill && wrap_at.is_none() => f64::NAN,
                // Hugging, or filling a column that hugs or wraps: its own height.
                _ => intrinsic(ctx, c, Some(inner_w), Some(cross)).1,
            };
            (main, cross)
        };
        items.push(Item {
            index,
            main,
            cross,
            fill,
            stretch,
        });
    }

    let mut lines: Vec<Vec<Item>> = vec![Vec::new()];
    let mut used = 0.0;
    for item in items {
        let line = lines.last_mut().expect("there is always a line");
        if let Some(end) = wrap_at
            && !line.is_empty()
            && used + gap + item.main > end + WRAP_SLACK
        {
            used = item.main;
            lines.push(vec![item]);
        } else {
            used += item.main + if line.is_empty() { 0.0 } else { gap };
            line.push(item);
        }
    }

    let mut out = Vec::with_capacity(lines.len());
    for mut items in lines {
        let gaps = gap * items.len().saturating_sub(1) as f64;
        // In a wrapping layout, fill children grow from their own size. In
        // one line they share all that the others leave.
        let taken = items.iter().filter(|i| !i.fill || wrap_at.is_some());
        let taken: f64 = taken.map(|i| i.main).sum();
        let fills = items.iter().filter(|i| i.fill).count();
        let share = match inner_main {
            Some(m) if fills > 0 => ((m - taken - gaps) / fills as f64).max(0.0),
            _ => 0.0,
        };
        for item in &mut items {
            if item.fill {
                item.main = share + if wrap_at.is_some() { item.main } else { 0.0 };
            }
            if item.cross.is_nan() {
                let c = &n.children[item.index];
                item.cross = match ctx.dim(&c.height, c, "height") {
                    Dim::Fixed(v) => v,
                    _ => intrinsic(ctx, c, Some(item.main), Some(item.main)).1,
                };
            }
        }
        let cross = items.iter().map(|i| i.cross).fold(0.0, f64::max);
        out.push(Line { items, cross });
    }
    ctx.quiet -= 1;
    out
}

/// Positions a layout frame's children inside `rect`, and says where the space
/// between them is. Absolute children get `None`.
fn place_children(
    ctx: &mut Ctx,
    n: &Node,
    layout: &Layout,
    rect: Rect,
) -> (Vec<Option<Rect>>, Spacing) {
    let [pt, pr, pb, pl] = ctx.padding(n, layout);
    let gap = ctx.gap(n, layout);
    // `left` is the side lines start from.
    let rtl = ctx.rtl;
    let inner = Rect {
        x: rect.x + if rtl { pr } else { pl },
        y: rect.y + pt,
        w: (rect.w - pl - pr).max(0.0),
        h: (rect.h - pt - pb).max(0.0),
    };
    let row = layout.direction == Direction::Row;
    let (inner_main, inner_cross) = if row {
        (inner.w, inner.h)
    } else {
        (inner.h, inner.w)
    };
    let align = layout.align.unwrap_or_default();
    let lines = size_children(ctx, n, layout, inner.w, Some(inner.h));
    // Wrapped lines share the cross space they leave, as CSS does by default
    // (`align-content: normal`). Without wrapping, the line has all of it.
    let spare = if wraps(layout) {
        let used: f64 = lines.iter().map(|l| l.cross).sum();
        let gaps = gap * (lines.len() - 1) as f64;
        Some(((inner_cross - used - gaps) / lines.len() as f64).max(0.0))
    } else {
        None
    };

    // A box inside the padding, given along the main and cross axes. Right to
    // left, everything is placed from the right edge instead.
    let along = |main_pos: f64, cross_pos: f64, main: f64, cross: f64| {
        let mut r = if row {
            Rect {
                x: inner.x + main_pos,
                y: inner.y + cross_pos,
                w: main,
                h: cross,
            }
        } else {
            Rect {
                x: inner.x + cross_pos,
                y: inner.y + main_pos,
                w: cross,
                h: main,
            }
        };
        if rtl {
            r.x = inner.x + inner.w - (r.x - inner.x) - r.w;
        }
        r
    };

    let mut out = vec![None; n.children.len()];
    let mut item_gaps = Vec::new();
    let mut line_gaps = Vec::new();
    let mut line_pos = 0.0;
    for (i, line) in lines.into_iter().enumerate() {
        if i > 0 {
            line_gaps.push(Gap {
                rect: along(0.0, line_pos - gap, inner_main, gap),
                horizontal: !row,
            });
        }
        let line_cross = spare.map_or(inner_cross, |s| line.cross + s);
        let items = line.items;
        let count = items.len();
        let gaps = gap * count.saturating_sub(1) as f64;
        let fills = items.iter().filter(|i| i.fill).count();

        let used: f64 = items.iter().map(|i| i.main).sum::<f64>() + gaps;
        let free = if fills > 0 {
            0.0
        } else {
            (inner_main - used).max(0.0)
        };
        let (mut pos, spacing) = match layout.justify.unwrap_or_default() {
            Justify::Start => (0.0, gap),
            Justify::Center => (free / 2.0, gap),
            Justify::End => (free, gap),
            Justify::SpaceBetween if count > 1 => (0.0, gap + free / (count - 1) as f64),
            Justify::SpaceBetween => (0.0, gap),
        };

        for (i, item) in items.into_iter().enumerate() {
            if i > 0 && spacing <= gap + WRAP_SLACK {
                item_gaps.push(Gap {
                    rect: along(pos - spacing, line_pos, spacing, line_cross),
                    horizontal: row,
                });
            }
            let main = item.main;
            let cross = if item.stretch && wraps(layout) {
                line_cross
            } else {
                item.cross
            };
            let cross_pos = line_pos
                + match align {
                    Align::Start | Align::Stretch => 0.0,
                    Align::Center => (line_cross - cross) / 2.0,
                    Align::End => line_cross - cross,
                };
            out[item.index] = Some(along(pos, cross_pos, main, cross));
            pos += main + spacing;
        }
        line_pos += line_cross + gap;
    }
    item_gaps.append(&mut line_gaps);
    let spacing = Spacing {
        gap,
        padding: Insets {
            top: pt,
            right: pr,
            bottom: pb,
            left: pl,
        },
        right_to_left: rtl,
        gaps: item_gaps,
    };
    (out, spacing)
}

fn resolve_node(ctx: &mut Ctx, node: &Node, around: Around, placed: Option<Rect>) -> ResolvedNode {
    let id = node.id.clone();
    if node.kind == NodeType::Instance {
        // Only instances whose component could not be expanded reach here.
        return placeholder(ctx, node, id, around);
    }

    // Resolve size values once outside measuring so their problems are reported.
    ctx.dim(&node.width, node, "width");
    ctx.dim(&node.height, node, "height");
    let rect = match placed {
        Some(r) => r,
        None => {
            let x = ctx.opt_num(&node.x, &id, "x", false).unwrap_or(0.0);
            let y = ctx.opt_num(&node.y, &id, "y", false).unwrap_or(0.0);
            let (w, h) = intrinsic(ctx, node, None, None);
            place_in(around.rect, around.flipped, x, y, w, h)
        }
    };
    let mirrored = node.mirror.unwrap_or(around.mirrored);
    let flipped = mirrored && ctx.rtl;

    let opacity = around.opacity * node.opacity.unwrap_or(1.0).clamp(0.0, 1.0) as f32;
    // Icons are often the color of the text beside them, so a path's paint
    // takes tokens for text too.
    ctx.in_path = node.kind == NodeType::Path;
    let fill = node.fill.as_ref().map(|f| ctx.color(f, &id, "fill"));
    let stroke = node.stroke.as_ref().map(|s| {
        let c = ctx.color(s, &id, "stroke");
        // A path's stroke is part of its drawing, as its path data is, so
        // strict tokens allow a raw width there.
        let tokened = node.kind != NodeType::Path;
        let w = ctx
            .opt_num(&node.stroke_width, &id, "strokeWidth", tokened)
            .unwrap_or(1.0);
        (c, w)
    });
    let outline = node.outline.as_ref().map(|o| ResolvedOutline {
        color: ctx.color(&o.color, &id, "outline.color"),
        width: ctx
            .opt_num(&o.width, &id, "outline.width", true)
            .unwrap_or(2.0),
        offset: ctx
            .opt_num(&o.offset, &id, "outline.offset", false)
            .unwrap_or(0.0),
    });
    let radius = ctx
        .opt_num(&node.radius, &id, "radius", true)
        .unwrap_or(0.0);
    let text = (node.kind == NodeType::Text).then(|| {
        let mut t = resolve_text(ctx, node, &id);
        // Wrap only when the box is narrower than the text's natural width.
        t.wrap = rect.w + 0.5 < ctx.measurer.measure(&t, None).0;
        for i in 0..t.spans.len() {
            if t.spans[i].link && !t.spans[i].at.is_empty() {
                let part = t.spans[i].at.clone();
                let places = ctx.measurer.places(&t, rect.w, part).into_iter();
                t.spans[i].rects = places
                    .map(|r| Rect {
                        x: rect.x + r.x,
                        y: rect.y + r.y,
                        ..r
                    })
                    .collect();
            }
        }
        t
    });

    let path = (node.kind == NodeType::Path)
        .then(|| path_data(node))
        .flatten()
        .map(|p| ResolvedPath {
            data: if flipped {
                p.fitted(rect).mirrored()
            } else {
                p.fitted(rect)
            },
            d: node.d.clone().unwrap_or_default(),
            fill_rule: node.fill_rule.unwrap_or_default(),
            stroke_cap: node.stroke_cap.unwrap_or_default(),
            stroke_join: node.stroke_join.unwrap_or_default(),
        });

    let (src, image_label) = match &node.src {
        Some(src) => {
            let (file, label) = ctx.image(src, &id);
            (Some(file), label)
        }
        None => (None, None),
    };

    let mut a11y = node.a11y.clone().unwrap_or_default();
    // A name on the layer is for this use of the image, so it wins.
    a11y.label = a11y.label.or(image_label);
    let lang = a11y
        .label
        .as_deref()
        .or(node.text.as_deref())
        .and_then(|t| ctx.project.strings.fill(t, ctx.locale).lang);
    for (text, field) in [
        (&mut a11y.label, "a11y.label"),
        (&mut a11y.hint, "a11y.hint"),
    ] {
        if let Some(text) = text {
            *text = ctx.string(text, &id, field);
        }
    }
    if a11y.role.is_none() && node.kind == NodeType::Image {
        a11y.role = Some(Role::Image);
    }

    let (placements, spacing) = match (&node.layout, node.kind) {
        (Some(layout), NodeType::Frame) => {
            let (placements, spacing) = place_children(ctx, node, layout, rect);
            (placements, Some(spacing))
        }
        _ => (vec![None; node.children.len()], None),
    };
    let inside = Around {
        rect,
        opacity,
        mirrored,
        flipped,
    };
    let children = node
        .children
        .iter()
        .zip(placements)
        .map(|(c, p)| resolve_node(ctx, c, inside, p))
        .collect();

    let (states, announce) = ctx.states.get(&id).cloned().unwrap_or_default();

    ResolvedNode {
        id,
        kind: node.kind,
        name: node.name.clone(),
        rect,
        radius,
        fill,
        stroke,
        outline,
        opacity,
        clip: node.kind == NodeType::Frame && node.clip.unwrap_or(true),
        mirror: node.mirror,
        mirrored,
        flipped,
        layout_wrap: node.layout.as_ref().is_some_and(wraps),
        spacing,
        text,
        src,
        playback: node.playback,
        path,
        a11y,
        lang,
        component: node.component.clone(),
        states,
        announce,
        slot: ctx.slots.get(&node.id).map(|name| ResolvedSlot {
            name: name.clone(),
            direction: node.layout.as_ref().map(|l| l.direction),
            wrap: node.layout.as_ref().and_then(|l| l.wrap) == Some(true),
        }),
        modes: match node.kind {
            NodeType::Frame => node.modes.clone(),
            _ if node.component.is_some() => node.modes.clone(),
            _ => Modes::new(),
        },
        children,
    }
}

fn resolve_text(ctx: &mut Ctx, node: &Node, id: &str) -> ResolvedText {
    let style = node.style.clone().unwrap_or_default();
    let typo = ctx
        .typography(&style.typography, id, "style.typography")
        .unwrap_or_default();
    let font_family = match &style.font_family {
        Some(f) => match token_ref(f) {
            Some(path) => ctx.tokens(id).font_family(path).unwrap_or_else(|e| {
                ctx.push(
                    Diagnostic::error("token", format!("`style.fontFamily`: {e}")),
                    id,
                );
                DEFAULT_FONT_FAMILY.to_owned()
            }),
            None => f.clone(),
        },
        None => typo
            .font_family
            .clone()
            .unwrap_or_else(|| DEFAULT_FONT_FAMILY.to_owned()),
    };
    let tokened = style.typography.is_none();
    let font_size = ctx
        .opt_num(&style.font_size, id, "style.fontSize", tokened)
        .or(typo.font_size)
        .unwrap_or(DEFAULT_FONT_SIZE);
    let font_weight = ctx
        .opt_num(&style.font_weight, id, "style.fontWeight", false)
        .or(typo.font_weight)
        .unwrap_or(400.0);
    let line_height = ctx
        .opt_num(&style.line_height, id, "style.lineHeight", false)
        .or(typo.line_height)
        .unwrap_or(1.25);
    let color = style
        .color
        .as_ref()
        .map(|c| ctx.color(c, id, "style.color"))
        .unwrap_or(Color::BLACK);
    let written = ctx.string(node.text.as_deref().unwrap_or_default(), id, "text");
    let marked = spans::read(&written, &node.spans);
    for mark in &marked.alone {
        let (close, name) = match mark.strip_prefix("</") {
            Some(name) => ("opens", format!("<{name}")),
            None => ("closes", mark.replacen('<', "</", 1)),
        };
        let message = format!("`text`: `{mark}` has no `{name}` that {close} it");
        ctx.push(Diagnostic::error("span-mark", message), id);
    }
    let mut text = ResolvedText {
        content: marked.text,
        font_family,
        font_size: font_size * ctx.text_scale,
        font_weight,
        font_style: style.font_style.unwrap_or_default(),
        line_height,
        color,
        align: style.align.unwrap_or_default(),
        wrap: false,
        right_to_left: ctx.rtl,
        underline: style.underline.unwrap_or(false),
        spans: Vec::new(),
    };
    for (name, at) in marked.parts {
        let span = resolve_span(ctx, &text, node, id, name, at);
        text.spans.push(span);
    }
    text
}

/// One marked part of `text`, which has the spans before it.
fn resolve_span(
    ctx: &mut Ctx,
    text: &ResolvedText,
    node: &Node,
    id: &str,
    name: String,
    at: Range<usize>,
) -> ResolvedSpan {
    let span = &node.spans[&name];
    let style = span.style.clone().unwrap_or_default();
    let field = |part: &str| format!("spans.{name}.style.{part}");
    let typo = ctx
        .typography(&style.typography, id, &field("typography"))
        .unwrap_or_default();
    let weight = ctx.opt_num(&style.font_weight, id, &field("fontWeight"), false);
    let color = style.color.as_ref();
    let color = color.map(|c| ctx.color(c, id, &field("color")));
    let mut before = text.spans.iter().rev();
    let outer = before.find(|s| s.at.start <= at.start && at.end <= s.at.end);
    let around = text.look("", outer);
    ResolvedSpan {
        text: text.content[at.clone()].to_owned(),
        at,
        font_family: typo
            .font_family
            .unwrap_or_else(|| around.font_family.to_owned()),
        font_size: typo
            .font_size
            .map_or(around.font_size, |size| size * ctx.text_scale),
        font_weight: weight.or(typo.font_weight).unwrap_or(around.font_weight),
        font_style: style.font_style.unwrap_or(around.font_style),
        color: color.unwrap_or(around.color),
        underline: style.underline.unwrap_or(around.underline),
        link: span.link.unwrap_or(false),
        rects: Vec::new(),
        name,
    }
}

fn placeholder(ctx: &mut Ctx, node: &Node, id: String, around: Around) -> ResolvedNode {
    let x = ctx.opt_num(&node.x, &id, "x", false).unwrap_or(0.0);
    let y = ctx.opt_num(&node.y, &id, "y", false).unwrap_or(0.0);
    let w = ctx
        .opt_num(&node.width, &id, "width", false)
        .unwrap_or(48.0);
    let h = ctx
        .opt_num(&node.height, &id, "height", false)
        .unwrap_or(48.0);
    ResolvedNode {
        id,
        kind: NodeType::Rect,
        name: node.name.clone(),
        rect: place_in(around.rect, around.flipped, x, y, w, h),
        radius: 0.0,
        fill: None,
        stroke: Some((Color::MISSING, 2.0)),
        outline: None,
        opacity: 1.0,
        clip: false,
        mirror: node.mirror,
        mirrored: false,
        flipped: false,
        layout_wrap: false,
        spacing: None,
        text: None,
        src: None,
        playback: None,
        path: None,
        a11y: A11y {
            hidden: Some(true),
            ..Default::default()
        },
        lang: None,
        component: node.component.clone(),
        states: Vec::new(),
        announce: None,
        slot: None,
        modes: node.modes.clone(),
        children: Vec::new(),
    }
}

/// Builds the node tree an instance stands for: prop defaults, instance props,
/// variant overrides, `{props.name}` substitution, then the instance's own
/// layers in its slots.
fn expand_instance(ctx: &mut Ctx, inst: &Node, id: &str, depth: usize) -> Option<Node> {
    if depth >= MAX_COMPONENT_DEPTH {
        ctx.push(
            Diagnostic::error(
                "component-depth",
                "components are nested too deeply (is one using itself?)",
            ),
            id,
        );
        return None;
    }
    let Some(comp_id) = &inst.component else {
        ctx.push(
            Diagnostic::error("missing-field", "instance needs `component`"),
            id,
        );
        return None;
    };
    let Some(comp) = ctx.project.components.get(comp_id) else {
        ctx.push(
            Diagnostic::error(
                "unknown-component",
                format!("component `{comp_id}` does not exist"),
            ),
            id,
        );
        return None;
    };
    let comp = comp.doc.clone();

    let props = given_props(&comp, inst.props.as_ref());
    for (name, value) in inst.props.iter().flatten() {
        match comp.props.get(name) {
            None => ctx.push(
                Diagnostic::error("unknown-prop", format!("`{comp_id}` has no prop `{name}`")),
                id,
            ),
            Some(def) => {
                let ok = match def.kind {
                    PropType::String => value.is_string(),
                    PropType::Number => value.is_number(),
                    PropType::Boolean => value.is_boolean(),
                    PropType::Enum => value
                        .as_str()
                        .is_some_and(|v| def.options.iter().any(|o| o == v)),
                };
                if !ok {
                    let expected = match def.kind {
                        PropType::Enum => format!("one of {}", def.options.join(", ")),
                        k => format!("a {k:?}").to_lowercase(),
                    };
                    ctx.push(
                        Diagnostic::error(
                            "bad-prop",
                            format!("prop `{name}` must be {expected}, found {value}"),
                        ),
                        id,
                    );
                }
            }
        }
    }
    for (name, def) in &comp.props {
        if !props.contains_key(name) {
            ctx.push(
                Diagnostic::error(
                    "missing-prop",
                    format!("`{comp_id}` needs prop `{name}` ({:?})", def.kind).to_lowercase(),
                ),
                id,
            );
        }
    }

    for d in component_states::check_instance(&comp, &inst.states) {
        ctx.push(d, id);
    }
    if !inst.states.is_empty() {
        let on = component_states::on(inst.states.iter().map(String::as_str));
        // The last one that says something, as for how it looks.
        let mut said = component_states::applied(&comp, &inst.states).into_iter();
        let said = said.rfind(|(_, s)| s.announce.is_some());
        let announce = said.and_then(|(_, s)| s.announce.clone()).map(|text| {
            let mut text = Json::String(text);
            substitute_props(&mut text, &props);
            let text = text.as_str().unwrap_or_default().to_owned();
            ctx.string(&text, id, "announce")
        });
        // A component that is another one inside keeps what that one shows.
        let shown = ctx.states.entry(inst.id.clone()).or_default();
        shown.0.extend(on.into_iter().map(str::to_owned));
        shown.1 = shown.1.take().or(announce);
    }
    let filled = fill_component(&comp, &props, &inst.states, |prop, value, node_id| {
        ctx.push(
            Diagnostic::error(
                "variant",
                format!("variant `{prop}={value}` patches unknown node `{node_id}`"),
            ),
            id,
        );
    });
    let mut node = match filled {
        Ok(n) => n,
        Err(e) => {
            ctx.push(
                Diagnostic::error(
                    "component",
                    format!("`{comp_id}` did not expand to a valid node: {e}"),
                ),
                id,
            );
            return None;
        }
    };
    node.id = inst.id.clone();
    node.x = inst.x.clone();
    node.y = inst.y.clone();
    if inst.width.is_some() {
        node.width = inst.width.clone();
    }
    if inst.height.is_some() {
        node.height = inst.height.clone();
    }
    if inst.opacity.is_some() {
        node.opacity = inst.opacity;
    }
    if inst.visible.is_some() {
        node.visible = inst.visible;
    }
    if inst.mirror.is_some() {
        node.mirror = inst.mirror;
    }
    if let Some(a) = &inst.a11y {
        node.a11y = Some(a.clone());
    }
    if inst.name.is_some() {
        node.name = inst.name.clone();
    }
    // One collection at a time: an instance can be dark and keep the density
    // its component sets.
    node.modes.extend(inst.modes.clone());
    // Children of the component get the instance id as prefix.
    let prefix = inst.id.clone();
    for c in &mut node.children {
        prefix_ids(c, &prefix);
    }
    // What fills the slots keeps its own ids, as it belongs to the screen (or
    // the component) that the instance is in.
    for (name, slot) in &comp.slots {
        let frame = slots::frame_id(&comp, slot, &inst.id);
        if !inst.id.contains('/') {
            ctx.slots.insert(frame.clone(), name.clone());
        }
        slots::fill(&mut node, &frame, name, &inst.children);
    }
    Some(node)
}

/// The props an instance has: the component's defaults, then its own.
pub(crate) fn given_props(comp: &Component, own: Option<&Map<String, Json>>) -> Map<String, Json> {
    let mut props = Map::new();
    for (name, def) in &comp.props {
        if let Some(d) = &def.default {
            props.insert(name.clone(), d.clone());
        }
    }
    for (name, value) in own.into_iter().flatten() {
        props.insert(name.clone(), value.clone());
    }
    props
}

/// A component's layers with these props and states: variant overrides, then
/// those of the states, then `{props.name}` substitution. Calls `unknown` with the prop, its value and
/// the node id for each override of a node that is not there.
pub(crate) fn fill_component(
    comp: &Component,
    props: &Map<String, Json>,
    states: &[String],
    mut unknown: impl FnMut(&str, &str, &str),
) -> serde_json::Result<Node> {
    let mut root = serde_json::to_value(&comp.root)?;
    for (prop, by_value) in &comp.variants {
        let Some(value) = props.get(prop).and_then(Json::as_str) else {
            continue;
        };
        if let Some(patches) = by_value.get(value) {
            for (node_id, fields) in patches {
                if !patch_node(&mut root, node_id, fields) {
                    unknown(prop, value, node_id);
                }
            }
        }
    }
    for (_, state) in component_states::applied(comp, states) {
        for (node_id, fields) in &state.overrides {
            patch_node(&mut root, node_id, fields);
        }
        for (prop, by_value) in &state.variants {
            let value = props.get(prop).and_then(Json::as_str);
            for (node_id, fields) in value.and_then(|v| by_value.get(v)).into_iter().flatten() {
                patch_node(&mut root, node_id, fields);
            }
        }
    }
    substitute_props(&mut root, props);
    serde_json::from_value(root)
}

fn prefix_ids(node: &mut Node, prefix: &str) {
    node.id = format!("{prefix}/{}", node.id);
    for c in &mut node.children {
        prefix_ids(c, prefix);
    }
}

fn patch_node(tree: &mut Json, node_id: &str, fields: &Map<String, Json>) -> bool {
    let Json::Object(obj) = tree else {
        return false;
    };
    if obj.get("id").and_then(Json::as_str) == Some(node_id) {
        for (k, v) in fields {
            match (obj.get_mut(k), v) {
                // Nested objects such as `style` and `a11y` merge rather than replace.
                (Some(Json::Object(existing)), Json::Object(patch)) => {
                    // A span has a `style` of its own.
                    if k == "spans" {
                        crate::breakpoints::merge(existing, patch);
                        continue;
                    }
                    for (pk, pv) in patch {
                        existing.insert(pk.clone(), pv.clone());
                    }
                }
                _ => {
                    obj.insert(k.clone(), v.clone());
                }
            }
        }
        return true;
    }
    if let Some(Json::Array(children)) = obj.get_mut("children") {
        return children.iter_mut().any(|c| patch_node(c, node_id, fields));
    }
    false
}

fn substitute_props(value: &mut Json, props: &Map<String, Json>) {
    match value {
        Json::String(s) => {
            if let Some(name) = token_ref(s).and_then(|p| p.strip_prefix("props.")) {
                if let Some(v) = props.get(name) {
                    *value = v.clone();
                }
                return;
            }
            if s.contains("{props.") {
                for (name, v) in props {
                    let shown = match v {
                        Json::String(t) => t.clone(),
                        other => other.to_string(),
                    };
                    *s = s.replace(&format!("{{props.{name}}}"), &shown);
                }
            }
        }
        Json::Array(items) => items.iter_mut().for_each(|v| substitute_props(v, props)),
        Json::Object(obj) => obj.values_mut().for_each(|v| substitute_props(v, props)),
        _ => {}
    }
}
