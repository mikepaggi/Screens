//! Renders a [`DisplayList`] to pixels.
//!
//! [`Renderer`] is the seam between the format and the graphics backend, as
//! Figma's renderer interface is: the CLI uses Skia's CPU raster backend, the
//! Mac canvas will use Skia on Metal, and another backend (such as Vello) can
//! be added later without touching the core.

use fonts::ProjectFonts;
pub use fonts::{FontStyles, ProjectFont};
use motion::Motion;
use screens_core::Color;
use screens_core::color::contrast_ratio;
use screens_core::display::{DisplayList, DrawOp, PathStroke};
use screens_core::library::library_folder;
use screens_core::model::{FillRule, Playback, StrokeCap, StrokeJoin, TextAlign};
use screens_core::motion::MotionFormat;
use screens_core::path::{Anchor, BooleanOp, PathData, PathOps, Point, Subpath};
use screens_core::resolve::{BrokenWord, Rect, ResolvedText, TextFit, TextMeasurer, TextRun};
use skia_safe::font_arguments::{VariationPosition, variation_position::Coordinate};
use skia_safe::font_style::{Slant, Weight, Width};
use skia_safe::textlayout::{self, FontCollection, ParagraphBuilder, ParagraphStyle};
use skia_safe::{
    ClipOp, Color4f, Data, EncodedImageFormat, FilterMode, FontArguments, FontMgr, FontStyle,
    Image, MipmapMode, Paint, PaintCap, PaintJoin, PaintStyle, Path, PathBuilder, PathFillType,
    PathOp, PathVerb, RRect, SamplingOptions, surfaces,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

#[derive(Clone, Debug)]
pub struct RenderOptions {
    /// Pixel density: 1.0 = one pixel per point, 2.0 = Retina.
    pub scale: f32,
    /// Project root; image `src` paths are relative to it.
    pub assets_root: PathBuf,
}

impl Default for RenderOptions {
    fn default() -> Self {
        RenderOptions {
            scale: 1.0,
            assets_root: PathBuf::from("."),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    #[error("cannot create a {0}x{1} pixel surface")]
    Surface(i32, i32),
    #[error("PNG encoding failed")]
    Encode,
}

pub trait Renderer {
    fn render_png(
        &mut self,
        list: &DisplayList,
        opts: &RenderOptions,
    ) -> Result<Vec<u8>, RenderError>;
}

/// CPU rendering through Skia, used by the CLI and in tests.
///
/// Text uses the fonts in the project's `assets/` folder first, then the ones
/// installed on this computer.
pub struct SkiaRasterRenderer {
    fonts: FontCollection,
    project: ProjectFonts,
    /// Which families are installed here, as asking the system is slow.
    installed: RefCell<HashMap<String, bool>>,
    /// The files that move, as they were when they were opened. `None` for one
    /// that can't be played, or a GIF with one frame.
    motions: RefCell<HashMap<PathBuf, (FileStamp, Option<Motion>)>>,
    /// Another number for each set of fonts, so what was laid out with other
    /// ones can be told apart.
    pub(crate) id: u64,
}

impl Default for SkiaRasterRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl SkiaRasterRenderer {
    /// Uses only the fonts installed on this computer. To draw a project's
    /// screens, use [`for_project`](Self::for_project).
    pub fn new() -> Self {
        Self::with_fonts(Vec::new())
    }

    /// Uses the fonts of the project in the folder `root`, and of its library,
    /// too.
    pub fn for_project(root: &std::path::Path) -> Self {
        Self::with_fonts(fonts::font_files(root, library_folder(root).as_deref()))
    }

    fn with_fonts(files: Vec<fonts::FontFile>) -> Self {
        let mut fonts = FontCollection::new();
        fonts.set_default_font_manager(FontMgr::new(), None);
        let (project, provider) = ProjectFonts::load(files);
        fonts.set_asset_font_manager(Some(provider.into()));
        static NEXT: AtomicU64 = AtomicU64::new(0);
        SkiaRasterRenderer {
            fonts,
            project,
            installed: RefCell::default(),
            motions: RefCell::default(),
            id: NEXT.fetch_add(1, Ordering::Relaxed),
        }
    }

    /// Whether a font file was added, changed or removed since they were loaded.
    /// `library` is the folder of the project's library: this reads no file, as
    /// one may have to be downloaded.
    pub fn fonts_changed(&self, root: &std::path::Path, library: Option<&std::path::Path>) -> bool {
        fonts::font_files(root, library) != self.project.files
    }

    /// Loads the project's fonts again if a font file was added, changed or
    /// removed. Returns whether one was.
    pub fn refresh_fonts(&mut self, root: &std::path::Path) -> bool {
        let files = fonts::font_files(root, library_folder(root).as_deref());
        let changed = files != self.project.files;
        if changed {
            *self = Self::with_fonts(files);
        }
        changed
    }

    /// The font families that come with the project, by name.
    pub fn project_fonts(&self) -> impl Iterator<Item = &ProjectFont> {
        self.project.iter()
    }

    /// The families installed on this computer, sorted, without the system's
    /// hidden ones and the ones the project has itself.
    pub fn installed_families(&self) -> Vec<String> {
        let mut names: Vec<String> = FontMgr::new()
            .family_names()
            .filter(|n| !n.is_empty() && !n.starts_with(['.', '@']))
            .filter(|n| self.project.get(n).is_none())
            .collect();
        names.sort_by_key(|n| n.to_lowercase());
        names.dedup();
        names
    }

    /// What `family` comes in, from the project's files if they have it, or
    /// `None` when it can't be found.
    pub fn font_styles(&self, family: &str) -> Option<FontStyles> {
        if let Some(own) = self.project.get(family) {
            return Some(own.styles.clone());
        }
        let mut set = FontMgr::new().match_family(fonts::installed_name(family));
        let mut styles = FontStyles::default();
        for i in 0..set.count() {
            styles.add(set.style(i).0);
        }
        (set.count() > 0).then_some(styles)
    }

    fn paragraph(&self, text: &ResolvedText, wide: bool) -> textlayout::Paragraph {
        let mut pstyle = ParagraphStyle::new();
        pstyle.set_text_direction(if text.right_to_left {
            textlayout::TextDirection::RTL
        } else {
            textlayout::TextDirection::LTR
        });
        // `Start` and `End` follow the direction.
        pstyle.set_text_align(match text.align {
            TextAlign::Start => textlayout::TextAlign::Start,
            TextAlign::Center => textlayout::TextAlign::Center,
            TextAlign::End => textlayout::TextAlign::End,
        });
        let mut builder = ParagraphBuilder::new(&pstyle, &self.fonts);
        // An empty text is still one line tall.
        let whole = text.look(&text.content, None);
        builder.push_style(&self.text_style(&whole, text.line_height, wide));
        for run in text.runs() {
            if run.span.is_none() {
                builder.add_text(run.text);
                continue;
            }
            builder.push_style(&self.text_style(&run, text.line_height, wide));
            builder.add_text(run.text);
            builder.pop();
        }
        builder.build()
    }

    fn text_style(&self, text: &TextRun, line_height: f64, wide: bool) -> textlayout::TextStyle {
        let mut style = textlayout::TextStyle::new();
        let color = ink(text.color, wide);
        style.set_foreground_paint(&paint(color));
        if text.underline {
            style.set_decoration_type(textlayout::TextDecoration::UNDERLINE);
            style.set_decoration_mode(textlayout::TextDecorationMode::Gaps);
            style.set_decoration_color(c4(color).to_color());
        }
        style.set_font_size(text.font_size as f32);
        let own = self.project.get(text.font_family);
        let installed = fonts::installed_name(text.font_family);
        style.set_font_families(&[own.map_or(installed, |f| &f.family)]);
        let slant = match text.font_style {
            screens_core::model::FontStyle::Normal => Slant::Upright,
            screens_core::model::FontStyle::Italic => Slant::Italic,
        };
        let weight = Weight::from(text.font_weight.round() as i32);
        // One variable file holds every weight, so it has to be told which.
        if own.is_some_and(|f| f.styles.variable) {
            let at = [Coordinate {
                axis: Coordinate::wght,
                value: text.font_weight as f32,
            }];
            let position = VariationPosition { coordinates: &at };
            style.set_font_arguments(&FontArguments::new().set_variation_design_position(position));
        }
        style.set_font_style(FontStyle::new(weight, Width::NORMAL, slant));
        style.set_height_override(true);
        style.set_height(line_height as f32);
        style
    }

    /// A text's lines as they are drawn in a box `width` wide, and how far to
    /// the right of the box's left edge they go.
    fn laid_out(
        &self,
        text: &ResolvedText,
        width: f64,
        wide: bool,
    ) -> (textlayout::Paragraph, f32) {
        let mut para = self.paragraph(text, wide);
        let width = width as f32;
        if text.wrap {
            para.layout(width);
            return (para, 0.0);
        }
        para.layout(f32::INFINITY);
        let natural = para.max_intrinsic_width().ceil() + 1.0;
        let room = natural.max(width);
        para.layout(room);
        // The spare point goes on the side lines end at.
        let x = if text.right_to_left {
            width - room
        } else {
            0.0
        };
        (para, x)
    }

    /// Paints one screen at the canvas's current transform: its background,
    /// then its contents clipped to its bounds. The raster and Metal paths both
    /// use this, so the canvas and exported PNGs match.
    ///
    /// On a wide-gamut canvas (such as the Display P3 Metal surface) colors
    /// are drawn as authored; on an sRGB one, colors outside sRGB are
    /// gamut-mapped the way browsers do instead of being clipped.
    pub fn paint_screen(
        &self,
        canvas: &skia_safe::Canvas,
        list: &DisplayList,
        assets_root: &std::path::Path,
    ) {
        self.paint_screen_as(canvas, list, assets_root, is_wide(canvas));
    }

    /// [`paint_screen`](Self::paint_screen), for a recording, which can't tell
    /// whether the canvas it will be played on is `wide`.
    pub(crate) fn paint_screen_as(
        &self,
        canvas: &skia_safe::Canvas,
        list: &DisplayList,
        assets_root: &std::path::Path,
        wide: bool,
    ) {
        self.paint_background(canvas, list, wide);
        self.paint_part(canvas, list, &[], &list.ops, assets_root, wide);
    }

    pub(crate) fn paint_background(
        &self,
        canvas: &skia_safe::Canvas,
        list: &DisplayList,
        wide: bool,
    ) {
        let bounds = skia_safe::Rect::from_wh(list.width as f32, list.height as f32);
        canvas.save();
        canvas.clip_rect(bounds, ClipOp::Intersect, true);
        canvas.draw_rect(bounds, &paint(ink(list.background, wide)));
        canvas.restore();
    }

    /// Paints some of a screen's `ops`, cut off at its edges and by `clips`,
    /// the clips around the first one. For a canvas that draws a screen in
    /// parts, as the ones that move are drawn anew each time.
    pub(crate) fn paint_part<'a>(
        &self,
        canvas: &skia_safe::Canvas,
        list: &DisplayList,
        clips: &[DrawOp],
        ops: impl IntoIterator<Item = &'a DrawOp>,
        assets_root: &std::path::Path,
        wide: bool,
    ) {
        let bounds = skia_safe::Rect::from_wh(list.width as f32, list.height as f32);
        let before = canvas.save();
        canvas.clip_rect(bounds, ClipOp::Intersect, true);
        let opts = RenderOptions {
            scale: 1.0,
            assets_root: assets_root.to_path_buf(),
        };
        self.draw_ops(canvas, clips, &opts, wide);
        self.draw_ops(canvas, ops, &opts, wide);
        // With the clips that are still open.
        canvas.restore_to_count(before);
    }

    /// Runs `f` with a file that moves. `None` when the file doesn't.
    fn with_motion<R>(
        &self,
        file: &std::path::Path,
        f: impl FnOnce(&mut Motion) -> R,
    ) -> Option<R> {
        MotionFormat::of(file.to_str()?)?;
        let now = stamp(file);
        let mut motions = self.motions.borrow_mut();
        let known = motions.get(file).is_some_and(|(at, _)| *at == now);
        if !known {
            motions.insert(file.to_owned(), (now, Motion::open(file, &self.fonts)));
        }
        motions.get_mut(file)?.1.as_mut().map(f)
    }

    /// What there is to know about an image file that moves: `None` for one that
    /// doesn't, or can't be read.
    pub fn motion(&self, file: &std::path::Path) -> Option<MotionInfo> {
        self.with_motion(file, |m| MotionInfo {
            duration: m.duration,
            width: m.size.0,
            height: m.size.1,
            still: m.default_still(),
        })
    }

    /// The frame shown where nothing moves, for a layer of `size` pixels.
    fn still_frame(
        &self,
        file: &std::path::Path,
        at: Option<f64>,
        size: (f64, f64),
    ) -> Option<Image> {
        self.with_motion(file, |m| m.frame(at.unwrap_or(m.default_still()), size))?
    }

    /// Whether an image still moves `time` seconds after it started.
    pub(crate) fn goes_on(&self, op: &DrawOp, assets_root: &std::path::Path, time: f64) -> bool {
        let DrawOp::Image { src, playback, .. } = op else {
            return false;
        };
        let repeat = playback.repeat.unwrap_or(true);
        self.with_motion(&assets_root.join(src), |m| {
            motion::position(time, m.duration, repeat).1
        }) == Some(true)
    }

    /// Draws an image that moves as it is `time` seconds after it started, cut
    /// off by `clips`. Returns the time from which it looks different, if it goes on
    /// moving.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn paint_motion(
        &self,
        canvas: &skia_safe::Canvas,
        list: &DisplayList,
        clips: &[DrawOp],
        op: &DrawOp,
        assets_root: &std::path::Path,
        wide: bool,
        time: f64,
    ) -> Option<f64> {
        let DrawOp::Image {
            node,
            rect,
            radius,
            src,
            playback,
            opacity,
            flipped,
        } = op
        else {
            return None;
        };
        let file = assets_root.join(src);
        let repeat = playback.repeat.unwrap_or(true);
        let (at, next) = self.with_motion(&file, |m| {
            let (at, moving) = motion::position(time, m.duration, repeat);
            (at, moving.then(|| time + m.next_in(at)))
        })?;
        let now = DrawOp::Image {
            node: node.clone(),
            rect: *rect,
            radius: *radius,
            src: src.clone(),
            playback: Playback {
                still: Some(at),
                ..*playback
            },
            opacity: *opacity,
            flipped: *flipped,
        };
        self.paint_part(canvas, list, clips, [&now], assets_root, wide);
        next
    }

    /// Paints what the canvas shows around a screen: the paths that go past its
    /// edges. Call it before [`paint_screen`](Self::paint_screen), which paints
    /// the part inside. Exports leave it out.
    ///
    /// Colors are picked for the screen, not for the `pasteboard` around it, so
    /// a path that would get lost there has a contrasting `keyline`, given in
    /// document points, around it.
    pub fn paint_beyond_edges(
        &self,
        canvas: &skia_safe::Canvas,
        list: &DisplayList,
        pasteboard: Color,
        keyline: f64,
    ) {
        canvas.save();
        if list.background.a < 1.0 {
            // Nothing covers what is painted here, so it would show twice.
            let bounds = skia_safe::Rect::from_wh(list.width as f32, list.height as f32);
            canvas.clip_rect(bounds, ClipOp::Difference, true);
        }
        let opts = RenderOptions::default();
        let wide = is_wide(canvas);
        for op in list.beyond_edges() {
            if let DrawOp::Path {
                path,
                fill_rule,
                fill,
                stroke,
                ..
            } = op
            {
                let seen =
                    |c: Color| contrast_ratio(c.over(pasteboard), pasteboard) >= MIN_CONTRAST;
                let edge = stroke.map(|s| s.color);
                if !fill.is_some_and(seen) && !edge.is_some_and(seen) {
                    let color = [Color::WHITE, Color::BLACK]
                        .into_iter()
                        .max_by(|a, b| {
                            contrast_ratio(*a, pasteboard)
                                .total_cmp(&contrast_ratio(*b, pasteboard))
                        })
                        .unwrap_or(Color::WHITE);
                    let line = PathStroke {
                        color,
                        width: stroke.map_or(0.0, |s| s.width) + 2.0 * keyline,
                        cap: stroke.map_or(StrokeCap::Round, |s| s.cap),
                        join: stroke.map_or(StrokeJoin::Round, |s| s.join),
                    };
                    canvas.draw_path(&sk_path(path, *fill_rule), &stroke_paint(&line, wide));
                }
            }
            self.draw_ops(canvas, [op], &opts, wide);
        }
        canvas.restore();
    }

    /// [`Renderer::render_png`], for callers that share the renderer.
    pub fn png(&self, list: &DisplayList, opts: &RenderOptions) -> Result<Vec<u8>, RenderError> {
        let w = (list.width as f32 * opts.scale).ceil() as i32;
        let h = (list.height as f32 * opts.scale).ceil() as i32;
        let mut surface = surfaces::raster_n32_premul((w, h)).ok_or(RenderError::Surface(w, h))?;
        let canvas = surface.canvas();
        canvas.clear(Color4f::new(0.0, 0.0, 0.0, 0.0));
        canvas.scale((opts.scale, opts.scale));
        self.paint_screen(canvas, list, &opts.assets_root);
        let image = surface.image_snapshot();
        let data = image
            .encode(None, EncodedImageFormat::PNG, None)
            .ok_or(RenderError::Encode)?;
        Ok(data.as_bytes().to_vec())
    }

    fn draw_ops<'a>(
        &self,
        canvas: &skia_safe::Canvas,
        ops: impl IntoIterator<Item = &'a DrawOp>,
        opts: &RenderOptions,
        wide: bool,
    ) {
        for op in ops {
            match op {
                DrawOp::Shape {
                    rect,
                    radius,
                    ellipse,
                    fill,
                    stroke,
                    ..
                } => {
                    if let Some(fill) = fill {
                        let paint = paint(ink(*fill, wide));
                        shape(canvas, sk_rect(rect), *radius, *ellipse, &paint);
                    }
                    if let Some((color, width)) = stroke {
                        // Strokes sit inside the shape's bounds, as in most design tools.
                        let mut p = paint(ink(*color, wide));
                        p.set_style(PaintStyle::Stroke);
                        p.set_stroke_width(*width as f32);
                        let half = *width as f32 / 2.0;
                        let r = sk_rect(rect).with_inset((half, half));
                        shape(canvas, r, (*radius - *width / 2.0).max(0.0), *ellipse, &p);
                    }
                }
                DrawOp::Path {
                    path,
                    fill_rule,
                    fill,
                    stroke,
                    ..
                } => {
                    let path = sk_path(path, *fill_rule);
                    if let Some(fill) = fill {
                        canvas.draw_path(&path, &paint(ink(*fill, wide)));
                    }
                    if let Some(stroke) = stroke {
                        canvas.draw_path(&path, &stroke_paint(stroke, wide));
                    }
                }
                DrawOp::Text { rect, text, .. } => {
                    let (para, x) = self.laid_out(text, rect.w, wide);
                    para.paint(canvas, (rect.x as f32 + x, rect.y as f32));
                }
                DrawOp::Image {
                    rect,
                    radius,
                    src,
                    playback,
                    opacity,
                    flipped,
                    ..
                } => {
                    let r = sk_rect(rect);
                    let file = opts.assets_root.join(src);
                    let image = self
                        .still_frame(&file, playback.still, pixels(canvas, r))
                        .or_else(|| {
                            let bytes = std::fs::read(&file).ok()?;
                            Image::from_encoded(Data::new_copy(&bytes))
                        });
                    match image {
                        Some(img) => {
                            canvas.save();
                            canvas.clip_rrect(
                                RRect::new_rect_xy(r, *radius as f32, *radius as f32),
                                ClipOp::Intersect,
                                true,
                            );
                            if *flipped {
                                canvas.translate((r.left + r.right, 0.0));
                                canvas.scale((-1.0, 1.0));
                            }
                            let mut p = Paint::default();
                            p.set_anti_alias(true);
                            p.set_alpha_f(*opacity);
                            // Smoothly, as files are usually larger than their layer.
                            let smooth =
                                SamplingOptions::new(FilterMode::Linear, MipmapMode::Linear);
                            canvas.draw_image_rect_with_sampling_options(&img, None, r, smooth, &p);
                            canvas.restore();
                        }
                        None => {
                            let mut p = paint(Color::MISSING);
                            p.set_style(PaintStyle::Stroke);
                            p.set_stroke_width(2.0);
                            canvas.draw_rect(r, &p);
                            canvas.draw_line((r.left, r.top), (r.right, r.bottom), &p);
                            canvas.draw_line((r.right, r.top), (r.left, r.bottom), &p);
                        }
                    }
                }
                DrawOp::PushClip { rect, radius } => {
                    canvas.save();
                    canvas.clip_rrect(
                        RRect::new_rect_xy(sk_rect(rect), *radius as f32, *radius as f32),
                        ClipOp::Intersect,
                        true,
                    );
                }
                DrawOp::PopClip => {
                    canvas.restore();
                }
            }
        }
    }
}

