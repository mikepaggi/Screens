//! SVG in and out. Import turns a drawing's shapes into path layers in a
//! frame; export writes a display list, so it matches what the renderers draw.

use crate::color::Color;
use crate::display::{DisplayList, DrawOp, PathStroke, display_list, layer_display_list};
use crate::model::{
    A11y, ColorValue, FillRule, FontStyle, Node, NodeType, NumValue, Playback, Role, StrokeCap,
    StrokeJoin, TextAlign,
};
use crate::motion::MotionFormat;
use crate::path::{PathData, round2};
use crate::resolve::{Rect, ResolvedNode, ResolvedScreen, ResolvedText, TextMeasurer, TextRun};
use crate::tokens::TokenSet;
use base64::Engine;
use std::collections::BTreeSet;
use std::fmt::Write;
use std::ops::Range;
use std::path::Path;

// MARK: Import

pub struct ImportOptions<'a> {
    /// The new frame's id, which its layers' ids start with.
    pub id: String,
    pub name: Option<String>,
    /// What assistive technology reads for the drawing. Without one it is
    /// left out, as shapes are.
    pub label: Option<String>,
    /// The color, usually a token, for what the SVG leaves to its surroundings:
    /// `currentColor`, and black, which is what an SVG without colors draws.
    pub ink: Option<String>,
    /// Colors that are exactly a token's become references to it.
    pub tokens: &'a TokenSet,
    /// Whether the screen already has an id.
    pub taken: &'a dyn Fn(&str) -> bool,
}

pub struct Imported {
    pub node: Node,
    /// What the drawing has that layers can't show, for the person to know.
    pub warnings: Vec<String>,
}

/// Reads an SVG into a frame of its size with a path layer for each shape.
/// Files an SVG links to are never opened.
pub fn import(svg: &str, opts: &ImportOptions) -> Result<Imported, String> {
    let resolvers = usvg::Resolvers {
        image_href: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _, _| None),
            resolve_string: Box::new(|_, _, _| None),
        },
    };
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default(), &resolvers)
        .map_err(|e| format!("not an SVG: {e}"))?;
    let mut reader = Reader {
        opts,
        ids: BTreeSet::new(),
        layers: Vec::new(),
        warnings: BTreeSet::new(),
    };
    for (tag, what) in [("<text", "text"), ("<image", "images")] {
        if svg.contains(tag) {
            reader.warn(&format!("{what} left out: only shapes are imported"));
        }
    }
    reader.group(tree.root(), 1.0);
    if reader.layers.is_empty() {
        return Err("the SVG has no shapes to import".into());
    }
    let mut node = Node::new(opts.id.clone(), NodeType::Frame);
    node.name = opts.name.clone();
    let size = |v: f32| Some(NumValue::Num(round2(f64::from(v))));
    node.width = size(tree.size().width());
    node.height = size(tree.size().height());
    node.a11y = opts.label.clone().map(|label| A11y {
        role: Some(Role::Image),
        label: Some(label),
        ..Default::default()
    });
    node.children = reader.layers;
    Ok(Imported {
        node,
        warnings: reader.warnings.into_iter().collect(),
    })
}

struct Reader<'a> {
    opts: &'a ImportOptions<'a>,
    ids: BTreeSet<String>,
    layers: Vec<Node>,
    warnings: BTreeSet<String>,
}

