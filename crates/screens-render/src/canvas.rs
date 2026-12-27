//! What a canvas that people pan and zoom draws: one screen, all layouts of
//! one, or every screen of a project. [`ScreenCache`] keeps the layout and the
//! drawing of each, so moving around lays nothing out again.

use crate::{FileStamp, SkiaRasterRenderer, c4, stamp};
use screens_core::breakpoints::BreakpointError;
use screens_core::display::{DisplayList, DrawOp, display_list};
use screens_core::model::{Component, Modes, Screen, StrokeJoin};
use screens_core::modes::ModeSystem;
use screens_core::project::Loaded;
use screens_core::resolve::{View, resolve_view};
use screens_core::strings::Strings;
use screens_core::{Color, Project};
use skia_safe::{Paint, Picture, PictureRecorder, RRect, Rect};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Where the document sits in the view: view point = doc point * zoom + offset.
/// `pixel_scale` is the window's backing scale (2.0 on Retina).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ViewTransform {
    pub offset_x: f64,
    pub offset_y: f64,
    pub zoom: f64,
    pub pixel_scale: f64,
}

/// A screen, and where its corner is in document points.
pub type Frame = (Rc<DrawnScreen>, (f64, f64));

/// A screen laid out and recorded, ready to draw at any size.
pub struct DrawnScreen {
    list: DisplayList,
    /// In painting order.
    parts: Vec<Part>,
    /// Drawn for a canvas with more colors than sRGB.
    wide: bool,
    /// The project's folder.
    root: PathBuf,
    /// The screen, and the paths that go past its edges.
    reach: Rect,
    /// The image files in it, as they were when it was recorded.
    images: Vec<(String, FileStamp)>,
}

enum Part {
    /// What stays the same.
    Still(Picture),
    /// An image that moves, and the clips it is in, outermost first.
    Moving { op: DrawOp, clips: Vec<DrawOp> },
}

/// What [`paint`] drew.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Painted {
    /// How many screens, as those out of view are left out.
    pub screens: usize,
    /// There are images that can move, in view or not.
    pub has_motion: bool,
    /// The time from which one in view looks different, so the canvas has to be
    /// drawn again then. Before that it would look the same.
    pub next: Option<f64>,
    /// One goes on moving, in view or not.
    pub playing: bool,
}

impl DrawnScreen {
    fn new(
        list: DisplayList,
        renderer: &SkiaRasterRenderer,
        assets_root: &Path,
        wide: bool,
    ) -> Self {
        let bounds = Rect::from_wh(list.width as f32, list.height as f32);
        let mut srcs: Vec<&String> = list
            .ops
            .iter()
            .filter_map(|op| match op {
                DrawOp::Image { src, .. } => Some(src),
                _ => None,
            })
            .collect();
        srcs.sort();
        srcs.dedup();
        // Before the files are read, so one that changes meanwhile is read again.
        let images = srcs
            .into_iter()
            .map(|src| (src.clone(), stamp(&assets_root.join(src))))
            .collect();
        let parts = parts(&list, renderer, assets_root, wide);
        let mut reach = bounds;
        for op in list.beyond_edges() {
            if let DrawOp::Path {
                path,
                fill_rule,
                stroke,
                ..
            } = op
            {
                let out = stroke.map_or(0.0, |s| {
                    // Sharp corners reach up to Skia's miter limit of 4.
                    let corner = if s.join == StrokeJoin::Miter {
                        4.0
                    } else {
                        1.5
                    };
                    s.width / 2.0 * corner
                }) as f32;
                let shape = crate::sk_path(path, *fill_rule);
                reach = Rect::join2(reach, shape.bounds().with_outset((out, out)));
            }
        }
        DrawnScreen {
            list,
            parts,
            wide,
            root: assets_root.to_owned(),
            reach,
            images,
        }
    }

    fn images_unchanged(&self, root: &Path) -> bool {
        self.images
            .iter()
            .all(|(src, at)| stamp(&root.join(src)) == *at)
    }
}

/// A screen's drawing, cut at each image that moves.
fn parts(list: &DisplayList, renderer: &SkiaRasterRenderer, root: &Path, wide: bool) -> Vec<Part> {
    let bounds = Rect::from_wh(list.width as f32, list.height as f32);
    let record = |clips: &[DrawOp], ops: &[DrawOp], first: bool| {
        let mut recorder = PictureRecorder::new();
        let canvas = recorder.begin_recording(bounds, false);
        if first {
            renderer.paint_background(canvas, list, wide);
        }
        renderer.paint_part(canvas, list, clips, ops, root, wide);
        let picture = recorder.finish_recording_as_picture(None);
        Part::Still(picture.expect("a recording was started"))
    };
    let mut parts = Vec::new();
    // The clips open now, and those open where the part being cut starts.
    let (mut clips, mut around): (Vec<DrawOp>, Vec<DrawOp>) = (Vec::new(), Vec::new());
    let mut start = 0;
    for (i, op) in list.ops.iter().enumerate() {
        match op {
            DrawOp::PushClip { .. } => clips.push(op.clone()),
            DrawOp::PopClip => {
                clips.pop();
            }
            DrawOp::Image { src, .. } if renderer.motion(&root.join(src)).is_some() => {
                parts.push(record(&around, &list.ops[start..i], start == 0));
                parts.push(Part::Moving {
                    op: op.clone(),
                    clips: clips.clone(),
                });
                start = i + 1;
                around = clips.clone();
            }
            _ => {}
        }
    }
    parts.push(record(&around, &list.ops[start..], start == 0));
    parts
}