impl Renderer for SkiaRasterRenderer {
    fn render_png(
        &mut self,
        list: &DisplayList,
        opts: &RenderOptions,
    ) -> Result<Vec<u8>, RenderError> {
        self.png(list, opts)
    }
}

/// Measures with the same fonts and shaping the renderer draws with, so auto
/// layout and pixels agree.
impl TextMeasurer for SkiaRasterRenderer {
    fn still(&self, file: &std::path::Path, at: Option<f64>, size: (f64, f64)) -> Option<Vec<u8>> {
        // Sharp enough for a Retina display, as an SVG can be shown at any size.
        let frame = self.still_frame(file, at, (size.0 * 2.0, size.1 * 2.0))?;
        let png = frame.encode(None, EncodedImageFormat::PNG, None)?;
        Some(png.as_bytes().to_vec())
    }

    fn measure(&self, text: &ResolvedText, max_width: Option<f64>) -> (f64, f64) {
        let mut para = self.paragraph(text, false);
        match max_width {
            None => {
                para.layout(f32::INFINITY);
                (
                    para.max_intrinsic_width().ceil() as f64,
                    para.height().ceil() as f64,
                )
            }
            Some(w) => {
                para.layout(w as f32);
                (
                    para.longest_line().ceil().min(w as f32) as f64,
                    para.height().ceil() as f64,
                )
            }
        }
    }