impl Reader<'_> {
    fn warn(&mut self, message: &str) {
        self.warnings.insert(message.to_owned());
    }

    fn group(&mut self, group: &usvg::Group, opacity: f64) {
        if group.clip_path().is_some() || group.mask().is_some() {
            self.warn("clipping and masks ignored");
        }
        if !group.filters().is_empty() {
            self.warn("filter effects ignored");
        }
        let opacity = opacity * f64::from(group.opacity().get());
        for child in group.children() {
            match child {
                usvg::Node::Group(g) => self.group(g, opacity),
                usvg::Node::Path(p) if p.is_visible() => self.path(p, opacity),
                _ => {}
            }
        }
    }

    fn path(&mut self, path: &usvg::Path, opacity: f64) {
        let transform = path.abs_transform();
        let Some(shape) = path.data().clone().transform(transform) else {
            return;
        };
        let Ok(data) = PathData::parse(&segments_to_d(&shape)) else {
            return;
        };
        let Some(b) = data.bounds() else {
            return;
        };
        let fill = path
            .fill()
            .and_then(|f| Some((self.color(f.paint())?, f64::from(f.opacity().get()))));
        let stroke = path
            .stroke()
            .and_then(|s| Some((self.color(s.paint())?, f64::from(s.opacity().get()))));
        // One opacity for both is the layer's; two different ones go into
        // the colors.
        let shared = match (&fill, &stroke) {
            (Some((_, f)), Some((_, s))) if (f - s).abs() > 0.001 => None,
            (Some((_, o)), _) | (_, Some((_, o))) => Some(*o),
            (None, None) => return,
        };
        let mut node = Node::new(self.id(path.id()), NodeType::Path);
        node.name = Some(path.id().to_owned()).filter(|id| !id.is_empty());
        node.x = Some(NumValue::Num(round2(b.x)));
        node.y = Some(NumValue::Num(round2(b.y)));
        node.d = Some(data.translated(-b.x, -b.y).to_d());
        let opacity = round2(opacity * shared.unwrap_or(1.0));
        node.opacity = (opacity < 1.0).then_some(opacity);
        let alpha = |own: f64| if shared.is_some() { 1.0 } else { own };
        if let Some((color, own)) = fill {
            node.fill = Some(self.value(color, alpha(own), "fill"));
        }
        if let Some(f) = path.fill() {
            let evenodd = f.rule() == usvg::FillRule::EvenOdd;
            node.fill_rule = evenodd.then_some(FillRule::Evenodd);
        }
        if let (Some((color, own)), Some(s)) = (stroke, path.stroke()) {
            node.stroke = Some(self.value(color, alpha(own), "stroke"));
            // Uneven scaling has no single width; this keeps the area.
            let scale = (transform.sx * transform.sy - transform.kx * transform.ky)
                .abs()
                .sqrt();
            let width = round2(f64::from(s.width().get() * scale));
            node.stroke_width = Some(NumValue::Num(width));
            node.stroke_cap = match s.linecap() {
                usvg::LineCap::Butt => None,
                usvg::LineCap::Round => Some(StrokeCap::Round),
                usvg::LineCap::Square => Some(StrokeCap::Square),
            };
            node.stroke_join = match s.linejoin() {
                usvg::LineJoin::Miter | usvg::LineJoin::MiterClip => None,
                usvg::LineJoin::Round => Some(StrokeJoin::Round),
                usvg::LineJoin::Bevel => Some(StrokeJoin::Bevel),
            };
            if s.dasharray().is_some() {
                self.warn("dashed strokes drawn solid");
            }
        }
        self.layers.push(node);
    }

    fn color(&mut self, paint: &usvg::Paint) -> Option<Color> {
        let c = match paint {
            usvg::Paint::Color(c) => *c,
            usvg::Paint::LinearGradient(g) => self.gradient(g.stops())?,
            usvg::Paint::RadialGradient(g) => self.gradient(g.stops())?,
            usvg::Paint::Pattern(_) => {
                self.warn("patterns left out");
                return None;
            }
        };
        let part = |v: u8| f32::from(v) / 255.0;
        Some(Color::rgb(part(c.red), part(c.green), part(c.blue)))
    }

    fn gradient(&mut self, stops: &[usvg::Stop]) -> Option<usvg::Color> {
        self.warn("gradients replaced with their first color");
        stops.first().map(usvg::Stop::color)
    }

    /// A color as a layer stores it: the ink, a token, or itself.
    fn value(&self, color: Color, alpha: f64, field: &str) -> ColorValue {
        if alpha >= 0.999 {
            if let Some(ink) = &self.opts.ink
                && color == Color::BLACK
            {
                return ColorValue(ink.clone());
            }
            let hex = color.to_hex();
            let tokens = self.opts.tokens;
            // Icons are often the color of the text beside them.
            let same = [field, "style.color"]
                .into_iter()
                .flat_map(|f| tokens.for_field(f).unwrap_or_default())
                .find(|t| tokens.color(&t.path).is_ok_and(|c| c.to_hex() == hex));
            if let Some(token) = same {
                return ColorValue(format!("{{{}}}", token.path));
            }
        }
        ColorValue(color.with_alpha_mul(alpha as f32).to_hex())
    }

    fn id(&mut self, own: &str) -> String {
        let own: String = own
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '-'
                }
            })
            .collect();
        let own = if own.is_empty() { "path" } else { &own };
        let base = format!("{}-{own}", self.opts.id);
        let mut id = base.clone();
        let mut n = 2;
        while (self.opts.taken)(&id) || !self.ids.insert(id.clone()) {
            id = format!("{base}-{n}");
            n += 1;
        }
        id
    }
}

