//! Renders a [`DisplayList`] to pixels.
//!
//! [`Renderer`] is the seam between the format and the graphics backend, as
//! Figma's renderer interface is: the CLI uses Skia's CPU raster backend, the
//! Mac canvas will use Skia on Metal, and another backend (such as Vello) can
//! be added later without touching the core.

use screens_core::Color;
use screens_core::display::{DisplayList, DrawOp};
use screens_core::model::TextAlign;
use screens_core::resolve::{Rect, ResolvedText, TextMeasurer};
use skia_safe::font_style::{Slant, Weight, Width};
use skia_safe::textlayout::{self, FontCollection, ParagraphBuilder, ParagraphStyle};
use skia_safe::{
    ClipOp, Color4f, Data, EncodedImageFormat, FontMgr, FontStyle, Image, Paint, PaintStyle, RRect,
    surfaces,
};
use std::path::PathBuf;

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
pub struct SkiaRasterRenderer {
    fonts: FontCollection,
}

impl Default for SkiaRasterRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl SkiaRasterRenderer {
    pub fn new() -> Self {
        let mut fonts = FontCollection::new();
        fonts.set_default_font_manager(FontMgr::new(), None);
        SkiaRasterRenderer { fonts }
    }

    fn paragraph(&self, text: &ResolvedText, wide: bool) -> textlayout::Paragraph {
        let mut pstyle = ParagraphStyle::new();
        pstyle.set_text_align(match text.align {
            TextAlign::Start => textlayout::TextAlign::Left,
            TextAlign::Center => textlayout::TextAlign::Center,
            TextAlign::End => textlayout::TextAlign::Right,
        });
        let mut style = textlayout::TextStyle::new();
        style.set_foreground_paint(&paint(ink(text.color, wide)));
        style.set_font_size(text.font_size as f32);
        style.set_font_families(&[text.font_family.as_str()]);
        let weight = Weight::from(text.font_weight.round() as i32);
        style.set_font_style(FontStyle::new(weight, Width::NORMAL, Slant::Upright));
        style.set_height_override(true);
        style.set_height(text.line_height as f32);
        let mut builder = ParagraphBuilder::new(&pstyle, &self.fonts);
        builder.push_style(&style);
        builder.add_text(&text.content);
        builder.build()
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
        let bounds = skia_safe::Rect::from_wh(list.width as f32, list.height as f32);
        canvas.save();
        canvas.clip_rect(bounds, ClipOp::Intersect, true);
        let wide = canvas
            .image_info()
            .color_space()
            .is_some_and(|cs| !cs.is_srgb());
        canvas.draw_rect(bounds, &paint(ink(list.background, wide)));
        let opts = RenderOptions {
            scale: 1.0,
            assets_root: assets_root.to_path_buf(),
        };
        self.draw_ops(canvas, list, &opts, wide);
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

    fn draw_ops(
        &self,
        canvas: &skia_safe::Canvas,
        list: &DisplayList,
        opts: &RenderOptions,
        wide: bool,
    ) {
        for op in &list.ops {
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
                DrawOp::Text { rect, text, .. } => {
                    let mut para = self.paragraph(text, wide);
                    if text.wrap {
                        para.layout(rect.w as f32);
                    } else {
                        para.layout(f32::INFINITY);
                        let natural = para.max_intrinsic_width().ceil() + 1.0;
                        para.layout(natural.max(rect.w as f32));
                    }
                    para.paint(canvas, (rect.x as f32, rect.y as f32));
                }
                DrawOp::Image {
                    rect,
                    radius,
                    src,
                    opacity,
                    ..
                } => {
                    let r = sk_rect(rect);
                    let image = std::fs::read(opts.assets_root.join(src))
                        .ok()
                        .and_then(|bytes| Image::from_encoded(Data::new_copy(&bytes)));
                    match image {
                        Some(img) => {
                            canvas.save();
                            canvas.clip_rrect(
                                RRect::new_rect_xy(r, *radius as f32, *radius as f32),
                                ClipOp::Intersect,
                                true,
                            );
                            let mut p = Paint::default();
                            p.set_anti_alias(true);
                            p.set_alpha_f(*opacity);
                            canvas.draw_image_rect(&img, None, r, &p);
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
}

pub mod export;

#[cfg(all(target_os = "macos", feature = "metal"))]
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
}