    fn has_font(&self, family: &str) -> bool {
        if self.project.get(family).is_some() {
            return true;
        }
        let mut installed = self.installed.borrow_mut();
        *installed.entry(family.to_owned()).or_insert_with(|| {
            FontMgr::new()
                .match_family(fonts::installed_name(family))
                .count()
                > 0
        })
    }

    fn fit(&self, text: &ResolvedText, width: f64, ink: bool) -> Option<TextFit> {
        let (mut para, x) = self.laid_out(text, width, false);
        // Languages written without spaces wrap between any two letters, so it is
        // only broken when it is wider than a whole line. That is measured with
        // room for it: once split, Skia leaves the last letter out.
        let broken = text
            .wrap
            .then(|| broken_word(&para, &text.content))
            .flatten()
            .filter(|_| {
                let (whole, _) = self.laid_out(text, f64::from(f32::MAX), false);
                whole.min_intrinsic_width() > width as f32
            });
        Some(TextFit {
            width: para.longest_line().into(),
            height: para.height().into(),
            ink: ink.then(|| ink_bounds(&mut para)).flatten().map(|r| Rect {
                x: r.x + f64::from(x),
                ..r
            }),
            broken,
        })
    }

    fn places(&self, text: &ResolvedText, width: f64, part: Range<usize>) -> Vec<Rect> {
        let (para, x) = self.laid_out(text, width, false);
        // Skia counts these in UTF-16.
        let units = |to: usize| text.content[..to].encode_utf16().count();
        let on_line = |line: usize| {
            // Without the space that a line ends with.
            let whole = para.get_actual_text_range(line, false);
            let (start, end) = (whole.start.max(part.start), whole.end.min(part.end));
            let ends = [start, end].map(|at| text.content.is_char_boundary(at));
            if start >= end || ends != [true, true] {
                return None;
            }
            let boxes = para.get_rects_for_range(
                units(start)..units(end),
                textlayout::RectHeightStyle::Max,
                textlayout::RectWidthStyle::Tight,
            );
            // Words in several styles have a box each; people see one link.
            let all = boxes.into_iter().map(|b| b.rect);
            all.reduce(skia_safe::Rect::join2)
        };
        let rect = |r: skia_safe::Rect| Rect {
            x: f64::from(r.left + x),
            y: r.top.into(),
            w: r.width().into(),
            h: r.height().into(),
        };
        let lines = 0..para.line_number();
        lines.filter_map(on_line).map(rect).collect()
    }
}