/// How a cache's screens are shown.
#[derive(PartialEq, Clone)]
struct Look {
    modes: Modes,
    locale: Option<String>,
    wide: bool,
    /// The renderer's fonts.
    fonts: u64,
}

/// Everything besides its own file that decides how a screen looks.
struct Shared {
    modes: ModeSystem,
    components: BTreeMap<String, Loaded<Component>>,
    strings: Strings,
    breakpoints: Option<String>,
    tokens: std::sync::Arc<screens_core::tokens::TokenSet>,
}

impl Shared {
    fn of(project: &Project) -> Self {
        Shared {
            modes: project.modes.clone(),
            components: project.components.clone(),
            strings: project.strings.clone(),
            breakpoints: project.manifest.breakpoints.clone(),
            tokens: project.tokens.clone(),
        }
    }

    fn matches(&self, project: &Project) -> bool {
        self.breakpoints == project.manifest.breakpoints
            && (std::sync::Arc::ptr_eq(&self.tokens, &project.tokens)
                || self.tokens == project.tokens)
            && self.modes == project.modes
            && self.strings == project.strings
            && self.components.len() == project.components.len()
            && self
                .components
                .iter()
                .all(|(id, c)| project.components.get(id).is_some_and(|p| p.doc == c.doc))
    }
}

/// The screens drawn lately, in one combination of modes, language and fonts.
/// Finds out itself which ones an edit changed.
#[derive(Default)]
pub struct ScreenCache {
    /// By screen, breakpoint and state.
    drawn: HashMap<(String, Option<String>, Option<String>), Rc<DrawnScreen>>,
    /// The documents `drawn` was made from.
    docs: HashMap<String, Screen>,
    shared: Option<Shared>,
    look: Option<Look>,
    /// The `version` the documents were last compared at.
    checked: Option<u64>,
    laid_out: usize,
}

impl ScreenCache {
    /// Starts drawing `project` in these modes and language, dropping what no
    /// longer holds. `version` must be another number whenever the project may
    /// have changed; while it is the same, nothing is compared. `wide` is for a
    /// canvas with more colors than sRGB.
    pub fn begin<'a>(
        &'a mut self,
        project: &'a Project,
        version: u64,
        renderer: &'a SkiaRasterRenderer,
        modes: &Modes,
        locale: Option<&str>,
        wide: bool,
    ) -> Drawing<'a> {
        let look = Look {
            modes: modes.clone(),
            locale: locale.map(str::to_owned),
            wide,
            fonts: renderer.id,
        };
        if self.look.as_ref() != Some(&look) {
            self.drawn.clear();
            self.look = Some(look.clone());
        }
        if self.checked != Some(version) {
            self.checked = Some(version);
            if !self.shared.as_ref().is_some_and(|s| s.matches(project)) {
                self.drawn.clear();
                self.shared = Some(Shared::of(project));
            }
            self.docs
                .retain(|id, doc| project.screen(id).is_some_and(|s| s.doc == *doc));
            let docs = &self.docs;
            self.drawn.retain(|(id, _, _), _| docs.contains_key(id));
        }
        Drawing {
            cache: self,
            project,
            renderer,
            look,
        }
    }

    /// How many times a screen was laid out, for tests.
    pub fn laid_out(&self) -> usize {
        self.laid_out
    }
}

/// One redraw's use of a [`ScreenCache`].
pub struct Drawing<'a> {
    cache: &'a mut ScreenCache,
    project: &'a Project,
    renderer: &'a SkiaRasterRenderer,
    look: Look,
}

impl Drawing<'_> {
    /// A screen at a breakpoint, or its base design for `None`, and in a
    /// designed state, or its normal design.
    pub fn screen(
        &mut self,
        id: &str,
        breakpoint: Option<&str>,
        state: Option<&str>,
    ) -> Result<Rc<DrawnScreen>, BreakpointError> {
        let key = (
            id.to_owned(),
            breakpoint.map(str::to_owned),
            state.map(str::to_owned),
        );
        let root = &self.project.root;
        if let Some(found) = self.cache.drawn.get(&key)
            && found.images_unchanged(root)
        {
            return Ok(found.clone());
        }
        let Look {
            modes,
            locale,
            wide,
            ..
        } = &self.look;
        let view = View {
            breakpoint,
            state,
            modes: modes.clone(),
            locale: locale.as_deref(),
            ..View::default()
        };
        let (resolved, _) = resolve_view(self.project, id, &view, self.renderer)?;
        let list = display_list(&resolved);
        let drawn = Rc::new(DrawnScreen::new(list, self.renderer, root, *wide));
        self.cache.laid_out += 1;
        if let Some(loaded) = self.project.screen(id) {
            self.cache.docs.insert(id.to_owned(), loaded.doc.clone());
        }
        self.cache.drawn.insert(key, drawn.clone());
        Ok(drawn)
    }

    /// Every screen, placed as [`Project::all_screens`] says.
    pub fn all_screens(&mut self) -> Result<Vec<Frame>, BreakpointError> {
        let placed = self.project.all_screens().screens;
        placed
            .into_iter()
            .map(|s| Ok((self.screen(&s.id, None, None)?, (s.x, s.y))))
            .collect()
    }
}

