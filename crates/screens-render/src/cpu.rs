//! Skia on the CPU: draws the canvas into a caller-owned BGRA8888 buffer, the
//! way the Windows shell blits it. Mirrors `metal.rs`, which draws into a
//! Metal texture; both go through [`crate::canvas::paint`], so what a screen
//! looks like does not depend on the shell.

use crate::{SkiaRasterRenderer, canvas};
use screens_core::Color;

/// Draws frames into `pixels`, a tightly packed BGRA8888 premultiplied buffer
/// of `width` x `height` pixels (`width * height * 4` bytes), at the view
/// [`canvas::ViewTransform`] says; see [`canvas::paint`]. Returns what was
/// painted, or `None` if the surface could not be made.
pub fn paint_bgra(
    renderer: &SkiaRasterRenderer,
    pixels: &mut [u8],
    size: (i32, i32),
    frames: &[canvas::Frame],
    view: canvas::ViewTransform,
    pasteboard: Color,
    time: Option<f64>,
) -> Option<canvas::Painted> {
    let info = skia_safe::ImageInfo::new(
        size,
        skia_safe::ColorType::BGRA8888,
        skia_safe::AlphaType::Premul,
        None,
    );
    let mut surface = skia_safe::surfaces::wrap_pixels(&info, pixels, None, None)?;
    Some(canvas::paint(
        surface.canvas(),
        size,
        renderer,
        frames,
        view,
        pasteboard,
        time,
    ))
}