/// What the letters of a laid out paragraph cover.
fn ink_bounds(para: &mut textlayout::Paragraph) -> Option<Rect> {
    // Bounds are padded to whole pixels, too much at the size of most text,
    // so they are taken from large letters and scaled down.
    const LARGE: f32 = 1000.0;
    let mut ink: Option<skia_safe::Rect> = None;
    para.visit(|_, run| {
        let Some(run) = run else { return };
        let Some(font) = run.font().with_size(LARGE) else {
            return;
        };
        let scale = run.font().size() / LARGE;
        let mut bounds = vec![skia_safe::Rect::default(); run.count()];
        font.get_bounds(run.glyphs(), &mut bounds, None);
        for (at, b) in run.positions().iter().zip(bounds) {
            if !b.is_empty() {
                let (w, h) = (b.width() * scale, b.height() * scale);
                let glyph = skia_safe::Rect::from_xywh(b.left * scale, b.top * scale, w, h)
                    .with_offset(run.origin() + *at);
                ink = Some(ink.map_or(glyph, |i| skia_safe::Rect::join2(i, glyph)));
            }
        }
    });
    ink.map(|r| Rect {
        x: r.left.into(),
        y: r.top.into(),
        w: r.width().into(),
        h: r.height().into(),
    })
}

/// The first word with a line end in it, and how many line ends are inside
/// words. Between two letters or digits only: a line may end after a hyphen.
fn broken_word(para: &textlayout::Paragraph, content: &str) -> Option<BrokenWord> {
    let mut word = None;
    let mut breaks = 0;
    for line in 1..para.line_number() {
        let at = para.get_actual_text_range(line, true).start;
        let Some((before, after)) = content.split_at_checked(at) else {
            continue;
        };
        let inside = before.ends_with(char::is_alphanumeric)
            && after.starts_with(|c: char| c.is_alphanumeric());
        if inside {
            breaks += 1;
            word.get_or_insert_with(|| {
                let start = before.rsplit(char::is_whitespace).next();
                let end = after.split(char::is_whitespace).next();
                [start, end].into_iter().flatten().collect::<String>()
            });
        }
    }
    word.map(|word| BrokenWord { word, breaks })
}