/// Draws the pasteboard, then each screen with its shadow, and the paths that go
/// past its edges, on a canvas of `size` pixels. Leaves out screens that are out
/// of view. Images that move are drawn as they are `time` seconds after they
/// started, or as the frame they show where nothing moves for `None`.
pub fn paint(
    canvas: &skia_safe::Canvas,
    size: (i32, i32),
    renderer: &SkiaRasterRenderer,
    frames: &[Frame],
    view: ViewTransform,
    pasteboard: Color,
    time: Option<f64>,
) -> Painted {
    canvas.clear(c4(pasteboard));
    canvas.save();
    canvas.scale((view.pixel_scale as f32, view.pixel_scale as f32));
    canvas.translate((view.offset_x as f32, view.offset_y as f32));
    canvas.scale((view.zoom as f32, view.zoom as f32));

    // Room for the shadow and keylines around a screen, which are the same size
    // on the display at any zoom.
    let around = 32.0 / view.zoom;
    let doc =
        |pixels: i32, offset: f64| (f64::from(pixels) / view.pixel_scale - offset) / view.zoom;
    let (left, right) = (doc(0, view.offset_x), doc(size.0, view.offset_x));
    let (top, bottom) = (doc(0, view.offset_y), doc(size.1, view.offset_y));
    let in_view: Vec<&Frame> = frames
        .iter()
        .filter(|(drawn, (x, y))| {
            let r = drawn.reach;
            x + f64::from(r.right) + around >= left
                && x + f64::from(r.left) - around <= right
                && y + f64::from(r.bottom) + around >= top
                && y + f64::from(r.top) - around <= bottom
        })
        .collect();

    // A soft shadow lifts each screen off the pasteboard.
    let mut shadow = Paint::new(
        c4(Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.18,
        }),
        None,
    );
    shadow.set_anti_alias(true);
    shadow.set_mask_filter(skia_safe::MaskFilter::blur(
        skia_safe::BlurStyle::Normal,
        8.0 / view.zoom as f32,
        false,
    ));
    for (drawn, (x, y)) in &in_view {
        let list = &drawn.list;
        canvas.save();
        canvas.translate((*x as f32, *y as f32));
        let bounds = Rect::from_wh(list.width as f32, list.height as f32);
        canvas.draw_rrect(
            RRect::new_rect_xy(bounds.with_offset((0.0, 4.0 / view.zoom as f32)), 2.0, 2.0),
            &shadow,
        );
        renderer.paint_beyond_edges(canvas, list, pasteboard, 1.0 / view.zoom);
        canvas.restore();
    }
    let mut next: Option<f64> = None;
    // After every screen's surroundings, so a path that reaches the next
    // screen goes behind it.
    for (drawn, (x, y)) in &in_view {
        canvas.save();
        canvas.translate((*x as f32, *y as f32));
        for part in &drawn.parts {
            match (part, time) {
                (Part::Still(picture), _) => {
                    canvas.draw_picture(picture, None, None);
                }
                (Part::Moving { op, clips }, None) => {
                    renderer.paint_part(canvas, &drawn.list, clips, [op], &drawn.root, drawn.wide);
                }
                (Part::Moving { op, clips }, Some(time)) => {
                    let (list, root, wide) = (&drawn.list, &drawn.root, drawn.wide);
                    let due = renderer.paint_motion(canvas, list, clips, op, root, wide, time);
                    next = next.into_iter().chain(due).reduce(f64::min);
                }
            }
        }
        canvas.restore();
    }
    canvas.restore();
    let moves: Vec<(&DrawnScreen, &DrawOp)> = frames
        .iter()
        .flat_map(|(drawn, _)| drawn.parts.iter().map(move |part| (&**drawn, part)))
        .filter_map(|(drawn, part)| match part {
            Part::Moving { op, .. } => Some((drawn, op)),
            Part::Still(_) => None,
        })
        .collect();
    let goes_on = |time| {
        let mut all = moves.iter();
        all.any(|(drawn, op)| renderer.goes_on(op, &drawn.root, time))
    };
    Painted {
        screens: in_view.len(),
        has_motion: !moves.is_empty(),
        next,
        playing: next.is_some() || time.is_some_and(goes_on),
    }
}