fn segments_to_d(path: &usvg::tiny_skia_path::Path) -> String {
    use usvg::tiny_skia_path::PathSegment::*;
    let mut d = String::new();
    for segment in path.segments() {
        let _ = match segment {
            MoveTo(p) => write!(d, "M{} {}", p.x, p.y),
            LineTo(p) => write!(d, "L{} {}", p.x, p.y),
            QuadTo(q, p) => write!(d, "Q{} {} {} {}", q.x, q.y, p.x, p.y),
            CubicTo(a, b, p) => write!(d, "C{} {} {} {} {} {}", a.x, a.y, b.x, b.y, p.x, p.y),
            Close => write!(d, "Z"),
        };
    }
    d
}

// MARK: Export

/// A whole screen as an SVG file.
pub fn export_screen(
    screen: &ResolvedScreen,
    measurer: &dyn TextMeasurer,
    assets_root: &Path,
) -> String {
    let list = display_list(screen);
    let page = Rect {
        x: 0.0,
        y: 0.0,
        w: list.width,
        h: list.height,
    };
    write_svg(&list, page, Some(&screen.name), measurer, assets_root)
}

/// One layer, with everything in it, as an SVG file of its size.
pub fn export_layer(
    node: &ResolvedNode,
    measurer: &dyn TextMeasurer,
    assets_root: &Path,
) -> String {
    let mut page = node.rect;
    // Half of a path's stroke is outside its box.
    if let (Some(_), Some((_, w))) = (&node.path, node.stroke) {
        page = Rect {
            x: page.x - w / 2.0,
            y: page.y - w / 2.0,
            w: page.w + w,
            h: page.h + w,
        };
    }
    let title = node.a11y.label.as_deref().or(node.name.as_deref());
    write_svg(
        &layer_display_list(node),
        page,
        title,
        measurer,
        assets_root,
    )
}

fn write_svg(
    list: &DisplayList,
    page: Rect,
    title: Option<&str>,
    measurer: &dyn TextMeasurer,
    assets_root: &Path,
) -> String {
    let (w, h) = (round2(page.w), round2(page.h));
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\" fill=\"none\""
    );
    match title {
        Some(t) => {
            let _ = writeln!(out, " role=\"img\">\n<title>{}</title>", escape(t));
        }
        None => out.push_str(">\n"),
    }
    if list.background.a > 0.0 {
        let _ = writeln!(
            out,
            "<rect width=\"{w}\" height=\"{h}\"{}/>",
            paint("fill", list.background)
        );
    }
    let mut writer = Writer {
        out,
        clips: 0,
        page,
        measurer,
        assets_root,
    };
    list.ops.iter().for_each(|op| writer.op(op));
    writer.out.push_str("</svg>\n");
    writer.out
}

struct Writer<'a> {
    out: String,
    clips: usize,
    /// What the file shows of the screen; its corner is the file's origin.
    page: Rect,
    measurer: &'a dyn TextMeasurer,
    assets_root: &'a Path,
}