/// Combines shapes with Skia's path operations.
impl PathOps for SkiaRasterRenderer {
    fn combine(
        &self,
        op: BooleanOp,
        shapes: &[(PathData, FillRule)],
    ) -> Option<(PathData, FillRule)> {
        let op = match op {
            BooleanOp::Union => PathOp::Union,
            BooleanOp::Subtract => PathOp::Difference,
            BooleanOp::Intersect => PathOp::Intersect,
            BooleanOp::Exclude => PathOp::XOR,
        };
        let mut paths = shapes.iter().map(|(p, rule)| sk_path(p, *rule));
        let first = paths.next()?;
        let out = paths.try_fold(first, |a, b| a.op(&b, op))?;
        // Nonzero is the default, so most results need no `fillRule`.
        let out = out.as_winding().unwrap_or(out);
        let rule = match out.fill_type() {
            PathFillType::EvenOdd => FillRule::Evenodd,
            _ => FillRule::Nonzero,
        };
        Some((from_sk_path(&out), rule))
    }
}

fn sk_path(path: &PathData, rule: FillRule) -> Path {
    let pt = |p: Point| (p.x as f32, p.y as f32);
    let mut b = PathBuilder::new_with_fill_type(match rule {
        FillRule::Nonzero => PathFillType::Winding,
        FillRule::Evenodd => PathFillType::EvenOdd,
    });
    for s in &path.subpaths {
        let Some(first) = s.anchors.first() else {
            continue;
        };
        b.move_to(pt(first.point()));
        let ends = s.anchors.iter().skip(1);
        for (from, to) in s.anchors.iter().zip(ends.chain(s.closed.then_some(first))) {
            match (from.after, to.before) {
                (None, None) => b.line_to(pt(to.point())),
                (out, into) => b.cubic_to(
                    pt(out.unwrap_or(from.point())),
                    pt(into.unwrap_or(to.point())),
                    pt(to.point()),
                ),
            };
        }
        if s.closed {
            b.close();
        }
    }
    b.detach()
}

