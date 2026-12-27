//! Skia on Metal: draws the canvas straight into a `CAMetalLayer` drawable's
//! texture on the GPU.

use crate::SkiaRasterRenderer;
use crate::canvas::{self, Frame, Painted, ViewTransform};
use screens_core::Color;
use skia_safe::gpu::{self, DirectContext, SurfaceOrigin, backend_render_targets, mtl};
use skia_safe::{ColorSpace, ColorType, named_gamut, named_transfer_fn};
use std::ffi::c_void;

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

    /// Draws screens into `texture`; see [`canvas::paint`]. They must come from
    /// a cache begun as `wide`.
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
        frames: &[Frame],
        view: ViewTransform,
        pasteboard: Color,
        time: Option<f64>,
    ) -> Option<Painted> {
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
            return None;
        };
        let size = (width, height);
        let canvas = surface.canvas();
        let painted = canvas::paint(canvas, size, fonts, frames, view, pasteboard, time);
        drop(surface);
        self.context.flush_and_submit().ok()?;
        Some(painted)
    }
}