impl Writer<'_> {
    fn line(&mut self, s: &str) {
        self.out.push_str(s);
        self.out.push('\n');
    }

    fn op(&mut self, op: &DrawOp) {
        match op {
            DrawOp::Shape {
                rect,
                radius,
                ellipse,
                fill,
                stroke,
                ..
            } => {
                if let Some(c) = fill {
                    let shape = self.shape(*rect, *radius, *ellipse);
                    self.line(&format!("<{shape}{}/>", paint("fill", *c)));
                }
                if let Some((c, w)) = stroke {
                    // Inside the shape's bounds, as it is drawn.
                    let r = inset(*rect, w / 2.0);
                    let shape = self.shape(r, (radius - w / 2.0).max(0.0), *ellipse);
                    self.line(&format!(
                        "<{shape}{} stroke-width=\"{}\"/>",
                        paint("stroke", *c),
                        round2(*w)
                    ));
                }
            }
            DrawOp::Path {
                path,
                fill_rule,
                fill,
                stroke,
                ..
            } => {
                let d = path.translated(-self.page.x, -self.page.y).to_d();
                let mut s = format!("<path d=\"{d}\"");
                if let Some(c) = fill {
                    s += &paint("fill", *c);
                    if *fill_rule == FillRule::Evenodd {
                        s += " fill-rule=\"evenodd\"";
                    }
                }
                if let Some(stroke) = stroke {
                    s += &path_stroke(stroke);
                }
                self.line(&(s + "/>"));
            }
            DrawOp::Text { rect, text, .. } => self.text(*rect, text),
            DrawOp::Image {
                rect,
                radius,
                src,
                playback,
                opacity,
                flipped,
                ..
            } => self.image(*rect, *radius, src, playback, *opacity, *flipped),
            DrawOp::PushClip { rect, radius } => {
                let id = self.clip(*rect, *radius);
                self.line(&format!("<g clip-path=\"url(#{id})\">"));
            }
            DrawOp::PopClip => self.line("</g>"),
        }
    }

    fn place(&self, r: Rect) -> String {
        format!(
            "x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"",
            round2(r.x - self.page.x),
            round2(r.y - self.page.y),
            round2(r.w.max(0.0)),
            round2(r.h.max(0.0))
        )
    }

    fn shape(&self, r: Rect, radius: f64, ellipse: bool) -> String {
        // Viewers limit `rx` and `ry` apart, to half the width and half the
        // height, so a larger radius would draw an oval and not a pill.
        let radius = radius.min(r.w.min(r.h) / 2.0);
        if ellipse {
            let (cx, cy) = r.center();
            format!(
                "ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\"",
                round2(cx - self.page.x),
                round2(cy - self.page.y),
                round2(r.w / 2.0),
                round2(r.h / 2.0)
            )
        } else if radius > 0.0 {
            format!("rect {} rx=\"{}\"", self.place(r), round2(radius))
        } else {
            format!("rect {}", self.place(r))
        }
    }

    fn clip(&mut self, rect: Rect, radius: f64) -> String {
        self.clips += 1;
        let id = format!("clip{}", self.clips);
        let shape = self.shape(rect, radius, false);
        self.line(&format!("<clipPath id=\"{id}\"><{shape}/></clipPath>"));
        id
    }

    fn text(&mut self, rect: Rect, t: &ResolvedText) {
        let (anchor, x) = match t.align {
            TextAlign::Center => ("middle", rect.x + rect.w / 2.0),
            // `start` is the right edge in text with `direction="rtl"`.
            TextAlign::Start if t.right_to_left => ("start", rect.x + rect.w),
            TextAlign::End if t.right_to_left => ("end", rect.x),
            TextAlign::Start => ("start", rect.x),
            TextAlign::End => ("end", rect.x + rect.w),
        };
        let x = round2(x - self.page.x);
        let line_height = t.font_size * t.line_height;
        let mut s = format!(
            "<text font-family=\"{}\" font-size=\"{}\" font-weight=\"{}\"{} text-anchor=\"{anchor}\"{}{}{}>",
            escape(&t.font_family),
            round2(t.font_size),
            t.font_weight.round(),
            match t.font_style {
                FontStyle::Normal => "",
                FontStyle::Italic => " font-style=\"italic\"",
            },
            if t.right_to_left {
                " direction=\"rtl\""
            } else {
                ""
            },
            paint("fill", t.color),
            // A span could not take off a line that the whole text has.
            if t.underline && t.spans.is_empty() {
                UNDERLINE
            } else {
                ""
            }
        );
        for (i, line) in wrapped(t, rect.w, self.measurer).into_iter().enumerate() {
            // Fonts put about four fifths of a line above its baseline.
            let y = rect.y - self.page.y + line_height * (i as f64 + 0.8);
            let _ = write!(s, "<tspan x=\"{x}\" y=\"{}\">", round2(y));
            for run in t.runs_in(line) {
                let look = span_look(t, &run);
                if look.is_empty() {
                    s.push_str(&escape(run.text));
                } else {
                    let _ = write!(s, "<tspan{look}>{}</tspan>", escape(run.text));
                }
            }
            s.push_str("</tspan>");
        }
        self.line(&(s + "</text>"));
    }

    fn image(
        &mut self,
        rect: Rect,
        radius: f64,
        src: &str,
        playback: &Playback,
        opacity: f32,
        flipped: bool,
    ) {
        // `validate` warns about a missing image; the file just leaves it out.
        let path = self.assets_root.join(src);
        // SVG has no Lottie, so that is one frame. A GIF plays in the SVG.
        let bytes = if MotionFormat::of(src) == Some(MotionFormat::Lottie) {
            let size = (rect.w, rect.h);
            self.measurer.still(&path, playback.still, size)
        } else {
            std::fs::read(path).ok()
        };
        let Some(bytes) = bytes else {
            return;
        };
        let extension = Path::new(src).extension().and_then(|e| e.to_str());
        let kind = match extension.map(str::to_ascii_lowercase).as_deref() {
            Some("jpg" | "jpeg") => "jpeg",
            Some("gif") => "gif",
            Some("webp") => "webp",
            _ => "png",
        };
        let data = base64::engine::general_purpose::STANDARD.encode(bytes);
        let mut s = format!("<image {} preserveAspectRatio=\"none\"", self.place(rect));
        if radius > 0.0 {
            let id = self.clip(rect, radius);
            let _ = write!(s, " clip-path=\"url(#{id})\"");
        }
        if opacity < 1.0 {
            let _ = write!(s, " opacity=\"{}\"", round2(f64::from(opacity)));
        }
        if flipped {
            // Around its middle, where it is in the file.
            let around = round2(2.0 * (rect.x - self.page.x) + rect.w);
            let _ = write!(s, " transform=\"matrix(-1 0 0 1 {around} 0)\"");
        }
        self.line(&format!("{s} href=\"data:image/{kind};base64,{data}\"/>"));
    }
}