/// Skia's path as anchors, by way of the path data it stands for.
fn from_sk_path(path: &Path) -> PathData {
    let mut subpaths: Vec<Subpath> = Vec::new();
    let mut points = path
        .points()
        .iter()
        .map(|p| Point::new(p.x.into(), p.y.into()));
    let mut next = || points.next().unwrap_or_default();
    let mut weights = path.conic_weights().iter();
    let curve = |subpaths: &mut Vec<Subpath>, a: Point, b: Point, to: Point| {
        if let Some(s) = subpaths.last_mut() {
            if let Some(from) = s.anchors.last_mut() {
                from.after = Some(a);
            }
            s.anchors.push(Anchor {
                before: Some(b),
                ..Anchor::corner(to)
            });
        }
    };
    let last = |subpaths: &[Subpath]| {
        let anchor = subpaths.last().and_then(|s| s.anchors.last());
        anchor.map(Anchor::point).unwrap_or_default()
    };
    let toward = |from: Point, to: Point, k: f64| {
        Point::new(from.x + (to.x - from.x) * k, from.y + (to.y - from.y) * k)
    };
    for verb in path.verbs() {
        match verb {
            PathVerb::Move => subpaths.push(Subpath {
                anchors: vec![Anchor::corner(next())],
                closed: false,
            }),
            PathVerb::Line => {
                let to = next();
                if let Some(s) = subpaths.last_mut() {
                    s.anchors.push(Anchor::corner(to));
                }
            }
            PathVerb::Quad | PathVerb::Conic => {
                let (from, q, to) = (last(&subpaths), next(), next());
                // A quadratic is a conic of weight 1. Nothing here makes other
                // conics, and this is close for the ones arcs have.
                let w = match verb {
                    PathVerb::Conic => f64::from(*weights.next().unwrap_or(&1.0)),
                    _ => 1.0,
                };
                let k = 4.0 * w / (3.0 * (1.0 + w));
                curve(&mut subpaths, toward(from, q, k), toward(to, q, k), to);
            }
            PathVerb::Cubic => {
                let (a, b, to) = (next(), next(), next());
                curve(&mut subpaths, a, b, to);
            }
            PathVerb::Close => {
                if let Some(s) = subpaths.last_mut() {
                    s.closed = true;
                }
            }
        }
    }
    let path = PathData { subpaths };
    // Reading it back tidies the ends of closed outlines.
    PathData::parse(&path.to_d()).unwrap_or_default()
}

fn stroke_paint(s: &PathStroke, wide: bool) -> Paint {
    let mut p = paint(ink(s.color, wide));
    p.set_style(PaintStyle::Stroke);
    p.set_stroke_width(s.width as f32);
    p.set_stroke_cap(match s.cap {
        StrokeCap::Butt => PaintCap::Butt,
        StrokeCap::Round => PaintCap::Round,
        StrokeCap::Square => PaintCap::Square,
    });
    p.set_stroke_join(match s.join {
        StrokeJoin::Miter => PaintJoin::Miter,
        StrokeJoin::Round => PaintJoin::Round,
        StrokeJoin::Bevel => PaintJoin::Bevel,
    });
    p
}

