//! Skia on Direct3D 12. WinUI composes the swap chain over the canvas background.

use crate::{SkiaRasterRenderer, canvas};
use screens_core::Color;
use skia_safe::{
    ColorType, Surface,
    gpu::{self, d3d},
    surfaces::BackendSurfaceAccess,
};
use windows::{
    Win32::Graphics::{
        Direct3D::D3D_FEATURE_LEVEL_11_0,
        Direct3D12::D3D12CreateDevice,
        Dxgi::{Common::*, *},
    },
    core::Interface,
};

const FORMAT: DXGI_FORMAT = DXGI_FORMAT_B8G8R8A8_UNORM;
const BUFFERS: u32 = 2;

/// An immutable recording can be replayed without borrowing the live project,
/// its font caches or its UI thread while the driver compiles the first shaders.
pub struct Warmup {
    picture: skia_safe::Picture,
    size: (i32, i32),
    scale: f64,
}

impl Warmup {
    pub fn record(
        fonts: &SkiaRasterRenderer,
        size: (i32, i32),
        frames: &[canvas::Frame],
        view: canvas::ViewTransform,
    ) -> Option<Self> {
        let mut recorder = skia_safe::PictureRecorder::new();
        let bounds = skia_safe::Rect::from_wh(size.0 as f32, size.1 as f32);
        let target = recorder.begin_recording(bounds, false);
        canvas::paint(target, size, fonts, frames, view, Color::TRANSPARENT, None);
        Some(Self {
            picture: recorder.finish_recording_as_picture(None)?,
            size,
            scale: view.pixel_scale,
        })
    }

    pub fn run(self) -> Option<D3dRenderer> {
        let mut gpu = D3dRenderer::new(self.size)?;
        gpu.prepare(self.size, self.scale)?;
        let index = unsafe { gpu.chain.GetCurrentBackBufferIndex() } as usize;
        let surface = gpu.surfaces.get_mut(index)?;
        surface.canvas().draw_picture(&self.picture, None, None);
        // The warmup is never presented. Finish before passing the context on.
        gpu.context
            .flush_and_submit_surface(surface, gpu::SyncCpu::Yes)
            .ok()?;
        Some(gpu)
    }
}

pub struct D3dRenderer {
    surfaces: Vec<Surface>,
    context: gpu::DirectContext,
    chain: IDXGISwapChain3,
    size: (i32, i32),
    scale: f64,
}

