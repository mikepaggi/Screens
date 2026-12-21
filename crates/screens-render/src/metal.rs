//! Skia on Metal: draws the canvas straight into a `CAMetalLayer` drawable's
//! texture on the GPU.

use crate::{SkiaRasterRenderer, c4};
use screens_core::Color;
use screens_core::display::DisplayList;
use skia_safe::gpu::{self, DirectContext, SurfaceOrigin, backend_render_targets, mtl};
use skia_safe::{ColorSpace, ColorType, Paint, RRect, Rect, named_gamut, named_transfer_fn};
use std::ffi::c_void;
use std::path::Path;

/// Where the screen sits in the view: view point = doc point * zoom + offset.
/// `pixel_scale` is the window's backing scale (2.0 on Retina).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ViewTransform {
    pub offset_x: f64,
    pub offset_y: f64,
    pub zoom: f64,
    pub pixel_scale: f64,
}

pub struct MetalRenderer {
    context: DirectContext,
}

impl MetalRenderer {
    /// # Safety
    /// `device` and `queue` must be valid `id<MTLDevice>` and `id<MTLCommandQueue>`.
    pub unsafe fn new(device: *mut c_void, queue: *mut c_void) -> Option<Self> {
        let backend =
            unsafe { mtl::BackendContext::new(device as mtl::Handle, queue as mtl::Handle) };
        let context = gpu::direct_contexts::make_metal(&backend, None)?;
        Some(MetalRenderer { context })
    }

    /// Draws the pasteboard, then each screen with its shadow, and the paths
    /// that go past its edges, at its offset in document points, into `texture`.
    ///
    /// # Safety
    /// `texture` must be a valid `id<MTLTexture>` in BGRA8 format of the given
    /// size, from a layer whose `colorspace` is Display P3.
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn draw(
        &mut self,
        fonts: &SkiaRasterRenderer,
        texture: *mut c_void,
        width: i32,
        height: i32,
        frames: &[(DisplayList, (f64, f64))],
        view: ViewTransform,
        pasteboard: Color,
        assets_root: &Path,
    ) -> bool {
        let info = unsafe { mtl::TextureInfo::new(texture as mtl::Handle) };
        let target = backend_render_targets::make_mtl((width, height), &info);
        let Some(mut surface) = gpu::surfaces::wrap_backend_render_target(
            &mut self.context,
            &target,
            SurfaceOrigin::TopLeft,
            ColorType::BGRA8888,
            // The layer is tagged Display P3, so wide-gamut colors show as authored.
            ColorSpace::new_rgb(&named_transfer_fn::SRGB, &named_gamut::DISPLAY_P3),
            None,
        ) else {
            return false;
        };
        let canvas = surface.canvas();
        canvas.clear(c4(pasteboard));
        canvas.save();
        canvas.scale((view.pixel_scale as f32, view.pixel_scale as f32));
        canvas.translate((view.offset_x as f32, view.offset_y as f32));
        canvas.scale((view.zoom as f32, view.zoom as f32));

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
        for (list, (x, y)) in frames {
            canvas.save();
            canvas.translate((*x as f32, *y as f32));
            let bounds = Rect::from_wh(list.width as f32, list.height as f32);
            canvas.draw_rrect(
                RRect::new_rect_xy(bounds.with_offset((0.0, 4.0 / view.zoom as f32)), 2.0, 2.0),
                &shadow,
            );
            fonts.paint_beyond_edges(canvas, list, pasteboard, 1.0 / view.zoom);
            canvas.restore();
        }
        // After every screen's surroundings, so a path that reaches the next
        // screen goes behind it.
        for (list, (x, y)) in frames {
            canvas.save();
            canvas.translate((*x as f32, *y as f32));
            fonts.paint_screen(canvas, list, assets_root);
            canvas.restore();
        }
        canvas.restore();
        drop(surface);
        self.context.flush_and_submit().is_ok()
    }
}