pub mod canvas;
pub mod cpu;
#[cfg(all(windows, feature = "d3d"))]
pub mod d3d;
pub mod export;
mod fonts;
mod motion;

#[cfg(all(any(target_os = "macos", target_os = "ios"), feature = "metal"))]
pub mod metal;

/// The color to draw on a canvas: as authored when the canvas is wide-gamut,
/// otherwise mapped into sRGB.
fn ink(c: Color, wide: bool) -> Color {
    if wide { c } else { c.to_srgb_gamut() }
}

/// Extended sRGB, as the core stores colors. Skia reads a `Color4f` with no
/// color space as sRGB and converts it to the surface's space unclamped, so
/// Display P3 colors reach a P3 surface intact.
pub(crate) fn c4(c: Color) -> Color4f {
    Color4f::new(c.r, c.g, c.b, c.a)
}

pub(crate) fn paint(c: Color) -> Paint {
    let mut p = Paint::new(c4(c), None);
    p.set_anti_alias(true);
    p
}

/// What WCAG 2.2 asks of graphics against what is next to them (1.4.11).
const MIN_CONTRAST: f64 = 3.0;

/// Whether the canvas can show colors outside sRGB.
fn is_wide(canvas: &skia_safe::Canvas) -> bool {
    canvas
        .image_info()
        .color_space()
        .is_some_and(|cs| !cs.is_srgb())
}

/// The size of `r` in pixels of the canvas, however it is zoomed.
fn pixels(canvas: &skia_safe::Canvas, r: skia_safe::Rect) -> (f64, f64) {
    let m = canvas.local_to_device_as_3x3();
    let across = m.map_vector((r.width(), 0.0)).length();
    let down = m.map_vector((0.0, r.height())).length();
    (f64::from(across), f64::from(down))
}

/// Changes when a file does.
pub(crate) type FileStamp = Option<(u64, SystemTime)>;

pub(crate) fn stamp(file: &std::path::Path) -> FileStamp {
    let meta = std::fs::metadata(file).ok()?;
    Some((meta.len(), meta.modified().ok()?))
}

/// An image file that moves.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct MotionInfo {
    /// How long it plays, in seconds.
    pub duration: f64,
    /// The size it was made at.
    pub width: f64,
    pub height: f64,
    /// The time, in seconds, of the frame shown where nothing moves, unless the
    /// layer says another one.
    pub still: f64,
}

fn sk_rect(r: &Rect) -> skia_safe::Rect {
    skia_safe::Rect::from_xywh(r.x as f32, r.y as f32, r.w as f32, r.h as f32)
}