impl D3dRenderer {
    pub fn new(size: (i32, i32)) -> Option<Self> {
        if size.0 <= 0 || size.1 <= 0 {
            return None;
        }
        let factory: IDXGIFactory2 = unsafe { CreateDXGIFactory1() }.ok()?;
        // Allow testing a secondary adapter without changing Windows display settings.
        let requested = std::env::var("SCREENS_D3D_ADAPTER").ok();
        // Leave software rendering to the existing raster backend.
        let mut index = 0;
        let (adapter, device) = loop {
            let adapter = unsafe { factory.EnumAdapters1(index) }.ok()?;
            index += 1;
            let desc = unsafe { adapter.GetDesc1() }.ok()?;
            if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                continue;
            }
            if let Some(name) = &requested
                && !String::from_utf16_lossy(&desc.Description).contains(name)
            {
                continue;
            }
            let mut device: Option<d3d::ID3D12Device> = None;
            if unsafe { D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &mut device) }.is_ok() {
                break (adapter, device?);
            }
        };
        let queue = unsafe { device.CreateCommandQueue(&Default::default()) }.ok()?;
        let backend = d3d::BackendContext {
            adapter,
            device,
            queue,
            memory_allocator: None,
            protected_context: gpu::Protected::No,
        };
        let context = unsafe { gpu::direct_contexts::make_d3d(&backend, None) }?;
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: size.0 as u32,
            Height: size.1 as u32,
            Format: FORMAT,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: BUFFERS,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            ..Default::default()
        };
        let chain = unsafe { factory.CreateSwapChainForComposition(&backend.queue, &desc, None) }
            .ok()?
            .cast()
            .ok()?;
        Some(Self {
            surfaces: Vec::new(),
            context,
            chain,
            size,
            scale: 0.0,
        })
    }

    fn prepare(&mut self, size: (i32, i32), scale: f64) -> Option<()> {
        if size.0 <= 0 || size.1 <= 0 || !scale.is_finite() || scale <= 0.0 {
            return None;
        }
        if self.size != size {
            // DXGI requires every reference to the old back buffers to be gone.
            if !self.context.submit(gpu::SyncCpu::Yes) {
                return None;
            }
            self.surfaces.clear();
            unsafe {
                self.chain.ResizeBuffers(
                    BUFFERS,
                    size.0 as u32,
                    size.1 as u32,
                    FORMAT,
                    Default::default(),
                )
            }
            .ok()?;
            self.size = size;
            self.scale = 0.0;
        }
        if self.scale != scale {
            // Skia already draws at physical resolution. Undo XAML's DIP scaling.
            let inverse = scale.recip() as f32;
            unsafe {
                self.chain.SetMatrixTransform(&DXGI_MATRIX_3X2_F {
                    _11: inverse,
                    _22: inverse,
                    ..Default::default()
                })
            }
            .ok()?;
            self.scale = scale;
        }
        while self.surfaces.len() < BUFFERS as usize {
            let resource = unsafe { self.chain.GetBuffer(self.surfaces.len() as u32) }.ok()?;
            let mut info = d3d::TextureResourceInfo::from_resource(resource);
            info.format = FORMAT;
            let target = gpu::backend_render_targets::make_d3d(size, &info);
            self.surfaces
                .push(gpu::surfaces::wrap_backend_render_target(
                    &mut self.context,
                    &target,
                    gpu::SurfaceOrigin::TopLeft,
                    ColorType::BGRA8888,
                    None,
                    None,
                )?);
        }
        Some(())
    }

    pub fn draw(
        &mut self,
        fonts: &SkiaRasterRenderer,
        size: (i32, i32),
        frames: &[canvas::Frame],
        view: canvas::ViewTransform,
        pasteboard: Color,
        time: Option<f64>,
    ) -> Option<canvas::Painted> {
        self.prepare(size, view.pixel_scale)?;
        let index = unsafe { self.chain.GetCurrentBackBufferIndex() };
        let surface = self.surfaces.get_mut(index as usize)?;
        let painted = canvas::paint(
            surface.canvas(),
            size,
            fonts,
            frames,
            view,
            pasteboard,
            time,
        );
        self.context
            .flush_surface_with_access(surface, BackendSurfaceAccess::Present, &Default::default())
            .ok()?;
        if !self.context.submit(gpu::SyncCpu::No) {
            return None;
        }
        unsafe { self.chain.Present(1, DXGI_PRESENT::default()) }
            .ok()
            .ok()?;
        Some(painted)
    }

    /// Borrowed IDXGISwapChain3, valid while this renderer lives.
    pub fn swap_chain(&self) -> *mut std::ffi::c_void {
        self.chain.as_raw()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skia_safe::{AlphaType, ImageInfo};

    #[test]
    #[ignore = "requires a hardware Direct3D 12 adapter"]
    fn d3d_matches_the_raster_canvas() {
        let root =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/starter.screens");
        let project = screens_core::Project::open(&root).unwrap();
        let fonts = SkiaRasterRenderer::for_project(&root);
        let mut cache = canvas::ScreenCache::default();
        let mut drawing = cache.begin(&project, 1, &fonts, &Default::default(), None, false);
        let frames = [(drawing.screen("home", Some("md"), None).unwrap(), (0., 0.))];
        let size = (512, 640);
        let view = canvas::ViewTransform {
            offset_x: 32.,
            offset_y: 32.,
            zoom: 0.4,
            pixel_scale: 1.25,
        };
        let mut expected = vec![0; 512 * 640 * 4];
        let raster = crate::cpu::paint_bgra(
            &fonts,
            &mut expected,
            size,
            &frames,
            view,
            Color::TRANSPARENT,
            None,
        )
        .unwrap();
        assert_eq!(raster.screens, 1);

        // Read the back buffer before presentation. Normal frames stay on the GPU.
        let mut gpu = D3dRenderer::new(size).unwrap();
        gpu.prepare(size, view.pixel_scale).unwrap();
        let surface = &mut gpu.surfaces[0];
        let drawn = canvas::paint(
            surface.canvas(),
            size,
            &fonts,
            &frames,
            view,
            Color::TRANSPARENT,
            None,
        );
        assert_eq!(drawn, raster);
        let info = ImageInfo::new(size, ColorType::BGRA8888, AlphaType::Premul, None);
        let mut actual = vec![0; expected.len()];
        assert!(surface.read_pixels(&info, &mut actual, 512 * 4, (0, 0)));
        assert_eq!(&actual[..4], &[0; 4]);
        // Allow small differences in antialiasing and shadow edges.
        let error: usize = actual
            .iter()
            .zip(&expected)
            .map(|(a, b)| a.abs_diff(*b) as usize)
            .sum();
        let mean = error as f64 / actual.len() as f64;
        assert!(mean < 2.0, "mean channel error: {mean}");
    }
}