fn inset(r: Rect, by: f64) -> Rect {
    Rect {
        x: r.x + by,
        y: r.y + by,
        w: r.w - 2.0 * by,
        h: r.h - 2.0 * by,
    }
}

fn paint(attribute: &str, c: Color) -> String {
    let hex = Color { a: 1.0, ..c }.to_hex();
    if c.a < 1.0 {
        let opacity = round2(f64::from(c.a));
        format!(" {attribute}=\"{hex}\" {attribute}-opacity=\"{opacity}\"")
    } else {
        format!(" {attribute}=\"{hex}\"")
    }
}

fn path_stroke(s: &PathStroke) -> String {
    let mut out = paint("stroke", s.color);
    let _ = write!(out, " stroke-width=\"{}\"", round2(s.width));
    out += match s.cap {
        StrokeCap::Butt => "",
        StrokeCap::Round => " stroke-linecap=\"round\"",
        StrokeCap::Square => " stroke-linecap=\"square\"",
    };
    out += match s.join {
        StrokeJoin::Miter => "",
        StrokeJoin::Round => " stroke-linejoin=\"round\"",
        StrokeJoin::Bevel => " stroke-linejoin=\"bevel\"",
    };
    out
}

const UNDERLINE: &str = " text-decoration=\"underline\"";

/// The attributes for what a part of a text has that the whole doesn't.
fn span_look(t: &ResolvedText, run: &TextRun) -> String {
    let mut out = String::new();
    if run.font_family != t.font_family {
        let _ = write!(out, " font-family=\"{}\"", escape(run.font_family));
    }
    if run.font_size != t.font_size {
        let _ = write!(out, " font-size=\"{}\"", round2(run.font_size));
    }
    if run.font_weight != t.font_weight {
        let _ = write!(out, " font-weight=\"{}\"", run.font_weight.round());
    }
    if run.font_style != t.font_style {
        out += match run.font_style {
            FontStyle::Normal => " font-style=\"normal\"",
            FontStyle::Italic => " font-style=\"italic\"",
        };
    }
    if run.color != t.color {
        out += &paint("fill", run.color);
        // An opacity on the text goes for what is in it too.
        if run.color.a >= 1.0 && t.color.a < 1.0 {
            out += " fill-opacity=\"1\"";
        }
    }
    if run.underline && !t.spans.is_empty() {
        out += UNDERLINE;
    }
    out
}

/// The lines a text breaks into, as bytes of its content. SVG has no wrapping
/// of its own.
fn wrapped(t: &ResolvedText, width: f64, measurer: &dyn TextMeasurer) -> Vec<Range<usize>> {
    let mut lines = Vec::new();
    let mut start = 0;
    for paragraph in t.content.split('\n') {
        let whole = start..start + paragraph.len();
        start = whole.end + 1;
        if !t.wrap {
            lines.push(whole);
            continue;
        }
        let mut line = whole.start..whole.start;
        for word in paragraph.split_whitespace() {
            let at = word.as_ptr() as usize - t.content.as_ptr() as usize;
            let word = at..at + word.len();
            if line.is_empty() {
                line = word;
                continue;
            }
            let longer = line.start..word.end;
            if measurer.measure(&t.slice(longer.clone()), None).0 <= width + 0.5 {
                line = longer;
            } else {
                lines.push(std::mem::replace(&mut line, word));
            }
        }
        lines.push(line);
    }
    lines
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}