fn shape(canvas: &skia_safe::Canvas, r: skia_safe::Rect, radius: f64, ellipse: bool, p: &Paint) {
    if ellipse {
        canvas.draw_oval(r, p);
    } else if radius > 0.0 {
        canvas.draw_rrect(RRect::new_rect_xy(r, radius as f32, radius as f32), p);
    } else {
        canvas.draw_rect(r, p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skia_safe::{AlphaType, ColorSpace, ColorType, ImageInfo, named_gamut, named_transfer_fn};

    /// A 4x4 screen filled with `color`, painted on a surface in `space`;
    /// returns the top-left pixel as RGBA8.
    fn pixel(color: &str, space: Option<ColorSpace>) -> [u8; 4] {
        let list = DisplayList {
            width: 4.0,
            height: 4.0,
            background: Color::parse(color).unwrap(),
            ops: vec![],
        };
        let info = ImageInfo::new((4, 4), ColorType::RGBA8888, AlphaType::Premul, space);
        let mut surface = surfaces::raster(&info, None, None).unwrap();
        SkiaRasterRenderer::new().paint_screen(surface.canvas(), &list, std::path::Path::new("."));
        let mut px = [0u8; 64];
        assert!(surface.read_pixels(&info, &mut px, 16, (0, 0)));
        [px[0], px[1], px[2], px[3]]
    }

    #[test]
    fn wide_gamut_colors_reach_a_p3_surface_intact() {
        let p3 = ColorSpace::new_rgb(&named_transfer_fn::SRGB, &named_gamut::DISPLAY_P3);
        assert_eq!(
            pixel("color(display-p3 1 0 0)", p3.clone()),
            [255, 0, 0, 255]
        );
        // sRGB colors are converted into P3 rather than reinterpreted.
        let [r, g, b, _] = pixel("#ff0000", p3);
        assert!(r < 245 && g > 40 && b > 20, "{r} {g} {b}");
    }

    #[test]
    fn srgb_surfaces_get_gamut_mapped_colors() {
        let want = Color::parse("color(display-p3 1 0 0)").unwrap().to_hex();
        let [r, g, b, a] = pixel("color(display-p3 1 0 0)", None);
        assert_eq!(format!("#{r:02x}{g:02x}{b:02x}"), want);
        assert_eq!(a, 255);
        assert_eq!(
            pixel("oklch(0.62796 0.25768 29.2339)", None),
            [255, 0, 0, 255]
        );
    }

    #[test]
    fn paths_past_the_edges_show_on_the_canvas_but_not_in_exports() {
        // A line from x = 2 to x = 8 across a 4-point-wide screen.
        let list = |background: Color| DisplayList {
            width: 4.0,
            height: 4.0,
            background,
            ops: vec![DrawOp::Path {
                node: "line".into(),
                path: PathData::parse("M2 2 L8 2").unwrap(),
                fill_rule: FillRule::Nonzero,
                fill: None,
                stroke: Some(PathStroke {
                    color: Color::rgb(1.0, 0.0, 0.0).with_alpha_mul(0.8),
                    width: 2.0,
                    cap: Default::default(),
                    join: Default::default(),
                }),
            }],
        };
        let alpha = |list: &DisplayList, beyond: bool, x: i32| {
            let info = ImageInfo::new((10, 4), ColorType::RGBA8888, AlphaType::Premul, None);
            let mut surface = surfaces::raster(&info, None, None).unwrap();
            let r = SkiaRasterRenderer::new();
            if beyond {
                r.paint_beyond_edges(surface.canvas(), list, Color::WHITE, 0.5);
            }
            r.paint_screen(surface.canvas(), list, std::path::Path::new("."));
            let mut px = [0u8; 160];
            assert!(surface.read_pixels(&info, &mut px, 40, (0, 0)));
            px[(40 + x * 4 + 3) as usize]
        };
        let clear = list(Color::TRANSPARENT);
        assert_eq!(alpha(&clear, false, 6), 0);
        let inside = alpha(&clear, false, 3);
        // Painted once on both sides of the edge.
        assert_eq!(alpha(&clear, true, 3), inside);
        assert_eq!(alpha(&clear, true, 6), inside);
        assert_eq!(alpha(&list(Color::WHITE), true, 6), inside);
    }

    #[test]
    fn a_path_the_pasteboard_would_hide_gets_a_keyline() {
        // The line covers y = 4 to 6; the keyline adds a point on each side.
        let above = |ink: Color, pasteboard: Color| {
            let list = DisplayList {
                width: 2.0,
                height: 10.0,
                background: Color::WHITE,
                ops: vec![DrawOp::Path {
                    node: "line".into(),
                    path: PathData::parse("M0 5 L10 5").unwrap(),
                    fill_rule: FillRule::Nonzero,
                    fill: None,
                    stroke: Some(PathStroke {
                        color: ink,
                        width: 2.0,
                        cap: Default::default(),
                        join: Default::default(),
                    }),
                }],
            };
            let info = ImageInfo::new((10, 10), ColorType::RGBA8888, AlphaType::Premul, None);
            let mut surface = surfaces::raster(&info, None, None).unwrap();
            surface.canvas().clear(c4(pasteboard));
            SkiaRasterRenderer::new().paint_beyond_edges(surface.canvas(), &list, pasteboard, 1.0);
            let mut px = [0u8; 400];
            assert!(surface.read_pixels(&info, &mut px, 40, (0, 0)));
            px[3 * 40 + 5 * 4]
        };
        assert_eq!(above(Color::BLACK, Color::BLACK), 255);
        assert_eq!(above(Color::WHITE, Color::BLACK), 0);
        assert_eq!(above(Color::WHITE, Color::WHITE), 0);
    }

    /// The first and last column with ink, for "ab" 40 points wide in a box
    /// from 20 to 220. The test font leaves 2 points on each side.
    fn ink_columns(align: TextAlign, right_to_left: bool, w: f64) -> (usize, usize) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("assets")).unwrap();
        let font = include_bytes!("../tests/fixtures/ScreensTest.ttf");
        std::fs::write(dir.path().join("assets/ScreensTest.ttf"), font).unwrap();
        let text = ResolvedText {
            content: "ab".into(),
            font_family: "Screens Test".into(),
            font_size: 20.0,
            font_weight: 400.0,
            font_style: Default::default(),
            line_height: 1.0,
            color: Color::BLACK,
            align,
            wrap: false,
            right_to_left,
            underline: false,
            spans: Vec::new(),
        };
        let rect = Rect {
            x: 20.0,
            y: 0.0,
            w,
            h: 20.0,
        };
        let node = "t".to_owned();
        let list = DisplayList {
            width: 240.0,
            height: 20.0,
            background: Color::WHITE,
            ops: vec![DrawOp::Text { node, rect, text }],
        };
        let info = ImageInfo::new((240, 20), ColorType::RGBA8888, AlphaType::Premul, None);
        let mut surface = surfaces::raster(&info, None, None).unwrap();
        SkiaRasterRenderer::for_project(dir.path()).paint_screen(
            surface.canvas(),
            &list,
            dir.path(),
        );
        let mut px = vec![0u8; 240 * 20 * 4];
        assert!(surface.read_pixels(&info, &mut px, 240 * 4, (0, 0)));
        let dark = |x: &usize| (0..20).any(|y| px[(y * 240 + x) * 4] < 128);
        let columns: Vec<usize> = (0..240).filter(dark).collect();
        (columns[0], columns[columns.len() - 1] + 1)
    }

    #[test]
    fn text_starts_at_the_right_when_it_runs_right_to_left() {
        use TextAlign::{End, Start};
        assert_eq!(ink_columns(Start, false, 200.0), (22, 58));
        assert_eq!(ink_columns(End, false, 200.0), (182, 218));
        assert_eq!(ink_columns(Start, true, 200.0), (182, 218));
        assert_eq!(ink_columns(End, true, 200.0), (22, 58));
        // A box that hugs its text has it in the same place either way.
        assert_eq!(ink_columns(Start, false, 40.0), (22, 58));
        assert_eq!(ink_columns(Start, true, 40.0), (22, 58));
    }
}
