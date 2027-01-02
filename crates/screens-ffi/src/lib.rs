//! C interface for native shells. See `include/screens.h`.
//!
//! Strings in and out are UTF-8 and NUL-terminated. Every string returned must
//! be released with `screens_string_free`.

pub mod app_state;
mod commands;
mod outside;

pub use commands::{Reading, Session, Shown, remote_command};

use std::ffi::{CStr, CString, c_char};
use std::path::Path;

pub struct ScreensHandle {
    session: Session,
    #[cfg(all(windows, feature = "d3d"))]
    d3d: Option<screens_render::d3d::D3dRenderer>,
    #[cfg(all(any(target_os = "macos", target_os = "ios"), feature = "metal"))]
    metal: Option<screens_render::metal::MetalRenderer>,
}

fn into_c(s: String) -> *mut c_char {
    CString::new(s)
        .unwrap_or_else(|_| CString::new("{\"ok\":false,\"error\":\"NUL in reply\"}").unwrap())
        .into_raw()
}

/// Opens a project folder. It may run on any thread, as reading the files can
/// take long; the handle is then for one thread at a time. On failure returns NULL and, if `error` is not
/// NULL, stores a message there to free with `screens_string_free`.
///
/// # Safety
/// `path` must be a valid C string; `error` must be NULL or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn screens_open(
    path: *const c_char,
    error: *mut *mut c_char,
) -> *mut ScreensHandle {
    let path = unsafe { CStr::from_ptr(path) }
        .to_string_lossy()
        .into_owned();
    match Session::open(Path::new(&path)) {
        Ok(session) => {
            commands::fetch_assets(Path::new(&path));
            Box::into_raw(Box::new(ScreensHandle {
                session,
                #[cfg(all(windows, feature = "d3d"))]
                d3d: None,
                #[cfg(all(any(target_os = "macos", target_os = "ios"), feature = "metal"))]
                metal: None,
            }))
        }
        Err(e) => {
            if !error.is_null() {
                unsafe { *error = into_c(e) };
            }
            std::ptr::null_mut()
        }
    }
}

/// # Safety
/// `handle` must come from `screens_open` and not be used afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn screens_close(handle: *mut ScreensHandle) {
    if !handle.is_null() {
        drop(unsafe { Box::from_raw(handle) });
    }
}

/// Runs one JSON command and returns the JSON reply.
///
/// # Safety
/// `handle` must be live; `request` must be a valid C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn screens_call(
    handle: *mut ScreensHandle,
    request: *const c_char,
) -> *mut c_char {
    let handle = unsafe { &mut *handle };
    let text = unsafe { CStr::from_ptr(request) }.to_string_lossy();
    let reply = match serde_json::from_str(&text) {
        Ok(req) => handle.session.handle(&req),
        Err(e) => serde_json::json!({ "ok": false, "error": format!("bad request JSON: {e}") }),
    };
    into_c(reply.to_string())
}

/// Runs one JSON command that can take long on the project folder at `path`,
/// and returns the JSON reply: one that uses the network (`git_push`,
/// `git_fetch` or a `pr_` one), another `git_` one that waits for the disk,
/// `agents` or `agent_setup`, or a `setup_` one, for which `path` is the folder to look for an app in.
/// It takes no handle, so it may run on any thread while a handle is in use.
///
/// # Safety
/// `path` and `request` must be valid C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn screens_remote_call(
    path: *const c_char,
    request: *const c_char,
) -> *mut c_char {
    let path = unsafe { CStr::from_ptr(path) }.to_string_lossy();
    let text = unsafe { CStr::from_ptr(request) }.to_string_lossy();
    let reply = match serde_json::from_str(&text) {
        Ok(req) => commands::remote_command(Path::new(&*path), &req),
        Err(e) => serde_json::json!({ "ok": false, "error": format!("bad request JSON: {e}") }),
    };
    into_c(reply.to_string())
}

/// Reads the project folder at `path` again, with its `fonts` or without, for
/// [`screens_take`]. It takes no handle, so it may run on any thread while one
/// is in use.
///
/// # Safety
/// `path` must be a valid C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn screens_read(path: *const c_char, fonts: bool) -> *mut Reading {
    let path = unsafe { CStr::from_ptr(path) }.to_string_lossy();
    Box::into_raw(Box::new(Reading::new(Path::new(&*path), fonts)))
}

/// Gives the session what [`screens_read`] read, and returns the JSON reply of
/// `reload_if_changed`. With a NULL `handle`, only frees the reading, and
/// returns NULL.
///
/// # Safety
/// `handle` must be live or NULL; `reading` must come from `screens_read` for
/// the same project and not be used afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn screens_take(
    handle: *mut ScreensHandle,
    reading: *mut Reading,
) -> *mut c_char {
    let reading = unsafe { Box::from_raw(reading) };
    match unsafe { handle.as_mut() } {
        Some(handle) => into_c(handle.session.take(*reading).to_string()),
        None => std::ptr::null_mut(),
    }
}

/// # Safety
/// `s` must come from this library, or be NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn screens_string_free(s: *mut c_char) {
    if !s.is_null() {
        drop(unsafe { CString::from_raw(s) });
    }
}

pub use screens_render::canvas::ViewTransform;

/// Breakpoint name that asks `screens_render_metal` or [`screens_render_cpu`]
/// for every layout at once.
pub const ALL_BREAKPOINTS: &str = "*";

/// Breakpoint name that asks them for each platform's screen of a view at once.
pub const ALL_PLATFORMS: &str = "**";

/// No image drawn by `screens_render_metal` or [`screens_render_cpu`] can move.
pub const MOTION_NONE: i32 = 0;
/// Some can, but none does: they are shown still, or have come to their end.
pub const MOTION_STOPPED: i32 = 1;
/// Some move, but out of view, so drawing again shows the same.
pub const MOTION_OUT_OF_VIEW: i32 = 2;
/// Some in view move, so the canvas has to be drawn again once the next frame is
/// due.
pub const MOTION_IN_VIEW: i32 = 3;

/// Draws a screen, at a breakpoint when `breakpoint` is not NULL and in one of
/// its designed states when `state` is not, into a Metal
/// texture, or every screen of the project when `screen` is NULL. `modes`
/// previews token modes, as the JSON the commands take
/// (`{"color-mode":"dark"}`), or is NULL. `locale` shows another language, such
/// as `de`, or is NULL. Images that move are drawn as they are `time` seconds
/// after they started, or when it is negative, as the frame they show where
/// nothing moves. `motion`, unless NULL, is set to one of the `MOTION_` values,
/// and with [`MOTION_IN_VIEW`], `next`, unless NULL, to the `time` from which the
/// canvas looks different.
/// Returns false if it could not draw.
///
/// # Safety
/// `device`, `queue` and `texture` must be valid Metal objects; the texture
/// must be BGRA8 and `width` x `height` pixels. `screen`, `breakpoint`, `state`,
/// `modes` and `locale` are NULL or NUL-terminated strings. `motion` and `next`
/// are NULL or can be written to.
#[cfg(all(any(target_os = "macos", target_os = "ios"), feature = "metal"))]
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn screens_render_metal(
    handle: *mut ScreensHandle,
    screen: *const c_char,
    breakpoint: *const c_char,
    state: *const c_char,
    modes: *const c_char,
    locale: *const c_char,
    device: *mut std::ffi::c_void,
    queue: *mut std::ffi::c_void,
    texture: *mut std::ffi::c_void,
    width: i32,
    height: i32,
    view: ViewTransform,
    pasteboard_rgba: u32,
    time: f64,
    motion: *mut i32,
    next: *mut f64,
) -> bool {
    let handle = unsafe { &mut *handle };
    if handle.metal.is_none() {
        handle.metal = unsafe { screens_render::metal::MetalRenderer::new(device, queue) };
    }
    let Some(metal) = handle.metal.as_mut() else {
        return false;
    };
    unsafe {
        render_canvas(
            &mut handle.session,
            screen,
            breakpoint,
            state,
            modes,
            locale,
            true,
            pasteboard_rgba,
            motion,
            next,
            |fonts, frames, pasteboard| {
                metal.draw(
                    fonts,
                    texture,
                    width,
                    height,
                    frames,
                    view,
                    pasteboard,
                    (time >= 0.0).then_some(time),
                )
            },
        )
    }
}

/// Draws a screen, at a breakpoint when `breakpoint` is not NULL and in one of
/// its designed states when `state` is not, into `pixels`, a tightly packed
/// BGRA8888 premultiplied buffer the caller owns, or every screen of the
/// project when `screen` is NULL. The same arguments and answers as
/// `screens_render_metal`, for a shell that blits its own pixels — the
/// Windows app does. The buffer is drawn as sRGB, so colors outside sRGB are
/// gamut-mapped the way browsers do instead of being clipped.
/// Returns false if it could not draw.
///
/// # Safety
/// `handle` must be live. `pixels` must be writable for `width` x `height` pixels, four bytes each,
/// and `width` and `height` must be positive. `screen`, `breakpoint`, `state`,
/// `modes` and `locale` are NULL or NUL-terminated strings. `motion` and `next`
/// are NULL or can be written to.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn screens_render_cpu(
    handle: *mut ScreensHandle,
    screen: *const c_char,
    breakpoint: *const c_char,
    state: *const c_char,
    modes: *const c_char,
    locale: *const c_char,
    pixels: *mut u8,
    width: i32,
    height: i32,
    view: ViewTransform,
    pasteboard_rgba: u32,
    time: f64,
    motion: *mut i32,
    next: *mut f64,
) -> bool {
    if handle.is_null() || width <= 0 || height <= 0 || pixels.is_null() {
        return false;
    }
    let Some(count) = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .filter(|&n| n <= isize::MAX as usize)
    else {
        return false;
    };
    let handle = unsafe { &mut *handle };
    let pixels = unsafe { std::slice::from_raw_parts_mut(pixels, count) };
    unsafe {
        render_canvas(
            &mut handle.session,
            screen,
            breakpoint,
            state,
            modes,
            locale,
            false,
            pasteboard_rgba,
            motion,
            next,
            |fonts, frames, pasteboard| {
                screens_render::cpu::paint_bgra(
                    fonts,
                    pixels,
                    (width, height),
                    frames,
                    view,
                    pasteboard,
                    (time >= 0.0).then_some(time),
                )
            },
        )
    }
}

/// Whether this Windows DLL includes the optional Direct3D entry point.
#[cfg(windows)]
#[unsafe(no_mangle)]
pub extern "C" fn screens_has_d3d() -> bool {
    cfg!(feature = "d3d")
}

#[cfg(all(windows, feature = "d3d"))]
use screens_render::d3d::{D3dRenderer, Warmup};

/// Record the current Windows view for a background warmup.
/// # Safety
/// The handle and strings follow the CPU draw contract. Pass the result
/// exactly once to `screens_d3d_prepare`.
#[cfg(all(windows, feature = "d3d"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn screens_d3d_record(
    handle: *mut ScreensHandle,
    screen: *const c_char,
    breakpoint: *const c_char,
    state: *const c_char,
    width: i32,
    height: i32,
    view: ViewTransform,
) -> *mut Warmup {
    if handle.is_null() || width <= 0 || height <= 0 {
        return std::ptr::null_mut();
    }
    let mut recording = None;
    unsafe {
        render_canvas(
            &mut (*handle).session,
            screen,
            breakpoint,
            state,
            std::ptr::null(),
            std::ptr::null(),
            false,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            |fonts, frames, _| {
                recording = Warmup::record(fonts, (width, height), frames, view);
                Some(Default::default())
            },
        )
    };
    recording.map_or(std::ptr::null_mut(), |value| Box::into_raw(Box::new(value)))
}

/// Build the independent Direct3D context on a worker without locking the session.
/// # Safety
/// Consumes one recording or NULL. Pass the result once to `screens_d3d_take`.
#[cfg(all(windows, feature = "d3d"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn screens_d3d_prepare(recording: *mut Warmup) -> *mut D3dRenderer {
    if recording.is_null() {
        return std::ptr::null_mut();
    }
    let recording = unsafe { Box::from_raw(recording) };
    recording
        .run()
        .map_or(std::ptr::null_mut(), |value| Box::into_raw(Box::new(value)))
}

/// Install the prepared renderer or discard it if the project has closed.
/// # Safety
/// Consumes one prepare result. The handle must be live and exclusively
/// held, or NULL. Do not retain a borrowed swap chain across this call.
#[cfg(all(windows, feature = "d3d"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn screens_d3d_take(
    handle: *mut ScreensHandle,
    renderer: *mut D3dRenderer,
) -> bool {
    if renderer.is_null() {
        return false;
    }
    let renderer = unsafe { Box::from_raw(renderer) };
    let Some(handle) = (unsafe { handle.as_mut() }) else {
        return false;
    };
    handle.d3d = Some(*renderer);
    true
}

/// Present a frame and return a borrowed IDXGISwapChain3. Null means use raster.
///
/// # Safety
/// As for [`screens_render_cpu`] except there is no pixel buffer. Call on the
/// UI thread. The chain lives until the next D3D call or handle close. WinUI
/// takes its own reference when the shell attaches it to the panel.
#[cfg(all(windows, feature = "d3d"))]
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn screens_render_d3d(
    handle: *mut ScreensHandle,
    screen: *const c_char,
    breakpoint: *const c_char,
    state: *const c_char,
    modes: *const c_char,
    locale: *const c_char,
    width: i32,
    height: i32,
    view: ViewTransform,
    pasteboard_rgba: u32,
    time: f64,
    motion: *mut i32,
    next: *mut f64,
) -> *mut std::ffi::c_void {
    let null = std::ptr::null_mut();
    if handle.is_null() || width <= 0 || height <= 0 {
        return null;
    }
    let handle = unsafe { &mut *handle };
    let size = (width, height);
    let Some(renderer) = &mut handle.d3d else {
        return null;
    };
    let drew = unsafe {
        render_canvas(
            &mut handle.session,
            screen,
            breakpoint,
            state,
            modes,
            locale,
            false,
            pasteboard_rgba,
            motion,
            next,
            |fonts, frames, pasteboard| {
                renderer.draw(
                    fonts,
                    size,
                    frames,
                    view,
                    pasteboard,
                    (time >= 0.).then_some(time),
                )
            },
        )
    };
    if drew {
        renderer.swap_chain()
    } else {
        handle.d3d = None;
        null
    }
}

// All backends use the same preview selection, frame cache and motion clock.
// The string and output pointers follow the public render functions' contracts.
#[allow(clippy::too_many_arguments)]
unsafe fn render_canvas(
    session: &mut Session,
    screen: *const c_char,
    breakpoint: *const c_char,
    state: *const c_char,
    modes: *const c_char,
    locale: *const c_char,
    wide: bool,
    pasteboard_rgba: u32,
    motion: *mut i32,
    next: *mut f64,
    draw: impl FnOnce(
        &screens_render::SkiaRasterRenderer,
        &[screens_render::canvas::Frame],
        screens_core::Color,
    ) -> Option<screens_render::canvas::Painted>,
) -> bool {
    let text = |s: *const c_char| {
        (!s.is_null()).then(|| unsafe { CStr::from_ptr(s) }.to_string_lossy().into_owned())
    };
    let (screen, breakpoint, state) = (text(screen), text(breakpoint), text(state));
    let state = state.as_deref();
    let modes = (!modes.is_null())
        .then(|| serde_json::from_slice(unsafe { CStr::from_ptr(modes) }.to_bytes()).ok())
        .flatten();
    let Ok(modes) = session.preview_modes(modes.as_ref()) else {
        return false;
    };
    let locale = (!locale.is_null())
        .then(|| serde_json::json!(unsafe { CStr::from_ptr(locale) }.to_string_lossy()));
    let Ok(locale) = session.preview_locale(locale.as_ref()) else {
        return false;
    };
    let locale = locale.as_deref();
    let shown = match (&screen, breakpoint.as_deref()) {
        (None, _) => Shown::AllScreens,
        (Some(screen), Some(ALL_BREAKPOINTS)) => Shown::AllBreakpoints(screen, state),
        (Some(screen), Some(ALL_PLATFORMS)) => Shown::AllPlatforms(screen, state),
        (Some(screen), breakpoint) => Shown::Screen(screen, breakpoint, state),
    };
    let Ok(frames) = session.frames(shown, &modes, locale, wide) else {
        return false;
    };
    let c = |shift: u32| ((pasteboard_rgba >> shift) & 0xff) as f32 / 255.0;
    let pasteboard = screens_core::Color {
        r: c(24),
        g: c(16),
        b: c(8),
        a: c(0),
    };
    let painted = draw(&session.fonts, &frames, pasteboard);
    let Some(painted) = painted else {
        return false;
    };
    if let Some(due) = painted.next
        && !next.is_null()
    {
        unsafe { *next = due };
    }
    if !motion.is_null() {
        let found = match painted {
            p if p.next.is_some() => MOTION_IN_VIEW,
            p if p.playing => MOTION_OUT_OF_VIEW,
            p if p.has_motion => MOTION_STOPPED,
            _ => MOTION_NONE,
        };
        unsafe { *motion = found };
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A copy of the starter project in a temporary folder.
    fn starter_copy() -> tempfile::TempDir {
        let starter = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/starter.screens"
        );
        let dir = tempfile::tempdir().unwrap();
        for sub in [
            "",
            "tokens",
            "tokens/color-mode",
            "tokens/density",
            "components",
            "screens",
        ] {
            let from = Path::new(starter).join(sub);
            std::fs::create_dir_all(dir.path().join(sub)).unwrap();
            for e in std::fs::read_dir(&from).unwrap().flatten() {
                if e.path().is_file() {
                    std::fs::copy(e.path(), dir.path().join(sub).join(e.file_name())).unwrap();
                }
            }
        }
        dir
    }

    fn call(h: *mut ScreensHandle, req: serde_json::Value) -> serde_json::Value {
        let req = CString::new(req.to_string()).unwrap();
        unsafe {
            let out = screens_call(h, req.as_ptr());
            let v = serde_json::from_str(CStr::from_ptr(out).to_str().unwrap()).unwrap();
            screens_string_free(out);
            v
        }
    }

    fn open(dir: &Path) -> *mut ScreensHandle {
        let path = CString::new(dir.to_str().unwrap()).unwrap();
        let h = unsafe { screens_open(path.as_ptr(), std::ptr::null_mut()) };
        assert!(!h.is_null());
        h
    }

    /// The CPU draw goes into the caller's buffer: the screen's own pixels and
    /// the pasteboard around it, as the Windows shell blits them.
    #[test]
    fn the_cpu_render_draws_a_screen_and_its_pasteboard() {
        let dir = starter_copy();
        let h = open(dir.path());
        let (w, height): (i32, i32) = (512, 512);
        let mut pixels = vec![0u8; w as usize * height as usize * 4];
        let screen = CString::new("home").unwrap();
        // The screen sits away from the buffer's edges, so the pasteboard shows around it.
        let view = ViewTransform {
            offset_x: 200.0,
            offset_y: 200.0,
            zoom: 1.0,
            pixel_scale: 1.0,
        };
        let mut motion = 0;
        let mut next = 0.0;
        // An opaque red pasteboard, 0xRRGGBBAA.
        let ok = unsafe {
            screens_render_cpu(
                h,
                screen.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                pixels.as_mut_ptr(),
                w,
                height,
                view,
                0xFF0000FF,
                -1.0,
                &mut motion,
                &mut next,
            )
        };
        assert!(ok);
        let pasteboard = [0u8, 0, 255, 255]; // BGRA8888
        assert!(
            pixels.chunks(4).any(|p| p == pasteboard),
            "the pasteboard shows around the screen"
        );
        assert!(
            pixels.chunks(4).any(|p| p != pasteboard),
            "the screen drew something of its own"
        );
        assert!(motion == MOTION_NONE, "{motion}");

        // An unknown screen is refused.
        let nope = CString::new("nope").unwrap();
        let refused = unsafe {
            screens_render_cpu(
                h,
                nope.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                pixels.as_mut_ptr(),
                w,
                height,
                view,
                0,
                -1.0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        assert!(!refused);
        unsafe { screens_close(h) };
    }

    #[cfg(all(windows, feature = "d3d"))]
    #[test]
    #[ignore = "requires a hardware Direct3D 12 adapter"]
    fn d3d_presents_and_resizes_the_same_swap_chain() {
        let dir = starter_copy();
        let h = open(dir.path());
        let draw = |width, pixel_scale| {
            let view = ViewTransform {
                offset_x: 10.,
                offset_y: 10.,
                zoom: 0.5,
                pixel_scale,
            };
            let mut motion = -1;
            let chain = unsafe {
                screens_render_d3d(
                    h,
                    c"home".as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                    width,
                    512,
                    view,
                    0,
                    -1.0,
                    &mut motion,
                    std::ptr::null_mut(),
                )
            };
            if width > 0 {
                assert!(!chain.is_null());
                assert_eq!(motion, MOTION_NONE);
            }
            chain
        };
        assert!(draw(0, 1.).is_null());
        let record = || unsafe {
            screens_d3d_record(
                h,
                c"home".as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                512,
                512,
                ViewTransform {
                    offset_x: 10.,
                    offset_y: 10.,
                    zoom: 0.5,
                    pixel_scale: 1.,
                },
            )
        };
        let recording = record();
        assert!(!recording.is_null());
        let prepared = unsafe { screens_d3d_prepare(recording) };
        assert!(unsafe { screens_d3d_take(h, prepared) });
        let chain = draw(512, 1.);
        for (width, scale) in [(512, 1.), (512, 1.5), (768, 1.5), (512, 1.)] {
            assert_eq!(draw(width, scale), chain);
        }
        // Closing during setup must not leave a worker borrowing the session.
        let pending = record();
        assert!(!pending.is_null());
        unsafe { screens_close(h) };
        let unused = unsafe { screens_d3d_prepare(pending) };
        assert!(!unused.is_null());
        assert!(!unsafe { screens_d3d_take(std::ptr::null_mut(), unused) });
    }

    #[test]
    fn an_agents_setup_is_shown_and_nothing_is_written() {
        use serde_json::json;
        let dir = starter_copy();
        let root = dir.path();
        let files = || {
            let found = std::fs::read_dir(root).unwrap();
            let mut names: Vec<_> = found.map(|f| f.unwrap().file_name()).collect();
            names.sort();
            names
        };
        let before = files();
        let call = |request| commands::remote_command(root, &request);
        let agents = call(json!({ "cmd": "agents" }));
        assert_eq!(agents["ok"], true);
        for agent in agents["agents"].as_array().unwrap() {
            let setup = call(json!({ "cmd": "agent_setup", "agent": agent["id"] }));
            assert_eq!(setup["name"], agent["name"]);
            for step in setup["steps"].as_array().unwrap() {
                let text = step["text"].as_str().unwrap();
                if step["kind"] == "command" {
                    assert_eq!(step["command"], text);
                } else {
                    let config: serde_json::Value = serde_json::from_str(text).unwrap();
                    assert_eq!(step["config"], config);
                    assert!(text.contains('\n'));
                }
            }
        }
        let refused = call(json!({ "cmd": "agent_setup", "agent": "codex", "team": true }));
        assert_eq!(refused["ok"], false);
        assert!(
            refused["error"]
                .as_str()
                .unwrap()
                .contains("no setup to commit")
        );
        assert_eq!(files(), before);
    }

    /// Every file of a project that was never committed is new, so discarding
    /// them all would delete the project.
    #[test]
    fn discarding_never_deletes_a_new_project() {
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        let git = |args: &[&str]| {
            let out = std::process::Command::new("git")
                .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
                .args(args)
                .current_dir(dir.path())
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
        };
        git(&["init", "--quiet"]);
        let root = dir.path().join("new.screens");
        std::fs::create_dir_all(root.join("screens")).unwrap();
        for file in ["screens.json", "screens/home.json"] {
            let starter = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../examples/starter.screens")
                .join(file);
            std::fs::copy(starter, root.join(file)).unwrap();
        }
        let call = |request| commands::remote_command(&root, &request);
        let status = |dir: &str| {
            let status = call(json!({ "cmd": "git_status" }));
            assert_eq!(status["newProject"], json!(dir == "new"), "{status}");
        };
        // Before the first commit, and after one without the project.
        for _ in 0..2 {
            status("new");
            for request in [
                json!({ "cmd": "git_discard" }),
                json!({ "cmd": "git_discard", "paths": ["screens.json"] }),
            ] {
                let refused = call(request);
                assert_eq!(refused["ok"], false, "{refused}");
                assert!(
                    refused["error"]
                        .as_str()
                        .unwrap()
                        .contains("never been committed"),
                    "{refused}"
                );
                assert!(root.join("screens.json").exists());
                assert!(root.join("screens/home.json").exists());
            }
            std::fs::write(dir.path().join("README.md"), "App").unwrap();
            git(&["add", "README.md"]);
            git(&["commit", "--quiet", "--allow-empty", "-m", "App"]);
        }
        // A single new file can go.
        let one = call(json!({ "cmd": "git_discard", "paths": ["screens/home.json"] }));
        assert_eq!(one["discarded"], json!(["screens/home.json"]), "{one}");
        git(&["add", "."]);
        git(&["commit", "--quiet", "-m", "Project"]);
        std::fs::write(root.join("screens/home.json"), "{}").unwrap();
        status("committed");
        let all = call(json!({ "cmd": "git_discard" }));
        assert_eq!(all["discarded"], json!(["screens/home.json"]), "{all}");
        assert!(root.join("screens.json").exists());
    }

    #[test]
    fn a_request_to_import_screens_is_made_and_nothing_is_written() {
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("shop.screens");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(dir.path().join("app/cart")).unwrap();
        let package = r#"{ "name": "shop", "dependencies": { "next": "16" } }"#;
        std::fs::write(dir.path().join("package.json"), package).unwrap();
        std::fs::write(dir.path().join("app/cart/page.tsx"), "").unwrap();
        let manifest = r#"{ "format": "screens/0", "name": "Shop", "codeRoot": ".." }"#;
        std::fs::write(root.join("screens.json"), manifest).unwrap();
        let call = |request| commands::remote_command(&root, &request);

        let found = call(json!({ "cmd": "app_screens" }));
        let screen = &found["apps"][0]["screens"][0];
        assert_eq!(screen["route"], "/cart", "{found}");
        let chosen = json!([{ "source": screen["source"], "route": screen["route"] }]);
        let request = call(json!({ "cmd": "import_request", "screens": chosen }));
        assert!(
            request["text"]
                .as_str()
                .unwrap()
                .contains("app/cart/page.tsx"),
            "{request}"
        );
        for refused in [
            json!([]),
            json!([{ "source": "x", "route": "/x" }]),
            json!(null),
        ] {
            let reply = call(json!({ "cmd": "import_request", "screens": refused }));
            assert_eq!(reply["ok"], false, "{reply}");
        }
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1);
    }

    #[test]
    fn a_captured_page_is_one_undo_step_and_its_problems_are_kept() {
        use serde_json::json;
        let dir = starter_copy();
        let root = dir.path();
        let mut session = Session::open(root).unwrap();
        let mut call = |request| session.handle(&request);
        let script = call(json!({ "cmd": "capture_script" }));
        assert_eq!(script["size"]["width"], 390.0, "{script}");
        assert!(script["script"].as_str().unwrap().contains("return"));
        assert!(script["watch"].as_str().unwrap().contains("__screensQuiet"));
        assert!(script["watch"].as_str().unwrap().contains("window.open ="));
        let popup = call(json!({ "cmd": "capture_script", "popups": true }));
        let watch = popup["watch"].as_str().unwrap();
        assert!(watch.contains("__screensQuiet"));
        assert!(!watch.contains("window.open ="));

        // Pale words, which any other edit would be refused for.
        let read = json!({
            "version": 1, "url": "http://localhost:3000/cart", "width": 390, "height": 844,
            "viewHeight": 844, "fill": "rgb(255, 255, 255)",
            "layers": [{
                "kind": "text", "parent": -1, "at": [16, 16, 100, 20], "ink": 100, "lines": 1,
                "lineHeight": 20, "align": "start",
                "runs": [{ "text": "Your cart", "color": "rgb(210, 210, 210)", "family": "system-ui",
                    "size": 16, "weight": 400 }],
            }],
        });
        let import = json!({ "cmd": "import_capture", "capture": read, "page": null });
        let reply = call(import.clone());
        assert_eq!(reply["ok"], true, "{reply}");
        assert_eq!(reply["screen"], "cart");
        assert_eq!(reply["problems"][0]["code"], "a11y-contrast", "{reply}");
        assert_eq!(reply["report"]["layers"], 2, "the words and the page");
        assert!(root.join("screens/cart.json").exists());
        assert!(root.join("sections/imported.json").exists());
        let again = call(import);
        assert_eq!(again["ok"], false, "{again}");
        assert!(again["error"].as_str().unwrap().contains("already"));

        assert_eq!(call(json!({ "cmd": "undo" }))["ok"], true);
        assert!(!root.join("screens/cart.json").exists());
        assert!(!root.join("sections/imported.json").exists());

        let bad = json!({ "cmd": "import_capture", "capture": { "version": 1 }, "page": null });
        assert_eq!(call(bad)["ok"], false);
    }

    /// A page with a line, in the color of a token that has no dark value, and
    /// words that are lower on a wide one.
    #[cfg(test)]
    fn lined_page(width: f64, dark: bool) -> serde_json::Value {
        let line = if dark {
            "rgb(58, 58, 64)"
        } else {
            "rgb(208, 208, 213)"
        };
        let y = if width > 700.0 { 60 } else { 30 };
        serde_json::json!({
            "version": 1, "url": "http://localhost:3000/cart", "width": width, "height": 844,
            "viewHeight": 844, "fill": "rgb(255, 255, 255)", "dark": dark,
            "layers": [
                { "kind": "box", "parent": -1, "tag": "div", "dom": "0", "nodes": 0,
                    "at": [0, 0, width, 2], "fill": line },
                { "kind": "text", "parent": -1, "dom": "1", "at": [16, y, 100, 20], "ink": 100,
                    "lines": 1, "lineHeight": 20, "align": "start",
                    "runs": [{ "text": "Your cart", "color": "rgb(20, 20, 20)", "family": "system-ui",
                        "size": 16, "weight": 400 }] },
            ],
        })
    }

    #[test]
    fn captures_of_one_page_are_one_screen_and_dark_values_in_one_step() {
        use serde_json::json;
        let dir = starter_copy();
        let root = dir.path();
        let base = root.join("tokens/base.tokens.json");
        let mut tokens: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&base).unwrap()).unwrap();
        tokens["color"]["line"] = json!({ "$type": "color", "$value": "#d0d0d5",
            "$extensions": { "io.github.mikepaggi.screens.scopes": ["fill"] } });
        std::fs::write(&base, tokens.to_string()).unwrap();
        let resolver = std::fs::read(root.join("tokens/starter.resolver.json")).unwrap();
        let mut session = Session::open(root).unwrap();
        let mut call = |request| session.handle(&request);
        let captures = json!([
            lined_page(1024.0, false),
            lined_page(390.0, true),
            lined_page(390.0, false)
        ]);
        let import = json!({ "cmd": "import_capture", "captures": captures, "page": null });
        let reply = call(import);
        assert_eq!(reply["ok"], true, "{reply}");
        assert_eq!(reply["report"]["widths"][1]["breakpoint"], "lg", "{reply}");
        assert_eq!(reply["report"]["moved"], 0);
        assert_eq!(reply["apart"], json!([]));
        assert_eq!(
            reply["dark"]["set"],
            json!({ "color.line": "#3a3a40" }),
            "{reply}"
        );
        assert_eq!(reply["dark"]["mode"]["mode"], "dark");
        // The starter's page is another color in dark, so words that can't be
        // read on it there aren't the app's problem.
        assert_eq!(reply["dark"]["left"][0]["token"], "color.surface.default");
        assert_eq!(reply["problems"], json!([]), "{reply}");
        assert_eq!(reply["inOtherModes"], 1);
        assert_eq!(reply["dark"]["problem"], json!(null));
        let dark = root.join("tokens/color-mode/captured-dark.tokens.json");
        assert!(dark.exists());

        // The screen and the values are taken back together.
        assert_eq!(call(json!({ "cmd": "undo" }))["ok"], true);
        assert!(!dark.exists() && !root.join("screens/cart.json").exists());
        assert_eq!(
            std::fs::read(root.join("tokens/starter.resolver.json")).unwrap(),
            resolver
        );
    }

    #[test]
    fn dark_values_that_break_another_screen_are_left_out() {
        use serde_json::json;
        let dir = starter_copy();
        let root = dir.path();
        let base = root.join("tokens/base.tokens.json");
        let mut tokens: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&base).unwrap()).unwrap();
        tokens["color"]["line"] = json!({ "$type": "color", "$value": "#d0d0d5",
            "$extensions": { "io.github.mikepaggi.screens.scopes": ["fill"] } });
        std::fs::write(&base, tokens.to_string()).unwrap();
        let mut session = Session::open(root).unwrap();
        let mut call = |request| session.handle(&request);
        // Dark words on it, which can't be read once it is dark too.
        let other = json!({
            "format": "screens/0", "id": "other", "name": "Other", "width": 390, "height": 844,
            "fill": "{color.line}",
            "children": [{ "id": "words", "type": "text", "text": "Words", "x": 16, "y": 16,
                "modes": {}, "style": { "typography": "{type.body}", "color": "#111111" } }],
        });
        std::fs::write(root.join("screens/other.json"), other.to_string()).unwrap();
        call(json!({ "cmd": "reload" }));
        let captures = json!([lined_page(390.0, false), lined_page(390.0, true)]);
        let import = json!({ "cmd": "import_capture", "captures": captures, "page": null });
        let reply = call(import);
        assert_eq!(reply["ok"], true, "{reply}");
        let why = reply["dark"]["problem"].as_str().unwrap_or_default();
        assert!(why.contains("the rest of the project"), "{reply}");
        assert_eq!(reply["dark"]["mode"], json!(null));
        assert!(
            !root
                .join("tokens/color-mode/captured-dark.tokens.json")
                .exists()
        );
        assert!(root.join("screens/cart.json").exists());
        // It is still one step.
        assert_eq!(call(json!({ "cmd": "undo" }))["ok"], true);
        assert!(!root.join("screens/cart.json").exists());
    }

    #[test]
    fn a_project_is_set_up_without_a_handle() {
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        let app = dir.path().join("web");
        std::fs::create_dir(&app).unwrap();
        std::fs::write(
            app.join("package.json"),
            r#"{ "name": "shop", "dependencies": { "next": "16" } }"#,
        )
        .unwrap();
        let path = CString::new(app.to_str().unwrap()).unwrap();
        let call = |request: serde_json::Value| -> serde_json::Value {
            let request = CString::new(request.to_string()).unwrap();
            unsafe {
                let out = screens_remote_call(path.as_ptr(), request.as_ptr());
                let reply = serde_json::from_str(CStr::from_ptr(out).to_str().unwrap()).unwrap();
                screens_string_free(out);
                reply
            }
        };

        let reply = call(json!({ "cmd": "setup_suggest" }));
        assert_eq!(reply["ok"], true, "{reply}");
        assert_eq!(reply["found"]["apps"][0]["file"], "package.json");
        let mut setup = reply["suggestion"]["setup"].clone();
        assert_eq!(setup["platforms"], json!(["web"]));

        // Another name and place.
        let design = dir.path().join("design");
        let place = call(json!({ "cmd": "setup_place", "name": "My shop", "parent": design }));
        assert_eq!(place["inTheWay"], json!([]));
        assert_eq!(place["codeRoot"], "../../web");
        assert!(!design.exists(), "only create writes");
        setup["name"] = json!("My shop");
        setup["folder"] = place["folder"].clone();
        setup["codeRoot"] = place["codeRoot"].clone();

        let made = call(json!({ "cmd": "setup_create", "setup": setup }));
        assert_eq!(made["ok"], true, "{made}");
        let folder = design.join("My shop.screens");
        assert_eq!(made["screen"], "home");
        unsafe { screens_close(open(&folder)) };

        // Never twice in the same place, and errors name their field.
        let again = call(json!({ "cmd": "setup_create", "setup": setup }));
        assert_eq!(
            (&again["ok"], &again["field"]),
            (&json!(false), &json!("folder"))
        );
        let place = call(json!({ "cmd": "setup_place", "name": "My shop", "parent": design }));
        assert!(
            place["inTheWay"]
                .as_array()
                .unwrap()
                .contains(&json!("screens.json"))
        );
        setup["name"] = json!(" ");
        let unnamed = call(json!({ "cmd": "setup_create", "setup": setup }));
        assert_eq!(unnamed["field"], "name");
    }

    #[test]
    fn the_canvas_lays_out_only_what_an_edit_changed() {
        use serde_json::json;
        let dir = starter_copy();
        let mut s = Session::open(dir.path()).unwrap();
        let modes = screens_core::model::Modes::new();
        let count = s.project.screens.len();
        let draw = |s: &mut Session, shown: Shown| {
            let before = s.laid_out();
            let frames = s.frames(shown, &modes, None, true).unwrap();
            (frames.len(), s.laid_out() - before)
        };
        assert_eq!(draw(&mut s, Shown::AllScreens), (count, count));
        assert_eq!(draw(&mut s, Shown::AllScreens), (count, 0));
        // One screen alone, and beside its other layouts, uses the same ones.
        assert_eq!(draw(&mut s, Shown::Screen("home", None, None)), (1, 0));
        assert_eq!(draw(&mut s, Shown::AllBreakpoints("home", None)), (3, 2));

        let run = |s: &mut Session, req: serde_json::Value| {
            let r = s.handle(&req);
            assert_eq!(r["ok"], true, "{r}");
            r
        };
        let placed = run(&mut s, json!({ "cmd": "all_screens" }));
        assert_eq!(placed["screens"].as_array().unwrap().len(), count);
        assert_eq!(draw(&mut s, Shown::AllScreens), (count, 0));

        let text = |text: &str| json!({ "screen": "home", "node": "title", "field": "text", "value": text });
        let with = |mut req: serde_json::Value, cmd: &str| {
            req["cmd"] = json!(cmd);
            req
        };
        run(&mut s, with(text("Hello"), "set"));
        assert_eq!(draw(&mut s, Shown::AllScreens), (count, 1));
        run(&mut s, json!({ "cmd": "undo" }));
        assert_eq!(draw(&mut s, Shown::AllScreens), (count, 1));

        // A state is a drawing of its own, once it has a look.
        let error = || Shown::Screen("home", None, Some("error"));
        assert_eq!(draw(&mut s, error()), (1, 0));
        run(
            &mut s,
            json!({ "cmd": "set", "screen": "home", "node": "title", "field": "opacity", "value": 0.95, "state": "error" }),
        );
        assert_eq!(draw(&mut s, error()), (1, 1));
        run(&mut s, json!({ "cmd": "undo" }));
        assert_eq!(draw(&mut s, Shown::AllScreens), (count, 1));

        // A change made outside the app, picked up by the next poll.
        let file = dir.path().join("screens/home.json");
        let doc = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, doc.replace("Welcome back", "Welcome again")).unwrap();
        run(&mut s, json!({ "cmd": "reload_if_changed" }));
        assert_eq!(draw(&mut s, Shown::AllScreens), (count, 1));
    }

    /// `props.icon.size` is the prop `icon.size`, not `size` inside `icon`.
    #[test]
    fn a_prop_with_a_dot_in_its_name_is_set_and_undone() {
        use serde_json::json;
        let dir = starter_copy();
        let button = dir.path().join("components/button.json");
        let doc = std::fs::read_to_string(&button).unwrap();
        let mut doc: serde_json::Value = serde_json::from_str(&doc).unwrap();
        doc["props"]["icon.size"] = json!({ "type": "number", "default": 16 });
        std::fs::write(&button, doc.to_string()).unwrap();
        let home = dir.path().join("screens/home.json");
        let before = std::fs::read_to_string(&home).unwrap();
        let mut s = Session::open(dir.path()).unwrap();
        let r = s.handle(&json!({
            "cmd": "set", "screen": "home", "node": "sign-in", "field": "props.icon.size", "value": 24
        }));
        assert_eq!(r["ok"], true, "{r}");
        let after = std::fs::read_to_string(&home).unwrap();
        assert!(after.contains("\"icon.size\": 24"), "{after}");
        s.handle(&json!({ "cmd": "undo" }));
        assert_eq!(std::fs::read_to_string(&home).unwrap(), before);
    }

    #[test]
    fn a_span_is_one_undo_step() {
        use serde_json::json;
        let dir = starter_copy();
        let mut s = Session::open(dir.path()).unwrap();
        let words = "Sign in";
        let before = s.handle(&json!({ "cmd": "screen", "screen": "home" }));
        let r = s.handle(&json!({
            "cmd": "add_span", "screen": "home", "node": "subtitle", "words": words,
            "span": { "link": true, "style": { "underline": true } }
        }));
        assert_eq!(
            (&r["ok"], &r["span"]),
            (&json!(true), &json!("sign-in")),
            "{r}"
        );
        let shown = s.handle(&json!({ "cmd": "a11y", "screen": "home" }));
        let links = shown["readingOrder"].as_array().unwrap().iter();
        let links: Vec<_> = links.filter(|e| e["role"] == "link").collect();
        assert_eq!(links[0]["name"], words, "{shown}");
        assert!(!links[0]["rects"].as_array().unwrap().is_empty());
        let r = s.handle(&json!({ "cmd": "remove_span", "screen": "home", "node": "subtitle", "name": "sign-in" }));
        assert_eq!(r["ok"], true, "{r}");
        s.handle(&json!({ "cmd": "undo" }));
        s.handle(&json!({ "cmd": "undo" }));
        let after = s.handle(&json!({ "cmd": "screen", "screen": "home" }));
        assert_eq!(after["document"], before["document"]);
    }

    #[test]
    fn promote_to_token_is_one_undo_step() {
        let dir = starter_copy();
        let h = open(dir.path());
        let tokens = dir.path().join("tokens/base.tokens.json");
        let before = std::fs::read_to_string(&tokens).unwrap();
        let r = call(
            h,
            serde_json::json!({ "cmd": "set", "screen": "home", "node": "card", "field": "radius", "value": 14, "force": true }),
        );
        assert_eq!(r["ok"], true, "{r}");
        let r = call(
            h,
            serde_json::json!({ "cmd": "promote_to_token", "screen": "home", "node": "card", "field": "radius", "token": "radius.card" }),
        );
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(r["file"], "tokens/base.tokens.json");
        assert_eq!(r["reference"], "{radius.card}");
        let list = call(h, serde_json::json!({ "cmd": "tokens" })).to_string();
        assert!(list.contains("radius.card"), "{list}");
        let doc = call(
            h,
            serde_json::json!({ "cmd": "document", "screen": "home" }),
        );
        assert!(doc["document"].to_string().contains("{radius.card}"));

        // A token reference can't be promoted again.
        let again = call(
            h,
            serde_json::json!({ "cmd": "promote_to_token", "screen": "home", "node": "card", "field": "radius", "token": "radius.other" }),
        );
        assert_eq!(again["ok"], false);

        // One undo puts back both the raw value and the token file.
        let u = call(h, serde_json::json!({ "cmd": "undo" }));
        assert_eq!(u["ok"], true, "{u}");
        assert_eq!(std::fs::read_to_string(&tokens).unwrap(), before);
        let doc = call(
            h,
            serde_json::json!({ "cmd": "document", "screen": "home" }),
        );
        assert!(!doc["document"].to_string().contains("{radius.card}"));
        let list = call(h, serde_json::json!({ "cmd": "tokens" })).to_string();
        assert!(!list.contains("radius.card"), "{list}");
        unsafe { screens_close(h) };
    }

    #[test]
    fn history_says_whether_there_is_a_step() {
        use serde_json::json;
        let dir = starter_copy();
        let h = open(dir.path());
        let steps = || {
            let r = call(h, json!({ "cmd": "history" }));
            (r["undo"] == true, r["redo"] == true)
        };
        assert_eq!(steps(), (false, false));
        let set = json!({ "cmd": "set", "screen": "home", "node": "title", "field": "text", "value": "Hi" });
        assert_eq!(call(h, set)["ok"], true);
        assert_eq!(steps(), (true, false));
        assert_eq!(call(h, json!({ "cmd": "undo" }))["ok"], true);
        assert_eq!(steps(), (false, true));
        assert_eq!(call(h, json!({ "cmd": "redo" }))["ok"], true);
        assert_eq!(steps(), (true, false));
        unsafe { screens_close(h) };
    }

    #[test]
    fn string_edits_are_one_undo_step_over_every_file() {
        use serde_json::json;
        let dir = starter_copy();
        let h = open(dir.path());
        let read = |file: &str| std::fs::read_to_string(dir.path().join(file)).ok();
        let files = || ["screens/home.json", "strings/en.arb", "strings/de.arb"].map(read);
        let before = files();
        let list =
            json!([{ "node": "title", "id": "welcome" }, { "node": "subtitle", "id": "intro" }]);
        let mut steps = vec![before];
        for req in [
            json!({ "cmd": "extract_strings", "screen": "home", "strings": list }),
            json!({ "cmd": "set_strings", "strings": { "welcome": "Willkommen", "intro": "Los" }, "locale": "de" }),
            json!({ "cmd": "set", "screen": "home", "node": "title", "field": "text", "value": "{strings.intro}" }),
            json!({ "cmd": "set_strings", "strings": { "welcome": null } }),
        ] {
            let r = call(h, req);
            assert_eq!(r["ok"], true, "{r}");
            steps.push(files());
        }
        for step in steps.iter().rev().skip(1) {
            assert_eq!(call(h, json!({ "cmd": "undo" }))["ok"], true);
            assert_eq!(files(), *step);
        }
        for step in &steps[1..] {
            assert_eq!(call(h, json!({ "cmd": "redo" }))["ok"], true);
            assert_eq!(files(), *step);
        }
        unsafe { screens_close(h) };
    }

    #[test]
    fn extracting_from_a_component_is_one_step_checked_on_every_screen() {
        use serde_json::json;
        let dir = starter_copy();
        let nav = dir.path().join("components/nav-bar.json");
        let english = dir.path().join("strings/en.arb");
        let h = open(dir.path());
        let files = || [&nav, &english].map(|f| std::fs::read_to_string(f).ok());
        let extract = |more: serde_json::Value| {
            let mut req = json!({ "cmd": "extract_strings", "component": "nav-bar" });
            let more = more.as_object().unwrap().clone();
            req.as_object_mut().unwrap().extend(more);
            call(h, req)
        };
        let before = files();
        let list = json!([
            { "node": "back-label", "id": "nav_back" },
            { "node": "back", "field": "a11y.label", "id": "nav_back" },
            { "prop": "title", "id": "nav_title" }
        ]);
        let r = extract(json!({ "strings": list }));
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(r["diagnostics"], json!([]));
        let after = files();
        assert_ne!(after, before);
        for (step, want) in [("undo", &before), ("redo", &after), ("undo", &before)] {
            assert_eq!(call(h, json!({ "cmd": step }))["ok"], true);
            assert_eq!(files(), *want);
        }

        // One bad entry undoes the rest, and unclear requests write nothing.
        let back = json!({ "node": "back-label", "id": "nav_back" });
        for (more, says) in [
            (
                json!({ "strings": [back, { "node": "nope", "id": "x" }] }),
                "nope",
            ),
            (
                json!({ "strings": [back, { "id": "x" }] }),
                "`node` or a `prop`",
            ),
            (
                json!({ "strings": [{ "node": "back", "prop": "title", "id": "x" }] }),
                "`node` or a `prop`",
            ),
            (
                json!({ "strings": [{ "prop": "title", "field": "text", "id": "x" }] }),
                "`field`",
            ),
            (json!({ "strings": [back], "screen": "home" }), "not both"),
            (
                json!({ "strings": [back], "breakpoint": "md" }),
                "no breakpoints",
            ),
            (
                json!({ "strings": [back], "component": "nope" }),
                "does not exist",
            ),
            (
                json!({ "strings": [{ "prop": "label", "id": "x" }], "component": null, "screen": "home" }),
                "props.label",
            ),
        ] {
            let r = extract(more);
            assert_eq!(r["ok"], false, "{r}");
            assert!(r["error"].as_str().unwrap().contains(says), "{says}: {r}");
            assert_eq!(files(), before);
        }

        // The button's name would be empty, which shows on the screens that use
        // the component and not in its own file.
        let nameless = json!({ "@@locale": "en", "x": "{n}", "@x": { "placeholders": { "n": { "example": "" } } } });
        std::fs::create_dir_all(english.parent().unwrap()).unwrap();
        std::fs::write(&english, nameless.to_string()).unwrap();
        let mut doc: serde_json::Value = serde_json::from_str(before[0].as_ref().unwrap()).unwrap();
        doc["root"]["children"][0]["a11y"]["label"] = json!("{n}");
        doc["root"]["children"][0]["children"][0]["text"] = json!("{n}");
        std::fs::write(&nav, doc.to_string()).unwrap();
        call(h, json!({ "cmd": "reload_if_changed" }));
        let now = files();
        let list = json!([
            { "node": "back", "field": "a11y.label", "id": "x" }, { "node": "back-label", "id": "x" }
        ]);
        let r = extract(json!({ "strings": list }));
        assert_eq!(r["ok"], false, "{r}");
        assert!(
            r["error"]
                .as_str()
                .unwrap()
                .contains("screens/settings.json"),
            "{r}"
        );
        assert_eq!(files(), now);
        assert_eq!(
            extract(json!({ "strings": list, "force": true }))["ok"],
            true
        );
        unsafe { screens_close(h) };
    }

    #[test]
    fn typing_a_translation_shows_before_it_is_saved() {
        use serde_json::json;
        let dir = starter_copy();
        let h = open(dir.path());
        let list = json!([{ "node": "title", "id": "welcome" }]);
        call(
            h,
            json!({ "cmd": "extract_strings", "screen": "home", "strings": list }),
        );
        call(
            h,
            json!({ "cmd": "set_strings", "strings": { "welcome": "Hallo" }, "locale": "de" }),
        );
        let file = dir.path().join("strings/de.arb");
        let before = std::fs::read_to_string(&file).unwrap();
        let shown = |cmd: &str, texts: serde_json::Value| {
            let r = call(
                h,
                json!({ "cmd": cmd, "screen": "home", "node": "title", "locale": "de", "strings": texts, "stringsLocale": "de" }),
            );
            assert_eq!(r["ok"], true, "{r}");
            r["screen"].to_string()
        };
        assert!(shown("preview", json!({ "welcome": "Willkommen" })).contains("Willkommen"));
        // Emptied, it shows the source text again.
        assert!(shown("preview", json!({ "welcome": null })).contains("Welcome back"));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
        call(h, json!({ "cmd": "end_preview" }));
        assert!(shown("screen", json!(null)).contains("Hallo"));
        unsafe { screens_close(h) };
    }

    #[test]
    fn a_screen_says_what_does_not_fit_in_the_language_shown() {
        use serde_json::json;
        let dir = starter_copy();
        let h = open(dir.path());
        let list = json!([{ "node": "title", "id": "welcome" }]);
        call(
            h,
            json!({ "cmd": "extract_strings", "screen": "home", "strings": list }),
        );
        let long = json!({ "welcome": "Donaudampfschifffahrt" });
        call(
            h,
            json!({ "cmd": "set_strings", "strings": long, "locale": "de" }),
        );
        call(
            h,
            json!({ "cmd": "set", "screen": "home", "node": "title", "field": "width", "value": 200 }),
        );
        let shown = |locale: serde_json::Value, bp: serde_json::Value| {
            call(
                h,
                json!({ "cmd": "screen", "screen": "home", "locale": locale, "breakpoint": bp }),
            )
        };
        let german = shown(json!("de"), json!(null));
        assert_eq!(
            german["textProblems"][0]["code"], "text-broken-word",
            "{german}"
        );
        assert_eq!(german["textProblems"][0]["node"], "title");
        // The checks of the whole screen are in the source language.
        assert!(
            !german["diagnostics"].to_string().contains("text-"),
            "{german}"
        );
        assert_eq!(shown(json!(null), json!(null))["textProblems"], json!([]));
        // Checking the project looks at every language.
        let checked = call(h, json!({ "cmd": "validate" }));
        let all = checked["diagnostics"].as_array().unwrap();
        let found = all.iter().find(|d| d["code"] == "text-broken-word");
        assert_eq!(found.unwrap()["locale"], "de", "{checked}");
        // It goes with a preview, before anything is saved.
        let r = call(
            h,
            json!({ "cmd": "preview", "screen": "home", "node": "title", "strings": { "welcome": "Hallo" }, "stringsLocale": "de", "locale": "de" }),
        );
        assert_eq!(r["textProblems"], json!([]), "{r}");
        unsafe { screens_close(h) };
    }

    #[test]
    fn image_tokens_have_a_file_and_a_name() {
        let example = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/multi-brand.screens"
        );
        let h = open(std::path::Path::new(example));
        let r = call(
            h,
            serde_json::json!({ "cmd": "tokens", "field": "src", "modes": { "brand": "ember" } }),
        );
        let rows = r["tokens"].as_array().unwrap();
        // The brand's own files are alias targets only.
        assert_eq!(rows.len(), 1, "{r}");
        assert_eq!(rows[0]["path"], "image.logo");
        assert_eq!(rows[0]["value"], "assets/logos/ember-on-light.png");
        assert_eq!(rows[0]["label"], "Ember");
        unsafe { screens_close(h) };
    }

    #[test]
    fn motion_tokens_have_a_value_and_its_words() {
        use serde_json::json;
        let dir = starter_copy();
        let h = open(dir.path());
        let r = call(
            h,
            json!({ "cmd": "create_tokens", "tokens": {
                "motion.fast": { "$type": "duration", "$value": { "value": 0.15, "unit": "s" } },
                "motion.out": { "$type": "cubicBezier", "$value": [0, 0, 0.2, 1] },
                "motion.enter": { "$type": "transition",
                    "$value": { "duration": "{motion.fast}", "delay": "50ms", "timingFunction": "{motion.out}" } },
            } }),
        );
        assert_eq!(r["ok"], true, "{r}");
        let r = call(h, json!({ "cmd": "tokens" }));
        let rows = r["tokens"].as_array().unwrap();
        let row = |path: &str| rows.iter().find(|t| t["path"] == path).unwrap();
        assert_eq!(row("motion.fast")["value"], 150.0);
        assert_eq!(row("motion.fast")["text"], "150 ms");
        assert_eq!(row("motion.out")["value"], json!([0.0, 0.0, 0.2, 1.0]));
        let enter =
            json!({ "duration": 150.0, "delay": 50.0, "timingFunction": [0.0, 0.0, 0.2, 1.0] });
        assert_eq!(row("motion.enter")["value"], enter);
        let words = "150 ms, after 50 ms, curve 0, 0, 0.2, 1";
        assert_eq!(row("motion.enter")["text"], words);
        let r = call(h, json!({ "cmd": "token", "token": "motion.enter" }));
        assert_eq!(r["token"]["text"], words, "{r}");
        unsafe { screens_close(h) };
    }

    #[test]
    fn a_token_comes_with_its_modes_and_uses() {
        use serde_json::json;
        let dir = starter_copy();
        let h = open(dir.path());
        let project = call(h, json!({ "cmd": "project" }));
        assert_eq!(project["designSystem"]["name"], "Starter", "{project}");
        let r = call(
            h,
            json!({ "cmd": "token", "token": "color.text.primary", "modes": { "color-mode": "dark" } }),
        );
        assert_eq!(r["token"]["file"], "tokens/color-mode/dark.tokens.json");
        let modes = &r["collections"][0];
        assert_eq!(modes["name"], "color-mode", "{r}");
        let values = modes["values"].as_array().unwrap();
        assert_eq!(values.len(), 2);
        assert_ne!(values[0]["token"]["value"], values[1]["token"]["value"]);
        assert_eq!(values[1]["token"]["value"], r["token"]["value"]);
        assert!(!r["uses"].as_array().unwrap().is_empty(), "{r}");
        let missing = call(h, json!({ "cmd": "token", "token": "color.nope" }));
        assert_eq!(missing["ok"], false, "{missing}");
        unsafe { screens_close(h) };
    }

    #[test]
    fn tokens_for_a_field_follow_their_scopes() {
        let dir = starter_copy();
        let h = open(dir.path());
        let r = call(h, serde_json::json!({ "cmd": "tokens", "field": "radius" }));
        let paths: Vec<&str> = r["tokens"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["path"].as_str().unwrap())
            .collect();
        assert_eq!(paths, ["radius.full", "radius.md", "radius.sm"], "{r}");
        let all = call(h, serde_json::json!({ "cmd": "tokens" }));
        let row = |path: &str| {
            all["tokens"]
                .as_array()
                .unwrap()
                .iter()
                .find(|t| t["path"] == path)
                .unwrap()
                .clone()
        };
        assert_eq!(
            row("space.md")["fields"],
            serde_json::json!(["layout.gap", "layout.padding"])
        );
        assert_eq!(
            row("space.md")["scopes"],
            serde_json::json!(["gap", "padding"])
        );
        // Primitives are alias targets only.
        assert_eq!(row("color.blue.600")["fields"], serde_json::json!([]));
        // Unscoped tokens fit every field of their type; untyped ones none.
        assert!(row("typography.body").get("scopes").is_none());
        let bad = call(h, serde_json::json!({ "cmd": "tokens", "field": "x" }));
        assert_eq!(bad["ok"], false, "{bad}");
        unsafe { screens_close(h) };
    }

    #[test]
    fn spacing_snaps_to_tokens_and_reads_back() {
        use serde_json::json;
        let dir = starter_copy();
        let h = open(dir.path());
        let snap = |mut req: serde_json::Value| {
            req["cmd"] = "snap".into();
            call(h, req)
        };
        let r = snap(json!({ "field": "layout.gap", "value": 13 }));
        assert_eq!(
            r["snap"],
            json!({ "token": "space.md", "reference": "{space.md}", "value": 16.0 })
        );
        // Sizes are those of the modes given.
        let r =
            snap(json!({ "field": "layout.gap", "value": 13, "modes": { "density": "compact" } }));
        assert_eq!(r["snap"]["value"], 12.0, "{r}");
        let r = snap(json!({ "field": "layout.padding.top", "value": 16, "step": "next" }));
        assert_eq!(r["snap"]["token"], "space.lg", "{r}");
        let r =
            snap(json!({ "field": "layout.gap", "value": 4, "step": "previous", "none": true }));
        assert_eq!(
            r["snap"],
            json!({ "token": null, "reference": null, "value": 0.0 })
        );
        let r = snap(json!({ "field": "layout.gap", "value": 4, "step": "previous" }));
        assert_eq!((&r["snap"], &r["tokens"]), (&json!(null), &json!(true)));
        assert_eq!(snap(json!({ "field": "fill", "value": 4 }))["ok"], false);
        // With a reach, sizes between tokens stay raw.
        let r = snap(json!({ "field": "layout.gap", "value": 17, "reach": 4 }));
        assert_eq!(r["snap"]["token"], "space.md", "{r}");
        let r = snap(json!({ "field": "layout.gap", "value": 19.8, "reach": 4 }));
        assert_eq!(
            r["snap"],
            json!({ "token": null, "reference": null, "value": 20.0 })
        );

        // A preview stays up while a drag asks for the next step and the
        // areas to draw.
        let card = json!({ "cmd": "spacing", "screen": "home", "node": "card" });
        let set = json!({ "cmd": "preview", "screen": "home", "node": "card",
            "field": "layout.padding.top", "value": "{space.xl}" });
        assert_eq!(call(h, set.clone())["rejected"], json!([]));
        snap(json!({ "field": "layout.padding.top", "value": 30 }));
        let r = call(h, card.clone());
        assert_eq!(
            r["spacing"]["padding"],
            json!({ "top": 32.0, "right": 16.0, "bottom": 16.0, "left": 16.0 })
        );
        assert_eq!(r["spacing"]["gaps"].as_array().unwrap().len(), 1);
        call(h, json!({ "cmd": "end_preview" }));
        assert_eq!(call(h, card)["spacing"]["padding"]["top"], 16.0);
        let title = json!({ "cmd": "spacing", "screen": "home", "node": "title" });
        assert_eq!(call(h, title)["spacing"], json!(null));
        unsafe { screens_close(h) };
    }

    #[test]
    fn reset_layer_only_clears_the_selected_scope_in_one_step() {
        use serde_json::json;
        let dir = starter_copy();
        let h = open(dir.path());
        let read = || call(h, json!({"cmd":"screen","screen":"home","breakpoint":"md"}));
        let before = read()["overrides"].clone();
        let reset = json!({"cmd":"reset_layer","screen":"home","node":"page","breakpoint":"md"});
        assert_eq!(call(h, reset)["ok"], true);
        let after = read();
        assert!(after["overrides"]["page"].is_null());
        assert_eq!(after["overrides"]["intro"], before["intro"]);
        assert_eq!(call(h, json!({"cmd":"undo"}))["ok"], true);
        assert_eq!(read()["overrides"], before);
        for cmd in ["preview", "set"] {
            for (field, value) in [("style.fontSize", 0), ("style.fontWeight", 1001)] {
                let change =
                    json!({"cmd":cmd,"screen":"home","node":"title","field":field,"value":value});
                assert_eq!(call(h, change)["ok"], false);
            }
        }
        unsafe { screens_close(h) };
    }

    #[test]
    fn create_component_is_one_undo_step() {
        let dir = starter_copy();
        let h = open(dir.path());
        let file = dir.path().join("components/whats-new-card.json");
        let r = call(
            h,
            serde_json::json!({ "cmd": "create_component", "screen": "home", "node": "card", "id": "whats-new-card", "name": "What's new card" }),
        );
        assert_eq!(r["ok"], true, "{r}");
        let component: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        // Texts became props with their old text as the default.
        let props = component["props"].as_object().unwrap();
        assert!(!props.is_empty(), "{component}");
        let doc = call(
            h,
            serde_json::json!({ "cmd": "document", "screen": "home" }),
        );
        let text = doc["document"].to_string();
        assert!(text.contains("\"component\":\"whats-new-card\""), "{text}");
        // It still draws: the instance resolves.
        let screen = call(h, serde_json::json!({ "cmd": "screen", "screen": "home" }));
        assert_eq!(screen["ok"], true, "{screen}");

        let again = call(
            h,
            serde_json::json!({ "cmd": "create_component", "screen": "home", "node": "page", "id": "whats-new-card", "name": "X" }),
        );
        assert_eq!(again["ok"], false);

        // One undo removes the component and restores the layer.
        let u = call(h, serde_json::json!({ "cmd": "undo" }));
        assert_eq!(u["ok"], true, "{u}");
        assert!(!file.exists());
        let doc = call(
            h,
            serde_json::json!({ "cmd": "document", "screen": "home" }),
        );
        assert!(!doc["document"].to_string().contains("whats-new-card"));
        // And redo brings both back.
        call(h, serde_json::json!({ "cmd": "redo" }));
        assert!(file.exists());
        unsafe { screens_close(h) };
    }

    #[test]
    fn a_component_state_is_one_undo_step() {
        let dir = starter_copy();
        let h = open(dir.path());
        let file = dir.path().join("components/button.json");
        let read = || std::fs::read_to_string(&file).unwrap();
        let before = read();
        let set = |overrides: serde_json::Value| {
            call(
                h,
                serde_json::json!({ "cmd": "set_component_state", "component": "button", "name": "disabled", "overrides": overrides }),
            )
        };
        let r = set(serde_json::json!({ "label": { "opacity": 0.5 } }));
        assert_eq!(r["ok"], true, "{r}");
        let after = read();
        assert_ne!(after, before);
        call(h, serde_json::json!({ "cmd": "undo" }));
        assert_eq!(read(), before);
        call(h, serde_json::json!({ "cmd": "redo" }));
        assert_eq!(read(), after);
        // One that adds errors is not written.
        let r = set(serde_json::json!({ "gone": { "opacity": 0.5 } }));
        assert_eq!(r["ok"], false, "{r}");
        assert_eq!(read(), after);
        unsafe { screens_close(h) };
    }

    #[test]
    fn comments_are_listed_resolved_and_undone() {
        let dir = starter_copy();
        let h = open(dir.path());
        let r = call(
            h,
            serde_json::json!({ "cmd": "add_comment", "screen": "home", "node": "title", "text": "Shorter title?" }),
        );
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(r["comment"], "c1");
        let open_ = |h| {
            call(h, serde_json::json!({ "cmd": "comments" }))["comments"]
                .as_array()
                .unwrap()
                .len()
        };
        assert_eq!(open_(h), 1);
        call(
            h,
            serde_json::json!({ "cmd": "resolve_comment", "screen": "home", "comment": "c1" }),
        );
        assert_eq!(open_(h), 0);
        let all = call(h, serde_json::json!({ "cmd": "comments", "all": true }));
        assert_eq!(all["comments"][0]["comment"]["resolved"], true);
        // Each comment change is an undo step.
        call(h, serde_json::json!({ "cmd": "undo" }));
        assert_eq!(open_(h), 1);
        call(h, serde_json::json!({ "cmd": "undo" }));
        assert_eq!(open_(h), 0);
        unsafe { screens_close(h) };
    }

    #[test]
    fn a_comment_keeps_an_edit_made_outside_just_before() {
        let dir = starter_copy();
        let h = open(dir.path());
        // Nothing has looked for changes since, as `reload_if_changed` would.
        let file = dir.path().join("screens/home.json");
        let edited = std::fs::read_to_string(&file)
            .unwrap()
            .replace("Welcome back", "Good to see you");
        std::fs::write(&file, edited).unwrap();
        let r = call(
            h,
            serde_json::json!({ "cmd": "add_comment", "screen": "home", "node": "title", "text": "Shorter?", "author": "Sam" }),
        );
        assert_eq!(r["ok"], true, "{r}");
        let after = std::fs::read_to_string(&file).unwrap();
        assert!(
            after.contains("Good to see you") && after.contains("Shorter?"),
            "{after}"
        );
        unsafe { screens_close(h) };
    }

    #[test]
    fn new_screen_from_a_template_is_one_undo_step() {
        let dir = starter_copy();
        // starter_copy only copies the folders it knows; add the templates.
        let templates = Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/starter.screens/templates"
        ));
        std::fs::create_dir_all(dir.path().join("templates")).unwrap();
        for e in std::fs::read_dir(templates).unwrap().flatten() {
            std::fs::copy(e.path(), dir.path().join("templates").join(e.file_name())).unwrap();
        }
        let h = open(dir.path());
        let list = call(h, serde_json::json!({ "cmd": "templates" }));
        let ids: Vec<&str> = list["templates"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["blank", "form", "list"]);

        let r = call(
            h,
            serde_json::json!({ "cmd": "new_screen", "id": "checkout", "name": "Checkout", "template": "form" }),
        );
        assert_eq!(r["ok"], true, "{r}");
        assert!(dir.path().join("screens/checkout.json").is_file());
        let screen = call(
            h,
            serde_json::json!({ "cmd": "screen", "screen": "checkout" }),
        );
        assert_eq!(screen["ok"], true, "{screen}");

        let again = call(
            h,
            serde_json::json!({ "cmd": "new_screen", "id": "checkout", "name": "Checkout" }),
        );
        assert_eq!(again["ok"], false);

        call(h, serde_json::json!({ "cmd": "undo" }));
        assert!(!dir.path().join("screens/checkout.json").exists());
        unsafe { screens_close(h) };
    }

    #[test]
    fn an_exploration_is_one_undo_step_and_names_the_final_screen() {
        use serde_json::json;
        let dir = starter_copy();
        let h = open(dir.path());
        let explore = json!({ "cmd": "new_screen", "area": "exploration", "from": "home", "id": "home-b", "name": "Home B" });
        let r = call(h, explore.clone());
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(r["area"], "exploration");
        assert_eq!(r["explores"], "home");
        let file = dir.path().join("explorations/home-b.json");
        assert!(file.is_file());
        assert_eq!(call(h, explore)["ok"], false);

        let project = call(h, json!({ "cmd": "project" }));
        let screens = project["screens"].as_array().unwrap();
        assert!(screens.iter().all(|s| s["area"] == "production"));
        assert_eq!(screens[0]["explorations"], json!(["home-b"]));
        assert_eq!(project["explorations"][0]["explores"], "home");

        // Raw values are kept there, and still refused in production.
        let raw = |id: &str| {
            call(
                h,
                json!({ "cmd": "set", "screen": id, "node": "card", "field": "fill", "value": "#f5f6f8" }),
            )
        };
        assert_eq!(raw("home")["ok"], false);
        assert_eq!(raw("home-b")["ok"], true);
        // So is text that can't be read.
        let pale = json!({ "cmd": "set", "screen": "home-b", "node": "title", "field": "style.color", "value": "#dddddd" });
        assert_eq!(call(h, pale)["ok"], false);

        call(h, json!({ "cmd": "undo" }));
        call(h, json!({ "cmd": "undo" }));
        assert!(!file.exists());

        // An idea with no production screen has no final version.
        let r = call(
            h,
            json!({ "cmd": "new_screen", "area": "exploration", "id": "idea", "name": "Idea" }),
        );
        assert_eq!(r["ok"], true, "{r}");
        assert!(r.as_object().unwrap().contains_key("explores") && r["explores"].is_null());
        for bad in [
            json!({ "area": "draft" }),
            json!({ "from": "home", "template": "form" }),
            json!({ "from": "gone" }),
        ] {
            let mut request = json!({ "cmd": "new_screen", "id": "x", "name": "X" });
            let fields = bad.as_object().unwrap().clone();
            request.as_object_mut().unwrap().extend(fields);
            assert_eq!(call(h, request)["ok"], false, "{bad}");
        }
        unsafe { screens_close(h) };
    }

    #[test]
    fn promoting_is_one_undo_step_and_refused_until_ready() {
        use serde_json::json;
        let dir = starter_copy();
        let h = open(dir.path());
        let r = call(
            h,
            json!({ "cmd": "new_screen", "area": "exploration", "from": "home" }),
        );
        assert_eq!((&r["id"], &r["name"]), (&json!("home-b"), &json!("Home B")));
        let fill = |value: &str| {
            let r = call(
                h,
                json!({ "cmd": "set", "screen": "home-b", "node": "card", "field": "fill", "value": value }),
            );
            assert_eq!(r["ok"], true, "{r}");
        };
        let files = || {
            ["screens/home.json", "explorations/home-b.json"]
                .map(|f| std::fs::read(dir.path().join(f)).ok())
        };
        fill("#f5f6f8");
        let before = files();
        let check = json!({ "cmd": "promote", "screen": "home-b", "check": true });
        let r = call(h, check.clone());
        assert_eq!((&r["ready"], &r["replaces"]), (&json!(false), &json!(true)));
        // `force` makes no difference.
        let r = call(
            h,
            json!({ "cmd": "promote", "screen": "home-b", "force": true }),
        );
        assert_eq!(r["ok"], false);
        assert!(r["error"].as_str().unwrap().contains("raw-value"), "{r}");
        assert_eq!(files(), before);

        fill("{color.surface.default}");
        let before = files();
        assert_eq!(call(h, check)["ready"], true);
        assert_eq!(files(), before);
        let r = call(h, json!({ "cmd": "promote", "screen": "home-b" }));
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(r["screen"], "home");
        assert_eq!(r["replaced"], true);
        assert_eq!(r["area"], "production");
        assert!(files()[1].is_none());
        let after = files();

        call(h, json!({ "cmd": "undo" }));
        assert_eq!(files(), before);
        let r = call(h, json!({ "cmd": "screen", "screen": "home-b" }));
        assert_eq!(r["explores"], "home", "{r}");
        call(h, json!({ "cmd": "redo" }));
        assert_eq!(files(), after);
        unsafe { screens_close(h) };
    }

    /// Every file in the folders that section commands write.
    fn section_files(dir: &Path) -> Vec<(String, String)> {
        let mut files = vec!["screens.json".to_owned()];
        for folder in ["sections", "screens", "explorations"] {
            let read = std::fs::read_dir(dir.join(folder)).into_iter().flatten();
            let names = read.map(|e| e.unwrap().file_name().into_string().unwrap());
            files.extend(names.map(|name| format!("{folder}/{name}")));
        }
        files.sort();
        let text = |f: &String| std::fs::read_to_string(dir.join(f)).unwrap();
        files.into_iter().map(|f| (f.clone(), text(&f))).collect()
    }

    #[test]
    fn a_views_platforms_are_drawn_together() {
        use serde_json::json;
        let dir = starter_copy();
        let mut s = Session::open(dir.path()).unwrap();
        for (screen, platform) in [("home", "ios"), ("settings", "ipados")] {
            let r = s.handle(
                &json!({ "cmd": "set_view", "screen": screen, "view": "main", "platform": platform }),
            );
            assert_eq!(r["ok"], true, "{r}");
        }
        let modes = s.preview_modes(None).unwrap();
        // Neither has the state, so each is drawn as the normal design.
        let shown = Shown::AllPlatforms("settings", Some("error"));
        assert_eq!(s.frames(shown, &modes, None, false).unwrap().len(), 2);
        // Moving one with the other is one step.
        let before = section_files(dir.path());
        let r = s.handle(&json!({ "cmd": "place_screen", "screen": "home", "with": ["settings"], "section": null, "index": 1 }));
        assert_eq!(r["ok"], true, "{r}");
        assert_ne!(section_files(dir.path()), before);
        assert_eq!(s.handle(&json!({ "cmd": "undo" }))["ok"], true);
        assert_eq!(section_files(dir.path()), before);
    }

    #[test]
    fn each_section_edit_is_one_undo_step() {
        use serde_json::json;
        let dir = starter_copy();
        let h = open(dir.path());
        let project = || call(h, json!({ "cmd": "project" }));
        assert_eq!(project()["sections"], json!([]));
        assert!(!project()["screens"].to_string().contains("\"section\""));

        let mut steps = vec![section_files(dir.path())];
        for req in [
            json!({ "cmd": "new_section", "name": "Main flow", "screens": ["settings", "home"], "notes": { "goal": { "text": "Keep it short", "after": "home" } } }),
            json!({ "cmd": "new_screen", "area": "exploration", "from": "home" }),
            // Takes screens out of the other section, so it writes two files.
            json!({ "cmd": "new_section", "id": "ideas", "name": "Ideas", "screens": ["home-b", "home"] }),
            json!({ "cmd": "reorder_section", "section": "main-flow", "index": 0 }),
            json!({ "cmd": "promote", "screen": "home-b" }),
            // Two section files and the screen order.
            json!({ "cmd": "place_screen", "screen": "home", "section": "main-flow", "index": 1 }),
            json!({ "cmd": "place_screen", "screen": "home", "section": null, "index": 0 }),
            json!({ "cmd": "set_section", "section": "ideas", "columns": 2 }),
            json!({ "cmd": "remove_section", "section": "main-flow" }),
        ] {
            let r = call(h, req.clone());
            assert_eq!(r["ok"], true, "{req}: {r}");
            steps.push(section_files(dir.path()));
            assert_ne!(steps[steps.len() - 1], steps[steps.len() - 2], "{req}");
        }
        for step in steps.iter().rev().skip(1) {
            assert_eq!(call(h, json!({ "cmd": "undo" }))["ok"], true);
            assert_eq!(section_files(dir.path()), *step);
        }
        for step in &steps[1..] {
            assert_eq!(call(h, json!({ "cmd": "redo" }))["ok"], true);
            assert_eq!(section_files(dir.path()), *step);
        }
        unsafe { screens_close(h) };
    }

    #[test]
    fn section_edits_are_checked_and_shown() {
        use serde_json::json;
        let dir = starter_copy();
        let h = open(dir.path());
        let r = call(
            h,
            json!({ "cmd": "new_section", "name": "Main", "screens": ["settings", "home"], "columns": 2 }),
        );
        let main = json!({ "id": "main", "name": "Main", "file": "sections/main.json", "screens": ["home", "settings"], "columns": 2, "notes": [] });
        assert_eq!((&r["section"], &r["diagnostics"]), (&main, &json!([])));
        let project = call(h, json!({ "cmd": "project" }));
        assert_eq!(project["sections"], json!([main]));
        assert_eq!(project["screens"][0]["section"], "main");

        let before = section_files(dir.path());
        for bad in [
            json!({ "cmd": "set_section", "section": "main", "columns": 0 }),
            json!({ "cmd": "set_section", "section": "main", "columns": -1 }),
            json!({ "cmd": "set_section", "section": "main", "add": ["gone"] }),
            json!({ "cmd": "set_section", "section": "main", "notes": { "n": { "txt": "x" } } }),
            json!({ "cmd": "set_section", "section": "gone", "name": "X" }),
            json!({ "cmd": "new_section", "id": "main", "name": "Main" }),
            json!({ "cmd": "new_section", "id": 3, "name": "Main" }),
            json!({ "cmd": "reorder_section", "section": "gone", "index": 0 }),
            json!({ "cmd": "remove_section", "section": "gone" }),
        ] {
            let r = call(h, bad.clone());
            assert_eq!(r["ok"], false, "{bad}");
            assert_eq!(section_files(dir.path()), before, "{bad}");
        }
        let project = call(h, json!({ "cmd": "project" }));
        assert_eq!(project["sections"], json!([main]));

        // One written by another program is picked up, and can be undone.
        std::thread::sleep(std::time::Duration::from_millis(10));
        let file = dir.path().join("sections/other.json");
        let other =
            json!({ "format": "screens/0", "id": "other", "name": "Other", "screens": ["home"] });
        std::fs::write(&file, other.to_string()).unwrap();
        call(h, json!({ "cmd": "reload_if_changed" }));
        let checks = call(h, json!({ "cmd": "validate" }))["diagnostics"].to_string();
        assert!(checks.contains("section-screen"), "{checks}");
        assert_eq!(call(h, json!({ "cmd": "undo" }))["outside"], true);
        assert!(!file.exists());
        unsafe { screens_close(h) };
    }

    #[test]
    fn an_exploration_written_outside_the_app_can_be_undone() {
        use serde_json::json;
        let dir = starter_copy();
        let h = open(dir.path());
        let mut doc: serde_json::Value = serde_json::from_slice(
            &std::fs::read(dir.path().join("screens/settings.json")).unwrap(),
        )
        .unwrap();
        doc["id"] = json!("settings-b");
        doc["explores"] = json!("settings");
        std::fs::create_dir(dir.path().join("explorations")).unwrap();
        let file = dir.path().join("explorations/settings-b.json");
        std::fs::write(&file, doc.to_string()).unwrap();
        call(h, json!({ "cmd": "reload_if_changed" }));
        let r = call(h, json!({ "cmd": "screen", "screen": "settings-b" }));
        assert_eq!(r["explores"], "settings", "{r}");
        call(h, json!({ "cmd": "undo" }));
        assert!(!file.exists());
        unsafe { screens_close(h) };
    }

    #[test]
    fn outside_changes_between_polls_are_their_own_undo_step() {
        let dir = starter_copy();
        let h = open(dir.path());
        let r = call(
            h,
            serde_json::json!({ "cmd": "reorder_screen", "screen": "whats-new", "index": 0 }),
        );
        assert_eq!(r["ok"], true, "{r}");

        // An agent adds a screen and the app edits before its next poll.
        std::thread::sleep(std::time::Duration::from_millis(20));
        let added = dir.path().join("screens/copy.json");
        std::fs::copy(dir.path().join("screens/settings.json"), &added).unwrap();
        let r = call(
            h,
            serde_json::json!({ "cmd": "reorder_screen", "screen": "home", "index": 0 }),
        );
        assert_eq!(r["ok"], true, "{r}");

        // Undo steps back through the app's edit, the agent's, then the first.
        let u = call(h, serde_json::json!({ "cmd": "undo" }));
        assert_eq!(u["outside"], false, "{u}");
        assert!(added.exists());
        let u = call(h, serde_json::json!({ "cmd": "undo" }));
        assert_eq!(u["outside"], true, "{u}");
        assert_eq!(u["files"][0], "screens/copy.json");
        assert!(!added.exists());
        let u = call(h, serde_json::json!({ "cmd": "undo" }));
        assert_eq!(u["ok"], true, "{u}");
        assert_eq!(
            call(h, serde_json::json!({ "cmd": "project" }))["screens"][0]["id"],
            "home"
        );
        // Polling after the app's own undo finds nothing new.
        let r = call(h, serde_json::json!({ "cmd": "reload_if_changed" }));
        assert_eq!(r["changed"], false);
        unsafe { screens_close(h) };
    }

    /// Writes a file as another program would, late enough to be noticed.
    fn outside(dir: &Path, file: &str, from: &str, to: &str) {
        std::thread::sleep(std::time::Duration::from_millis(10));
        let path = dir.join(file);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(from), "{file} has no {from}");
        std::fs::write(path, text.replace(from, to)).unwrap();
    }

    #[test]
    fn a_dialog_refuses_changes_between_its_poll_and_write() {
        use serde_json::json;
        let dir = starter_copy();
        let h = open(dir.path());
        let edit = json!({
            "cmd": "add_comment", "screen": "home", "node": "title",
            "text": "Check the heading", "ifUnchanged": true
        });
        poll(h);
        outside(
            dir.path(),
            "screens/home.json",
            "Welcome back",
            "Welcome again",
        );
        let refused = call(h, edit.clone());
        assert_eq!(refused["ok"], false, "{refused}");
        assert_eq!(poll(h)["group"]["steps"], 1);
        assert_eq!(call(h, edit)["ok"], true);
        assert_eq!(call(h, json!({ "cmd": "undo" }))["outside"], false);
        assert_eq!(call(h, json!({ "cmd": "undo" }))["outside"], true);
        unsafe { screens_close(h) };
    }

    /// Polls, and returns the outside changes a person has not seen.
    fn poll(h: *mut ScreensHandle) -> serde_json::Value {
        use serde_json::json;
        call(h, json!({ "cmd": "reload_if_changed", "track": true }));
        let r = call(h, json!({ "cmd": "outside_changes" }));
        assert_eq!(r["done"], true, "{r}");
        r
    }

    #[test]
    fn undo_brings_back_what_was_deleted() {
        let dir = starter_copy();
        let h = open(dir.path());
        let read = |file: &str| std::fs::read(dir.path().join(file)).ok();
        let idea = "explorations/home-b.json";
        let new = serde_json::json!({ "cmd": "new_screen", "from": "home", "area": "exploration", "id": "home-b", "name": "Home B" });
        assert_eq!(call(h, new)["ok"], true);
        let section = serde_json::json!({ "cmd": "new_section", "id": "flow", "name": "Flow", "screens": ["home", "home-b"] });
        let r = call(h, section);
        assert_eq!(r["ok"], true, "{r}");
        let before = [read(idea), read("sections/flow.json")];
        assert!(before.iter().all(Option::is_some));
        let delete = serde_json::json!({ "cmd": "delete", "kind": "screen", "ids": ["home-b"] });
        let r = call(h, delete);
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(r["removed"], serde_json::json!([idea]));
        assert_eq!(r["files"], serde_json::json!(["sections/flow.json"]));
        assert_eq!(read(idea), None);
        assert_eq!(call(h, serde_json::json!({ "cmd": "undo" }))["ok"], true);
        assert_eq!([read(idea), read("sections/flow.json")], before);
        unsafe { screens_close(h) };
    }

    /// The starter project with its design system moved to a folder beside it.
    fn starter_with_library() -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("app");
        let copy = starter_copy();
        std::fs::rename(copy.path(), &app).unwrap();
        let system = dir.path().join("system");
        std::fs::create_dir(&system).unwrap();
        for sub in ["tokens", "components"] {
            std::fs::rename(app.join(sub), system.join(sub)).unwrap();
        }
        let path = app.join("screens.json");
        let mut doc: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        doc["libraries"] = serde_json::json!([{ "path": "../system" }]);
        std::fs::write(&path, doc.to_string()).unwrap();
        (dir, app)
    }

    #[test]
    fn a_change_in_the_library_shows_but_is_not_an_undo_step() {
        use serde_json::json;
        let (dir, app) = starter_with_library();
        let mut s = Session::open(&app).unwrap();
        let p = s.handle(&json!({ "cmd": "project" }));
        let rows = p["components"].as_array().unwrap();
        assert!(
            !rows.is_empty() && rows.iter().all(|c| c["library"] == true),
            "{p}"
        );
        assert_eq!(p["designSystem"]["library"]["path"], "../system");
        assert_eq!(
            s.handle(&json!({ "cmd": "reload_if_changed" }))["changed"],
            false
        );

        // A mode's file, a folder further down.
        let token = json!({ "cmd": "token", "token": "color.surface.default" });
        let before = s.handle(&token);
        assert_eq!(before["ok"], true, "{before}");
        let dark = dir.path().join("system/tokens/color-mode/dark.tokens.json");
        let mut doc: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&dark).unwrap()).unwrap();
        doc["color"]["surface"]["default"]["$value"] = json!("#010203");
        std::thread::sleep(std::time::Duration::from_millis(10));
        std::fs::write(&dark, doc.to_string()).unwrap();
        assert_eq!(
            s.handle(&json!({ "cmd": "reload_if_changed" }))["changed"],
            true
        );
        assert_ne!(s.handle(&token), before);
        assert_eq!(s.handle(&json!({ "cmd": "undo" }))["ok"], false);
        assert_eq!(
            s.handle(&json!({ "cmd": "reload_if_changed" }))["changed"],
            false
        );
    }

    #[test]
    fn a_library_is_detached_only_when_asked_twice_and_can_be_undone() {
        use serde_json::json;
        let (_dir, app) = starter_with_library();
        let manifest = || std::fs::read_to_string(app.join("screens.json")).unwrap();
        let before = manifest();
        let mut s = Session::open(&app).unwrap();
        let plan = s.handle(&json!({ "cmd": "plan_library" }));
        assert_eq!(plan["replaces"], "../system", "{plan}");
        assert!(!plan["problems"].as_array().unwrap().is_empty());
        let r = s.handle(&json!({ "cmd": "detach_library" }));
        assert_eq!(r["ok"], false, "{r}");
        assert_eq!(manifest(), before);
        assert!(s.handle(&json!({ "cmd": "component", "component": "button" }))["ok"] == true);

        let r = s.handle(&json!({ "cmd": "detach_library", "force": true }));
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(
            s.handle(&json!({ "cmd": "component", "component": "button" }))["ok"],
            false
        );
        assert_eq!(s.handle(&json!({ "cmd": "undo" }))["ok"], true);
        assert_eq!(manifest(), before);
        assert_eq!(
            s.handle(&json!({ "cmd": "component", "component": "button" }))["ok"],
            true
        );
        assert_eq!(s.handle(&json!({ "cmd": "redo" }))["ok"], true);
        let r = s.handle(&json!({ "cmd": "attach_library", "path": "../system" }));
        assert_eq!(r["ok"], true, "{r}");
        let r = s.handle(&json!({ "cmd": "attach_library" }));
        assert_eq!(r["ok"], false);
        // Only errors: there is a warning where the font isn't installed.
        let r = s.handle(&json!({ "cmd": "validate" }));
        let found = r["diagnostics"].as_array().unwrap();
        assert!(found.iter().all(|d| d["severity"] != "error"), "{r}");
    }

    #[test]
    fn a_token_says_when_its_value_is_from_the_library() {
        use serde_json::json;
        let (_dir, app) = starter_with_library();
        std::fs::create_dir(app.join("tokens")).unwrap();
        let own = json!({ "space": { "md": { "$type": "dimension", "$value": { "value": 18, "unit": "px" } } } });
        std::fs::write(app.join("tokens/own.tokens.json"), own.to_string()).unwrap();
        let mut s = Session::open(&app).unwrap();
        let rows = s.handle(&json!({ "cmd": "tokens" }));
        let shared = |path: &str| {
            let row = rows["tokens"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["path"] == path)
                .unwrap();
            row.get("library").cloned()
        };
        assert_eq!(shared("space.lg"), Some(json!(true)));
        // The project's own value wins, so the token counts as its own.
        assert_eq!(shared("space.md"), None);
    }

    #[test]
    fn a_new_token_goes_in_the_project_not_its_library() {
        use serde_json::json;
        let (dir, app) = starter_with_library();
        let base = dir.path().join("system/tokens/base.tokens.json");
        let before = std::fs::read(&base).unwrap();
        let mut s = Session::open(&app).unwrap();
        let set = json!({ "cmd": "set", "screen": "home", "node": "title", "field": "style.color", "value": "#7a7a7a", "force": true });
        let r = s.handle(&set);
        assert_eq!(r["ok"], true, "{r}");
        let r = s.handle(&json!({ "cmd": "promote_to_token", "screen": "home", "node": "title", "field": "style.color", "token": "color.text.new", "force": true }));
        assert_eq!(r["file"], "tokens/tokens.tokens.json", "{r}");
        assert_eq!(std::fs::read(&base).unwrap(), before);
        assert_eq!(s.handle(&json!({ "cmd": "undo" }))["ok"], true);
        assert!(!app.join("tokens/tokens.tokens.json").exists());
    }

    /// Every file under `root`, with its contents.
    fn contents(root: &Path) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
        let mut found = std::collections::BTreeMap::new();
        let mut folders = vec![root.to_path_buf()];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    let bytes = std::fs::read(&path).unwrap();
                    found.insert(path, bytes);
                }
            }
        }
        found
    }

    #[test]
    fn undo_and_redo_change_the_project_and_never_its_library() {
        use serde_json::json;
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dir = tempfile::tempdir().unwrap();
        // The project names its library by this path.
        let library = dir.path().join("examples/shared-library/cards");
        let app = dir.path().join("examples/shared-library/shop.screens");
        for (from, to) in [
            ("examples/shared-library/cards", &library),
            ("examples/shared-library/shop.screens", &app),
        ] {
            let from = repo.join(from);
            for (path, bytes) in contents(&from) {
                let to = to.join(path.strip_prefix(&from).unwrap());
                std::fs::create_dir_all(to.parent().unwrap()).unwrap();
                std::fs::write(to, bytes).unwrap();
            }
        }
        let height = |s: &mut Session| {
            let shown = s.handle(&json!({ "cmd": "screen", "screen": "shop" }));
            let layers = shown["screen"]["children"][0]["children"].as_array();
            let card = layers.unwrap().iter().find(|n| n["id"] == "featured");
            card.unwrap()["rect"]["h"].as_f64().unwrap()
        };

        let (start, shared) = (contents(&app), contents(&library));
        let mut s = Session::open(&app).unwrap();
        let edits = [
            json!({ "cmd": "set", "screen": "shop", "node": "featured", "field": "props.size", "value": "regular" }),
            json!({ "cmd": "set_tokens", "tokens": { "color.brand": "#7c2d12" } }),
        ];
        for edit in &edits {
            let r = s.handle(edit);
            assert_eq!(r["ok"], true, "{r}");
        }
        let edited = contents(&app);
        assert_ne!(edited, start);
        assert_eq!(height(&mut s), 80.0);
        assert_eq!(contents(&library), shared);

        // The library is updated while the project has steps to undo.
        for file in ["card.json", "mark.svg"] {
            let folder = if file == "card.json" {
                "components"
            } else {
                "assets"
            };
            let from = repo.join("examples/shared-library/updates").join(file);
            std::fs::copy(from, library.join(folder).join(file)).unwrap();
        }
        let updated = contents(&library);
        assert_ne!(updated, shared);
        let r = s.handle(&json!({ "cmd": "reload_if_changed" }));
        assert_eq!(r["changed"], true, "{r}");

        for _ in &edits {
            assert_eq!(s.handle(&json!({ "cmd": "undo" }))["ok"], true);
            assert_eq!(contents(&library), updated);
        }
        assert_eq!(contents(&app), start);
        // Compact again, at the height the update gave it.
        assert_eq!(height(&mut s), 56.0);
        assert_eq!(s.handle(&json!({ "cmd": "undo" }))["ok"], false);
        for _ in &edits {
            assert_eq!(s.handle(&json!({ "cmd": "redo" }))["ok"], true);
        }
        assert_eq!(contents(&app), edited);
        assert_eq!(contents(&library), updated);
    }

    #[test]
    fn a_string_changed_outside_shows_and_can_be_undone() {
        use serde_json::json;
        let dir = starter_copy();
        let en = dir.path().join("strings/en.arb");
        std::fs::create_dir(en.parent().unwrap()).unwrap();
        std::fs::write(&en, "{ \"hi\": \"Hello\" }").unwrap();
        let home = dir.path().join("screens/home.json");
        let text = std::fs::read_to_string(&home).unwrap();
        std::fs::write(&home, text.replace("Welcome back", "{strings.hi}")).unwrap();
        let h = open(dir.path());
        assert_eq!(poll(h)["group"], json!(null));

        outside(dir.path(), "strings/en.arb", "Hello", "Good morning");
        let r = poll(h);
        assert_eq!(r["group"]["files"], json!(["strings/en.arb"]), "{r}");
        assert_eq!(r["screens"][0]["name"], "Home", "{r}");
        let shown = call(h, json!({ "cmd": "screen", "screen": "home" })).to_string();
        assert!(shown.contains("Good morning"));

        // In another language, the outline is where the layer is there.
        let outline = |locale: &str| {
            let group = &r["group"]["id"];
            let req = json!({ "cmd": "outside_layers", "group": group, "screen": "home", "locale": locale });
            let layers = call(h, req)["layers"].clone();
            let screen = json!({ "cmd": "screen", "screen": "home", "locale": locale });
            let screen = call(h, screen)["screen"].to_string();
            assert!(screen.contains(&layers[0]["rect"].to_string()), "{layers}");
            layers[0]["rect"]["h"].as_f64().unwrap()
        };
        assert!(outline("en-XA") > outline("en"), "the longer text wraps");
        assert_eq!(call(h, json!({ "cmd": "undo" }))["ok"], true);
        assert!(std::fs::read_to_string(&en).unwrap().contains("Hello"));
    }

    #[test]
    fn outside_changes_gather_in_a_group_that_undoes_at_once() {
        use serde_json::json;
        let dir = starter_copy();
        let h = open(dir.path());
        let home = || std::fs::read_to_string(dir.path().join("screens/home.json")).unwrap();
        assert_eq!(poll(h)["group"], json!(null));
        let moved = json!({ "cmd": "move", "screen": "home", "node": "page", "dx": 10, "dy": 0 });
        assert_eq!(call(h, moved)["ok"], true);
        let mine = home();

        // Two writes to one layer, seen separately, count as one change.
        outside(dir.path(), "screens/home.json", "Welcome back", "Hello");
        let first = poll(h);
        assert_eq!(first["group"]["steps"], 1, "{first}");
        assert_eq!(first["group"]["undoable"], true);
        outside(dir.path(), "screens/home.json", "Hello", "Hello again");
        outside(dir.path(), "screens/settings.json", "Settings", "Options");
        let r = poll(h);
        assert_eq!(r["group"]["id"], first["group"]["id"]);
        assert_eq!(r["group"]["steps"], 2);
        assert_eq!(
            r["group"]["files"],
            json!(["screens/home.json", "screens/settings.json"])
        );
        assert_eq!(r["screens"][0]["name"], "Home", "{r}");
        assert_eq!(r["screens"][0]["layers"]["changed"], 1, "{r}");
        assert_eq!(r["screens"][0]["named"][0]["state"], "changed");
        assert_eq!(r["screens"][1]["id"], "settings");

        let group = r["group"]["id"].clone();
        let layers = json!({ "cmd": "outside_layers", "group": group, "screen": "home" });
        let layers = call(h, layers)["layers"].clone();
        assert_eq!(layers.as_array().unwrap().len(), 1, "{layers}");
        assert_eq!(layers[0]["state"], "changed");
        assert!(layers[0]["rect"]["w"].as_f64().unwrap() > 0.0);

        // Undo needs to be about what was shown.
        let undo = |steps: u64| {
            let undo = json!({ "cmd": "undo_outside", "group": group, "steps": steps });
            call(h, undo)
        };
        assert_eq!(undo(1)["ok"], false);
        let u = undo(2);
        assert_eq!((&u["ok"], &u["steps"]), (&json!(true), &json!(2)), "{u}");
        assert_eq!(home(), mine);
        assert_eq!(poll(h)["group"], json!(null));
        assert_eq!(undo(2)["ok"], false);

        // The person's own step is next, and every step comes back with redo.
        assert_eq!(call(h, json!({ "cmd": "redo" }))["outside"], true);
        assert!(home().contains("Hello") && !home().contains("Hello again"));
        assert_eq!(call(h, json!({ "cmd": "redo" }))["outside"], true);
        assert!(home().contains("Hello again"));
        for _ in 0..3 {
            assert_eq!(call(h, json!({ "cmd": "undo" }))["ok"], true);
        }
        assert_eq!(call(h, json!({ "cmd": "undo" }))["ok"], false);
        unsafe { screens_close(h) };
    }

    #[test]
    fn undoing_outside_changes_never_undoes_a_later_edit() {
        use serde_json::json;
        let dir = starter_copy();
        let h = open(dir.path());
        let home = || std::fs::read_to_string(dir.path().join("screens/home.json")).unwrap();
        poll(h);
        outside(dir.path(), "screens/home.json", "Welcome back", "Hello");
        let r = poll(h);
        let undo = |r: &serde_json::Value| json!({ "cmd": "undo_outside", "group": r["group"]["id"], "steps": r["group"]["steps"] });
        let edit = |node: &str, dx: i32| {
            let edit = json!({ "cmd": "move", "screen": "home", "node": node, "dx": dx, "dy": 0 });
            assert_eq!(call(h, edit)["ok"], true);
        };
        edit("page", 10);
        let edited = home();
        // What changed still shows, without what the person did.
        let after = poll(h);
        assert_eq!(after["group"]["id"], r["group"]["id"]);
        assert_eq!(after["group"]["undoable"], false);
        assert_eq!(after["screens"], r["screens"]);
        let u = call(h, undo(&r));
        assert!(u["error"].as_str().unwrap().contains("own edits"), "{u}");
        assert_eq!(home(), edited);
        // It can be undone again once their edit is.
        call(h, json!({ "cmd": "undo" }));
        assert_eq!(poll(h)["group"]["undoable"], true);
        edit("page", 10);

        // The next outside change is another group, with only its own step.
        outside(dir.path(), "screens/settings.json", "Settings", "Options");
        let next = poll(h);
        assert_ne!(next["group"]["id"], r["group"]["id"]);
        assert_eq!(next["group"]["files"], json!(["screens/settings.json"]));
        assert_eq!(call(h, undo(&next))["ok"], true);
        assert_eq!(home(), edited);

        // One that comes in just before Undo is not undone unseen.
        outside(dir.path(), "screens/home.json", "Hello", "Hi");
        let seen = poll(h);
        outside(dir.path(), "screens/home.json", "Hi", "Hey");
        assert_eq!(call(h, undo(&seen))["ok"], false);
        assert!(home().contains("Hey"));
        let now = poll(h);
        assert_eq!(now["group"]["steps"], 2);
        assert_eq!(call(h, undo(&now))["ok"], true);
        assert_eq!(home(), edited);
        unsafe { screens_close(h) };
    }

    #[test]
    fn an_edit_before_the_comparison_is_done_is_not_part_of_it() {
        use serde_json::json;
        let dir = starter_copy();
        let h = open(dir.path());
        poll(h);
        outside(dir.path(), "screens/home.json", "Welcome back", "Hello");
        outside(dir.path(), "screens/settings.json", "Settings", "Options");
        // A budget too small for more than one screen at a time.
        call(h, json!({ "cmd": "reload_if_changed" }));
        let some = call(h, json!({ "cmd": "outside_changes", "budget": 0 }));
        assert_eq!(some["done"], false, "{some}");
        assert_eq!(some["screens"].as_array().unwrap().len(), 1);
        let edit = json!({ "cmd": "remove_node", "screen": "settings", "node": "account-section" });
        let settings = || std::fs::read_to_string(dir.path().join("screens/settings.json"));
        let before = settings().unwrap();
        let r = call(h, edit);
        assert_eq!(r["ok"], true, "{r}");
        assert_ne!(settings().unwrap(), before);
        let rest = poll(h);
        assert_eq!(rest["screens"].as_array().unwrap().len(), 2);
        assert_eq!(rest["screens"][1]["layers"]["removed"], 0, "{rest}");

        // Found by a write rather than a poll, it is reported all the same.
        outside(dir.path(), "screens/home.json", "Hello", "Hi");
        let edit = json!({ "cmd": "move", "screen": "home", "node": "page", "dx": 1, "dy": 0 });
        assert_eq!(call(h, edit)["ok"], true);
        let r = call(h, json!({ "cmd": "reload_if_changed" }));
        assert_eq!(r["outside"]["files"], json!(["screens/home.json"]), "{r}");
        let r = call(h, json!({ "cmd": "reload_if_changed" }));
        assert_eq!(r["changed"], false);
        assert_eq!(poll(h)["group"]["undoable"], false);
        unsafe { screens_close(h) };
    }

    #[test]
    fn a_group_ends_when_seen_undone_or_put_back() {
        use serde_json::json;
        let dir = starter_copy();
        let h = open(dir.path());
        // Nothing is kept for a session no one is watching.
        outside(dir.path(), "screens/home.json", "Welcome back", "Hello");
        call(h, json!({ "cmd": "reload_if_changed" }));
        let r = call(h, json!({ "cmd": "outside_changes" }));
        assert_eq!(r["group"], json!(null));
        poll(h);

        outside(dir.path(), "screens/home.json", "Hello", "One");
        let first = poll(h);
        let closed = json!({ "cmd": "close_outside", "group": first["group"]["id"] });
        assert_eq!(call(h, closed)["ok"], true);
        // Still there to look at, and to undo.
        assert_eq!(poll(h), first);
        outside(dir.path(), "screens/home.json", "One", "Two");
        let second = poll(h);
        assert_ne!(second["group"]["id"], first["group"]["id"]);
        assert_eq!(second["group"]["steps"], 1);

        // The ordinary Undo deals with it too.
        call(h, json!({ "cmd": "undo" }));
        assert_eq!(poll(h)["group"], json!(null));
        // A change that is taken back is no change.
        outside(dir.path(), "screens/home.json", "One", "Three");
        poll(h);
        outside(dir.path(), "screens/home.json", "Three", "One");
        assert_eq!(poll(h)["group"], json!(null));

        // A project that can't be opened is tried again, with no undo steps.
        let manifest = dir.path().join("screens.json");
        let good = std::fs::read(&manifest).unwrap();
        std::fs::write(&manifest, "{").unwrap();
        for _ in 0..3 {
            assert_eq!(call(h, json!({ "cmd": "reload_if_changed" }))["ok"], false);
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        std::fs::write(&manifest, good).unwrap();
        assert_eq!(poll(h)["group"], json!(null));
        let u = call(h, json!({ "cmd": "undo" }));
        assert_eq!(u["files"], json!(["screens/home.json"]), "{u}");
        unsafe { screens_close(h) };
    }

    #[test]
    fn more_outside_changes_than_undo_holds_stay_in_one_group() {
        use serde_json::json;
        let dir = starter_copy();
        let h = open(dir.path());
        let path = dir.path().join("screens/home.json");
        let start = std::fs::read_to_string(&path).unwrap();
        poll(h);
        for i in 1..=201 {
            // Each a different size, so none is missed on a coarse clock.
            let text = format!("Hello{}", "!".repeat(i));
            std::fs::write(&path, start.replace("Welcome back", &text)).unwrap();
            call(h, json!({ "cmd": "reload_if_changed" }));
        }
        let r = poll(h);
        assert_eq!(r["group"]["steps"], 201, "{r}");
        assert_eq!(r["group"]["undoable"], false);
        let undo = json!({ "cmd": "undo_outside", "group": r["group"]["id"], "steps": 201 });
        let u = call(h, undo);
        assert!(u["error"].as_str().unwrap().contains("200"), "{u}");
        unsafe { screens_close(h) };
    }

    #[test]
    fn one_token_edit_is_reported_on_every_screen_it_changes() {
        use serde_json::json;
        let dir = starter_copy();
        let h = open(dir.path());
        poll(h);
        let tokens = std::fs::read_dir(dir.path().join("tokens"))
            .unwrap()
            .flatten();
        let file = tokens
            .map(|e| e.file_name().into_string().unwrap())
            .find(|f| f.ends_with(".tokens.json"))
            .unwrap();
        let path = dir.path().join("tokens").join(&file);
        let mut doc: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        doc["space"]["md"]["$value"] = json!({ "value": 40, "unit": "px" });
        std::thread::sleep(std::time::Duration::from_millis(10));
        std::fs::write(&path, doc.to_string()).unwrap();
        let r = poll(h);
        let screens = r["screens"].as_array().unwrap();
        assert!(screens.len() > 1, "{r}");
        for s in screens {
            assert_eq!(s["state"], "affected", "{s}");
            assert_eq!(s["causes"], json!([format!("tokens/{file}")]));
            // Only a gap changed, so the layers it moved are all there is.
            assert_eq!(s["layers"]["added"], 0);
            let marks =
                json!({ "cmd": "outside_layers", "group": r["group"]["id"], "screen": s["id"] });
            let marks = call(h, marks)["layers"].as_array().unwrap().len();
            assert!(marks > 0, "{s}");
        }
        unsafe { screens_close(h) };
    }

    #[test]
    fn adding_a_platform_is_one_undo_step() {
        use serde_json::json;
        let dir = starter_copy();
        let h = open(dir.path());
        let manifest = dir.path().join("screens.json");
        let tokens = |h| call(h, json!({ "cmd": "breakpoints" }))["breakpoints"].clone();
        let (before, breakpoints) = (std::fs::read(&manifest).unwrap(), tokens(h));

        let plan = call(h, json!({ "cmd": "plan_platform", "platform": "android" }));
        assert_eq!(plan["ok"], true, "{plan}");
        assert_eq!(
            std::fs::read(&manifest).unwrap(),
            before,
            "looking writes nothing"
        );
        assert!(!plan["problems"].as_array().unwrap().is_empty(), "{plan}");

        let none = call(
            h,
            json!({ "cmd": "add_platform", "platform": "android", "changes": [] }),
        );
        assert_eq!(none["applied"], false, "{none}");
        assert_eq!(call(h, json!({ "cmd": "undo" }))["ok"], false);

        let added = call(h, json!({ "cmd": "add_platform", "platform": "android" }));
        assert_eq!(added["applied"], true, "{added}");
        assert_eq!(added["changes"], plan["changes"]);
        assert_ne!(std::fs::read(&manifest).unwrap(), before);
        let again = call(h, json!({ "cmd": "plan_platform", "platform": "android" }));
        assert_eq!(again["changes"], json!([]), "{again}");

        assert_eq!(call(h, json!({ "cmd": "undo" }))["ok"], true);
        assert_eq!(std::fs::read(&manifest).unwrap(), before);
        assert_eq!(tokens(h), breakpoints);

        for bad in [
            json!({ "cmd": "add_platform" }),
            json!({ "cmd": "add_platform", "platform": "watch" }),
            json!({ "cmd": "add_platform", "platform": "android", "changes": ["gone"] }),
        ] {
            assert_eq!(call(h, bad.clone())["ok"], false, "{bad}");
        }
        unsafe { screens_close(h) };
    }

    #[test]
    fn reorder_screen_is_one_undo_step() {
        let dir = starter_copy();
        let h = open(dir.path());
        let ids = |h| -> Vec<String> {
            call(h, serde_json::json!({ "cmd": "project" }))["screens"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| s["id"].as_str().unwrap().to_owned())
                .collect()
        };
        assert_eq!(ids(h), ["home", "settings", "whats-new"]);
        let r = call(
            h,
            serde_json::json!({ "cmd": "reorder_screen", "screen": "whats-new", "index": 0 }),
        );
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(ids(h), ["whats-new", "home", "settings"]);
        call(h, serde_json::json!({ "cmd": "undo" }));
        assert_eq!(ids(h), ["home", "settings", "whats-new"]);
        call(h, serde_json::json!({ "cmd": "redo" }));
        assert_eq!(ids(h), ["whats-new", "home", "settings"]);
        unsafe { screens_close(h) };
    }

    #[test]
    fn parse_color_gives_the_srgb_hex() {
        let dir = starter_copy();
        let h = open(dir.path());
        let r = call(
            h,
            serde_json::json!({ "cmd": "parse_color", "css": "rgb(255 0 0)" }),
        );
        assert_eq!(r["hex"], "#ff0000", "{r}");
        let r = call(
            h,
            serde_json::json!({ "cmd": "parse_color", "css": "oklch(0.6" }),
        );
        assert!(r["error"].is_string(), "{r}");
        unsafe { screens_close(h) };
    }

    /// Previewing a mode is a way of looking; setting one is an edit.
    #[test]
    fn modes_can_be_previewed_and_set() {
        use serde_json::json;
        let dir = starter_copy();
        let h = open(dir.path());
        let file = dir.path().join("screens/home.json");
        let before = std::fs::read(&file).unwrap();
        let fill = |r: &serde_json::Value| r["screen"]["background"].clone();

        let p = call(h, json!({ "cmd": "project" }));
        assert_eq!(p["resolver"], "tokens/starter.resolver.json");
        assert_eq!(p["collections"][0]["name"], "color-mode");
        assert_eq!(p["collections"][0]["modes"], json!(["light", "dark"]));
        assert_eq!(p["collections"][0]["default"], "light");

        let light = call(h, json!({ "cmd": "screen", "screen": "home" }));
        let dark_modes = json!({ "color-mode": "dark" });
        let dark = call(
            h,
            json!({ "cmd": "screen", "screen": "home", "modes": dark_modes }),
        );
        assert_ne!(fill(&light), fill(&dark));
        assert_eq!(dark["document"], light["document"], "nothing is set");
        assert_eq!(std::fs::read(&file).unwrap(), before, "nor written");
        assert_eq!(call(h, json!({ "cmd": "undo" }))["ok"], false);
        for cmd in ["render", "a11y", "board"] {
            let r = call(
                h,
                json!({ "cmd": cmd, "screen": "home", "modes": dark_modes }),
            );
            assert_eq!(r["ok"], true, "{cmd}: {r}");
        }
        let token = |modes: serde_json::Value| {
            let r = call(h, json!({ "cmd": "tokens", "modes": modes }));
            let rows = r["tokens"].as_array().unwrap().clone();
            rows.into_iter()
                .find(|t| t["path"] == "color.surface.default")
                .unwrap()
        };
        assert_ne!(
            token(json!(null))["value"],
            token(dark_modes.clone())["value"]
        );
        assert_eq!(
            token(json!(null))["modes"],
            json!({ "color-mode": ["dark"] })
        );
        // A typo is an error rather than the default look.
        for modes in [
            json!({ "color-mode": "dim" }),
            json!({ "colour": "dark" }),
            json!("dark"),
        ] {
            let r = call(
                h,
                json!({ "cmd": "screen", "screen": "home", "modes": modes }),
            );
            assert_eq!(r["ok"], false, "{modes}");
        }

        let set = |node: serde_json::Value, mode: serde_json::Value| {
            call(
                h,
                json!({ "cmd": "set_mode", "screen": "home", "node": node, "collection": "color-mode", "mode": mode }),
            )
        };
        let r = set(json!(null), json!("dark"));
        assert_eq!(r["ok"], true, "{r}");
        let now = call(h, json!({ "cmd": "screen", "screen": "home" }));
        assert_eq!(fill(&now), fill(&dark));
        assert_eq!(now["document"]["modes"], dark_modes);
        assert_eq!(call(h, json!({ "cmd": "undo" }))["ok"], true);
        assert_eq!(std::fs::read(&file).unwrap(), before);
        assert_eq!(call(h, json!({ "cmd": "redo" }))["ok"], true);
        // A light card on the dark screen, then back to inheriting.
        assert_eq!(set(json!("card"), json!("light"))["ok"], true);
        assert_eq!(set(json!("card"), json!(null))["ok"], true);
        assert_eq!(set(json!(null), json!(null))["ok"], true);
        assert_eq!(std::fs::read(&file).unwrap(), before);
        assert_eq!(
            set(json!("title"), json!("dark"))["ok"],
            false,
            "text has no modes"
        );
        unsafe { screens_close(h) };
    }

    /// An edit that only fails in a mode nobody is looking at is refused too.
    #[test]
    fn edits_are_checked_in_every_mode() {
        use serde_json::json;
        let dir = starter_copy();
        let h = open(dir.path());
        let r = call(
            h,
            json!({ "cmd": "set", "screen": "home", "node": "card-title", "field": "style.color", "value": "{color.neutral.900}" }),
        );
        assert_eq!(r["ok"], false, "{r}");
        assert_eq!(r["rejected"][0]["code"], "a11y-contrast");
        assert_eq!(r["rejected"][0]["modes"], json!({ "color-mode": "dark" }));
        unsafe { screens_close(h) };
    }

    #[test]
    fn strict_tokens_can_be_turned_off_to_allow_raw_values() {
        let dir = starter_copy();
        let h = open(dir.path());
        let strict = |h| call(h, serde_json::json!({ "cmd": "project" }))["strictTokens"].clone();
        let raw = |h| {
            call(
                h,
                serde_json::json!({ "cmd": "set", "screen": "home", "node": "card-title", "field": "style.color", "value": "#123456" }),
            )
        };
        // A raw color is the same in dark mode, where it would not be readable.
        let r = call(
            h,
            serde_json::json!({ "cmd": "set_mode", "screen": "home", "collection": "color-mode", "mode": "light" }),
        );
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(strict(h), true);
        // The starter only allows tokens, so a raw color is refused.
        let r = raw(h);
        assert!(
            r["error"].as_str().unwrap_or("").contains("raw value"),
            "{r}"
        );

        let r = call(
            h,
            serde_json::json!({ "cmd": "set_strict_tokens", "on": false }),
        );
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(strict(h), false);
        assert!(
            std::fs::read_to_string(dir.path().join("screens.json"))
                .unwrap()
                .contains("\"strictTokens\": false")
        );
        let r = raw(h);
        assert_eq!(r["ok"], true, "{r}");
        let changed = call(h, serde_json::json!({ "cmd": "reload_if_changed" }));
        assert_eq!(changed["changed"], false);
        unsafe { screens_close(h) };
    }

    #[test]
    fn project_fonts_load_while_the_project_is_open() {
        let dir = starter_copy();
        let h = open(dir.path());
        let fonts = || call(h, serde_json::json!({ "cmd": "fonts" }))["fonts"].clone();
        let poll = || call(h, serde_json::json!({ "cmd": "reload_if_changed" }));
        assert_eq!(fonts(), serde_json::json!([]));
        assert_eq!(poll()["changed"], false);

        let file = dir.path().join("assets/fonts/ScreensTest.ttf");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let font = include_bytes!("../../screens-render/tests/fixtures/ScreensTest.ttf");
        std::fs::write(&file, font).unwrap();
        // The canvas has to redraw, but there is no edit to undo.
        let r = poll();
        assert_eq!(r["changed"], true);
        assert_eq!(r["outside"], serde_json::Value::Null);
        assert_eq!(poll()["changed"], false);
        assert_eq!(fonts()[0]["family"], "Screens Test");
        let files = fonts()[0]["files"].as_array().unwrap().clone();
        assert_eq!(files.len(), 1);
        assert!(Path::new(files[0].as_str().unwrap()).ends_with("fonts/ScreensTest.ttf"));

        let styles = |family: &str| {
            call(
                h,
                serde_json::json!({ "cmd": "font_styles", "family": family }),
            )
        };
        assert_eq!(
            styles("Screens Test")["styles"],
            serde_json::json!({ "weights": [400], "italic": false })
        );
        assert_eq!(styles("No Such Font")["styles"], serde_json::Value::Null);
        unsafe { screens_close(h) };
    }

    #[test]
    fn project_settings_are_one_guarded_edit() {
        use serde_json::json;
        let dir = starter_copy();
        let h = open(dir.path());
        let manifest = || std::fs::read(dir.path().join("screens.json")).unwrap();
        let original = manifest();
        let save = |light: &str, strict: bool| {
            call(
                h,
                json!({"cmd":"set_project_settings","light":light,"dark":null,"strictTokens":strict}),
            )
        };
        assert_eq!(save("invalid", false)["ok"], false);
        assert_eq!(manifest(), original);
        assert_eq!(save("#336699", false)["ok"], true);
        let project = || call(h, json!({"cmd":"project"}));
        assert_eq!(project()["canvas"]["dark"]["hex"], "#336699");
        assert_eq!(project()["strictTokens"], false);
        call(h, json!({"cmd":"undo"}));
        assert_eq!(manifest(), original);
        call(h, json!({"cmd":"redo"}));
        assert_eq!(project()["strictTokens"], false);
        call(
            h,
            json!({"cmd":"set_mode","screen":"home","collection":"color-mode","mode":"light"}),
        );
        let raw = call(
            h,
            json!({"cmd":"set","screen":"home","node":"card-title","field":"style.color","value":"#123456"}),
        );
        assert_eq!(raw["ok"], true, "{raw}");
        let before = manifest();
        let refused = save("#112233", true);
        assert_eq!(refused["ok"], false, "{refused}");
        assert_eq!(manifest(), before);
        assert_eq!(project()["strictTokens"], false);
        assert_eq!(project()["canvas"]["light"]["hex"], "#336699");
        unsafe { screens_close(h) };
    }

    #[test]
    fn canvas_background_is_a_project_setting() {
        let dir = starter_copy();
        let h = open(dir.path());
        let canvas = |h| call(h, serde_json::json!({ "cmd": "project" }))["canvas"].clone();
        let set = |h, color: serde_json::Value, appearance: &str| {
            call(
                h,
                serde_json::json!({ "cmd": "set_canvas_background", "color": color, "appearance": appearance }),
            )
        };
        let manifest = || std::fs::read_to_string(dir.path().join("screens.json")).unwrap();
        assert_eq!(canvas(h)["light"], serde_json::Value::Null);
        assert_eq!(canvas(h)["dark"], serde_json::Value::Null);

        // Light alone is used in dark appearance too.
        let r = set(h, "#336699".into(), "light");
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(canvas(h)["light"]["hex"], "#336699");
        assert_eq!(canvas(h)["dark"]["hex"], "#336699");
        assert_eq!(canvas(h)["darkIsOwn"], false);
        assert!(manifest().contains("\"background\": \"#336699\""));
        // Our own write is not mistaken for an outside change.
        let changed = call(h, serde_json::json!({ "cmd": "reload_if_changed" }));
        assert_eq!(changed["changed"], false);

        // Dark gets its own color.
        set(h, "#112233".into(), "dark");
        assert_eq!(canvas(h)["light"]["hex"], "#336699");
        assert_eq!(canvas(h)["dark"]["hex"], "#112233");
        assert_eq!(canvas(h)["darkIsOwn"], true);
        assert!(manifest().contains("\"backgroundDark\": \"#112233\""));

        let bad = set(h, "nope".into(), "dark");
        assert_eq!(bad["ok"], false);
        assert_eq!(set(h, "#000".into(), "dusk")["ok"], false);
        assert_eq!(canvas(h)["dark"]["hex"], "#112233");

        // Clearing dark falls back to light; clearing both removes `canvas`.
        set(h, serde_json::Value::Null, "dark");
        assert_eq!(canvas(h)["dark"]["hex"], "#336699");
        set(h, serde_json::Value::Null, "light");
        assert_eq!(canvas(h)["light"], serde_json::Value::Null);
        assert!(!manifest().contains("canvas"), "{}", manifest());
        unsafe { screens_close(h) };
    }

    /// What is dragged goes where it is dragged, in the language shown.
    #[test]
    fn mirrored_layers_follow_the_pointer() {
        use serde_json::json;
        let dir = starter_copy();
        let h = open(dir.path());
        let icon = json!({
            "id": "icon", "type": "frame", "mirror": true, "absolute": true, "x": 0, "y": 0, "width": 40, "height": 20,
            "children": [{ "id": "arrow", "type": "path", "x": 4, "y": 4, "d": "M8 0 L0 6 L8 12", "stroke": "{color.text.primary}", "strokeWidth": 2 }],
        });
        let r = call(
            h,
            json!({ "cmd": "add_node", "screen": "home", "node": icon }),
        );
        assert_eq!(r["ok"], true, "{r}");
        let points = |locale: serde_json::Value| {
            let r = call(
                h,
                json!({ "cmd": "path", "screen": "home", "node": "arrow", "locale": locale }),
            );
            let anchors = r["path"]["subpaths"][0]["anchors"].as_array().unwrap();
            let xs = anchors.iter().map(|a| a["x"].as_f64().unwrap());
            xs.collect::<Vec<_>>()
        };
        assert_eq!(points(json!(null)), [12.0, 4.0, 12.0]);
        assert_eq!(points(json!("ar-XB")), [28.0, 36.0, 28.0]);

        let r = call(
            h,
            json!({ "cmd": "move", "screen": "home", "node": "arrow", "dx": -3, "dy": 0, "locale": "ar-XB" }),
        );
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(points(json!("ar-XB")), [25.0, 33.0, 25.0]);
        assert_eq!(points(json!(null)), [15.0, 7.0, 15.0]);

        let edits = json!([{ "op": "move", "points": [[0, 1]], "dx": 2, "dy": 0 }]);
        for cmd in ["preview", "edit_path"] {
            let r = call(
                h,
                json!({ "cmd": cmd, "screen": "home", "node": "arrow", "edits": edits, "locale": "ar-XB" }),
            );
            assert_eq!(r["ok"], true, "{r}");
            assert_eq!(points(json!("ar-XB")), [25.0, 35.0, 25.0], "{cmd}");
        }
        unsafe { screens_close(h) };
    }

    #[test]
    fn preview_shows_edits_without_writing() {
        let dir = starter_copy();
        let h = open(dir.path());
        let file = dir.path().join("screens/home.json");
        let on_disk = std::fs::read(&file).unwrap();
        let page_x = |h| {
            call(h, serde_json::json!({ "cmd": "screen", "screen": "home" }))["screen"]["children"]
                [0]["rect"]["x"]
                .clone()
        };
        let preview = |h, x: f64| {
            call(
                h,
                serde_json::json!({ "cmd": "preview", "screen": "home", "node": "page", "field": "x", "value": x }),
            )
        };

        // Each keystroke replaces the last preview; the reply is the screen as shown.
        assert_eq!(preview(h, 3.0)["screen"]["children"][0]["rect"]["x"], 3.0);
        let p = preview(h, 30.0);
        assert_eq!(p["ok"], true, "{p}");
        assert_eq!(p["screen"]["children"][0]["rect"]["x"], 30.0);
        assert_eq!(page_x(h), 30.0);
        // Hit testing follows what is drawn.
        let hit = call(
            h,
            serde_json::json!({ "cmd": "hit", "screen": "home", "x": 100, "y": 730 }),
        );
        assert_eq!(hit["node"], "sign-in");
        assert_eq!(
            std::fs::read(&file).unwrap(),
            on_disk,
            "previews never write"
        );
        // Polling for outside changes leaves the preview alone.
        assert_eq!(
            call(h, serde_json::json!({ "cmd": "reload_if_changed" }))["changed"],
            false
        );
        assert_eq!(page_x(h), 30.0);

        // A bad value is refused and the last good preview stays.
        let bad = call(
            h,
            serde_json::json!({ "cmd": "preview", "screen": "home", "node": "page", "field": "x", "value": true }),
        );
        assert_eq!(bad["ok"], false);
        assert_eq!(page_x(h), 30.0);

        // Ending the preview shows the file again.
        call(h, serde_json::json!({ "cmd": "end_preview" }));
        assert_eq!(page_x(h), 0.0);

        // Committing after many previews is one undo step back to the start.
        for x in [4.0, 40.0, 41.0] {
            preview(h, x);
        }
        let set = call(
            h,
            serde_json::json!({ "cmd": "set", "screen": "home", "node": "page", "field": "x", "value": 41.0 }),
        );
        assert_eq!(set["ok"], true, "{set}");
        assert_eq!(page_x(h), 41.0);
        assert_eq!(call(h, serde_json::json!({ "cmd": "undo" }))["ok"], true);
        assert_eq!(page_x(h), 0.0);
        assert_eq!(std::fs::read(&file).unwrap(), on_disk);
        assert_eq!(call(h, serde_json::json!({ "cmd": "undo" }))["ok"], false);

        // Any write drops a preview, even one to another field.
        preview(h, 60.0);
        call(h, serde_json::json!({ "cmd": "redo" }));
        assert_eq!(page_x(h), 41.0);
        unsafe { screens_close(h) };
    }

    /// Reordering at a breakpoint and in the base are separate edits, each
    /// one undo step, and Show All has every layout's own order.
    #[test]
    fn reordering_at_a_breakpoint_undoes() {
        let dir = starter_copy();
        let h = open(dir.path());
        let chip =
            |id: &str| serde_json::json!({ "id": id, "type": "rect", "width": 40, "height": 40 });
        let node = serde_json::json!({
            "id": "row", "type": "frame", "layout": { "direction": "row", "wrap": true },
            "children": [chip("x"), chip("y"), chip("z")]
        });
        let add = call(
            h,
            serde_json::json!({ "cmd": "add_node", "screen": "home", "node": node }),
        );
        assert_eq!(add["ok"], true, "{add}");
        let order = |bp: Option<&str>| {
            let r = call(
                h,
                serde_json::json!({ "cmd": "screen", "screen": "home", "breakpoint": bp }),
            );
            let top = r["screen"]["children"].as_array().unwrap();
            let row = top.iter().find(|n| n["id"] == "row").unwrap();
            assert_eq!(row["layoutWrap"], true);
            let ids = row["children"].as_array().unwrap().iter();
            ids.map(|n| n["id"].as_str().unwrap().to_owned())
                .collect::<String>()
        };
        let mv = |index: Json, bp: Option<&str>| {
            call(
                h,
                serde_json::json!({ "cmd": "reorder_node", "screen": "home", "node": "z", "index": index, "breakpoint": bp }),
            )
        };
        use serde_json::{Value as Json, json};
        assert_eq!(mv(json!(0), Some("md"))["ok"], true);
        assert_eq!(mv(json!(1), None)["ok"], true);
        let all = || (order(None), order(Some("md")), order(Some("lg")));
        let want = |a: &str, b: &str, c: &str| (a.to_owned(), b.to_owned(), c.to_owned());
        assert_eq!(all(), want("xzy", "zxy", "zxy"));
        call(h, json!({ "cmd": "undo" }));
        assert_eq!(all(), want("xyz", "zxy", "zxy"));
        call(h, json!({ "cmd": "undo" }));
        assert_eq!(all(), want("xyz", "xyz", "xyz"));
        call(h, json!({ "cmd": "redo" }));
        assert_eq!(all(), want("xyz", "zxy", "zxy"));
        assert_eq!(mv(Json::Null, Some("md"))["ok"], true);
        assert_eq!(all(), want("xyz", "xyz", "xyz"));
        for (index, bp) in [(Json::Null, None), (json!("first"), Some("md"))] {
            assert_eq!(mv(index, bp)["ok"], false);
        }
        unsafe { screens_close(h) };
    }

    /// Deleting a layer takes what breakpoints change on it along, rather
    /// than being refused for leaving that behind.
    #[test]
    fn deleting_a_layer_that_breakpoints_change() {
        let dir = starter_copy();
        let h = open(dir.path());
        let doc = || {
            call(
                h,
                serde_json::json!({ "cmd": "document", "screen": "home" }),
            )
        };
        let set = call(
            h,
            serde_json::json!({ "cmd": "set", "screen": "home", "node": "title", "field": "x", "value": 9, "breakpoint": "md" }),
        );
        assert_eq!(set["ok"], true, "{set}");
        let r = call(
            h,
            serde_json::json!({ "cmd": "remove_node", "screen": "home", "node": "title" }),
        );
        assert_eq!(r["ok"], true, "{r}");
        assert!(doc()["document"]["breakpoints"]["md"]["overrides"]["title"].is_null());
        unsafe { screens_close(h) };
    }

    #[test]
    fn adding_auto_layout_is_one_undo_step() {
        let dir = starter_copy();
        let h = open(dir.path());
        let node = serde_json::json!({
            "id": "box", "type": "frame", "x": 0, "y": 0, "width": 160, "height": 120,
            "children": [ { "id": "dot", "type": "rect", "x": 8, "y": 8, "width": 20, "height": 30 } ]
        });
        let add = call(
            h,
            serde_json::json!({ "cmd": "add_node", "screen": "home", "node": node }),
        );
        assert_eq!(add["ok"], true, "{add}");
        let size = |h| {
            let r = call(h, serde_json::json!({ "cmd": "screen", "screen": "home" }));
            let n = r["screen"]["children"]
                .as_array()
                .unwrap()
                .iter()
                .find(|n| n["id"] == "box")
                .unwrap()
                .clone();
            (n["rect"]["w"].clone(), n["rect"]["h"].clone())
        };
        assert_eq!(size(h), (160.0.into(), 120.0.into()));
        let r = call(
            h,
            serde_json::json!({ "cmd": "add_auto_layout", "screen": "home", "node": "box", "direction": "row" }),
        );
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(size(h), (20.0.into(), 30.0.into()));
        assert_eq!(call(h, serde_json::json!({ "cmd": "undo" }))["ok"], true);
        assert_eq!(size(h), (160.0.into(), 120.0.into()));
        unsafe { screens_close(h) };
    }

    #[test]
    fn c_api_round_trip() {
        let dir = starter_copy();
        let h = open(dir.path());

        let p = call(h, serde_json::json!({ "cmd": "project" }));
        assert_eq!(p["screens"][0]["id"], "home");

        let s = call(h, serde_json::json!({ "cmd": "screen", "screen": "home" }));
        assert_eq!(s["ok"], true);
        assert_eq!(s["readingOrder"][0]["name"], "Welcome back");

        // All layouts side by side: base, then md and lg, with a gap between.
        let board = call(h, serde_json::json!({ "cmd": "board", "screen": "home" }));
        let frames = board["frames"].as_array().unwrap();
        let names: Vec<_> = frames.iter().map(|f| f["breakpoint"].clone()).collect();
        assert_eq!(names, [serde_json::json!(null), "md".into(), "lg".into()]);
        assert_eq!(frames[1]["x"], 390.0 + commands::BOARD_GAP);
        assert_eq!(frames[2]["x"], 390.0 + 768.0 + 2.0 * commands::BOARD_GAP);
        assert_eq!(frames[2]["minWidth"], 1024.0);

        let hit = call(
            h,
            serde_json::json!({ "cmd": "hit", "screen": "home", "x": 100, "y": 730 }),
        );
        assert_eq!(hit["node"], "sign-in");

        // A component and its variant, then where one screen uses it.
        let own = call(
            h,
            serde_json::json!({ "cmd": "component_preview", "component": "button" }),
        );
        assert_eq!(own["marks"][1]["label"], "variant=secondary");
        assert!(own["png"].as_str().unwrap().len() > 1000);
        let mut at = serde_json::json!({
            "cmd": "component_preview", "component": "button",
            "in": "screen", "id": "home", "layer": "sign-in",
        });
        let used = call(h, at.clone());
        assert_eq!(used["width"], 390.0);
        assert_eq!(used["marks"].as_array().unwrap().len(), 1);
        // The test language makes the label longer, and an unknown one is refused.
        at["locale"] = "en-XA".into();
        assert_ne!(call(h, at.clone())["png"], used["png"]);
        at["locale"] = "not a tag".into();
        assert_eq!(call(h, at.clone())["ok"], false);
        at.as_object_mut().unwrap().remove("locale");
        at["in"] = "page".into();
        assert_eq!(call(h, at)["ok"], false);

        let mv = call(
            h,
            serde_json::json!({ "cmd": "move", "screen": "home", "node": "page", "dx": 10, "dy": 0 }),
        );
        assert_eq!(mv["ok"], true, "{mv}");
        let blocked = call(
            h,
            serde_json::json!({ "cmd": "move", "screen": "home", "node": "sign-in", "dx": 1, "dy": 0 }),
        );
        assert_eq!(blocked["ok"], false);

        // White text on a near-white card fails contrast; the reasons come back as data.
        let refused = call(
            h,
            serde_json::json!({ "cmd": "set", "screen": "home", "node": "card-title", "field": "style.color", "value": "{color.text.onAccent}" }),
        );
        assert_eq!(refused["ok"], false);
        assert_eq!(refused["rejected"][0]["code"], "a11y-contrast");

        // Undo and redo step through this session's edits.
        let page_x = |h| {
            call(h, serde_json::json!({ "cmd": "screen", "screen": "home" }))["screen"]["children"]
                [0]["rect"]["x"]
                .clone()
        };
        assert_eq!(page_x(h), 10.0);
        assert_eq!(call(h, serde_json::json!({ "cmd": "undo" }))["ok"], true);
        assert_eq!(page_x(h), 0.0);
        assert_eq!(call(h, serde_json::json!({ "cmd": "undo" }))["ok"], false);
        assert_eq!(call(h, serde_json::json!({ "cmd": "redo" }))["ok"], true);
        assert_eq!(page_x(h), 10.0);

        // An outside edit (an agent, git) is picked up as one undo step.
        let unchanged = call(h, serde_json::json!({ "cmd": "reload_if_changed" }));
        assert_eq!(unchanged["changed"], false);
        let file = dir.path().join("screens/home.json");
        std::thread::sleep(std::time::Duration::from_millis(20));
        let text = std::fs::read_to_string(&file)
            .unwrap()
            .replace("Welcome back", "Hello again");
        std::fs::write(&file, text).unwrap();
        let changed = call(h, serde_json::json!({ "cmd": "reload_if_changed" }));
        assert_eq!(changed["changed"], true);
        let s = call(h, serde_json::json!({ "cmd": "screen", "screen": "home" }));
        assert_eq!(s["readingOrder"][0]["name"], "Hello again");
        assert_eq!(changed["outside"]["files"][0], "screens/home.json");
        let undone = call(h, serde_json::json!({ "cmd": "undo" }));
        assert_eq!(undone["ok"], true, "{undone}");
        assert_eq!(undone["outside"], true);
        assert!(
            std::fs::read_to_string(&file)
                .unwrap()
                .contains("Welcome back")
        );
        // The app's own edit before it can still be undone.
        assert_eq!(page_x(h), 10.0);
        assert_eq!(call(h, serde_json::json!({ "cmd": "undo" }))["ok"], true);
        assert_eq!(page_x(h), 0.0);
        // And both come back with redo, the outside change last.
        assert_eq!(call(h, serde_json::json!({ "cmd": "redo" }))["ok"], true);
        let redone = call(h, serde_json::json!({ "cmd": "redo" }));
        assert_eq!(redone["outside"], true);
        assert!(
            std::fs::read_to_string(&file)
                .unwrap()
                .contains("Hello again")
        );

        let bad = call(h, serde_json::json!({ "cmd": "nope" }));
        assert_eq!(bad["ok"], false);
        unsafe { screens_close(h) };
    }

    /// Every kind of field the inspector edits, typed or picked, in the
    /// base design and at a breakpoint: the preview shows it, the save
    /// writes it to the file, and the canvas shows the saved value (#28).
    #[test]
    fn inspector_edits_are_saved() {
        let dir = starter_copy();
        let h = open(dir.path());
        // Node, field, value: raw numbers, sizing keywords, text, token
        // references for color, dimension and typography, enums and props.
        let edits = [
            ("page", "x", serde_json::json!(30.0)),
            ("page", "y", serde_json::json!(80.0)),
            ("logo", "width", serde_json::json!(48.0)),
            ("logo", "height", serde_json::json!(48.0)),
            ("logo", "fill", serde_json::json!("{color.accent.pressed}")),
            (
                "logo",
                "stroke",
                serde_json::json!("{color.border.default}"),
            ),
            (
                "logo",
                "strokeWidth",
                serde_json::json!("{border.width.default}"),
            ),
            ("card", "radius", serde_json::json!("{radius.sm}")),
            ("card", "fill", serde_json::json!("{color.surface.default}")),
            ("card", "layout.direction", serde_json::json!("row")),
            ("card", "layout.gap", serde_json::json!("{space.lg}")),
            ("card", "layout.padding", serde_json::json!("{space.lg}")),
            ("content", "height", serde_json::json!(400.0)),
            ("title", "text", serde_json::json!("Hello")),
            (
                "title",
                "style.typography",
                serde_json::json!("{typography.body}"),
            ),
            (
                "title",
                "style.color",
                serde_json::json!("{color.text.secondary}"),
            ),
            ("subtitle", "width", serde_json::json!(200.0)),
            ("sign-in", "props.label", serde_json::json!("Continue")),
            ("sign-in", "props.variant", serde_json::json!("secondary")),
        ];
        fn find<'a>(n: &'a serde_json::Value, id: &str) -> Option<&'a serde_json::Value> {
            if n["id"] == id {
                return Some(n);
            }
            n["children"].as_array()?.iter().find_map(|c| find(c, id))
        }
        fn at<'a>(v: &'a serde_json::Value, path: &str) -> &'a serde_json::Value {
            path.split('.').fold(v, |v, key| &v[key])
        }
        // The breakpoint first, so the base design edits that follow still
        // differ from what it shows.
        for bp in [Some("md"), None] {
            for (node, field, value) in &edits {
                let mut req = serde_json::json!({ "cmd": "screen", "screen": "home" });
                if let Some(bp) = bp {
                    req["breakpoint"] = bp.into();
                }
                let before = call(h, req.clone())["screen"].clone();
                req["node"] = (*node).into();
                req["field"] = (*field).into();
                req["value"] = value.clone();

                req["cmd"] = "preview".into();
                let preview = call(h, req.clone());
                assert_eq!(preview["ok"], true, "{bp:?} {node}.{field}: {preview}");
                assert_eq!(
                    preview["rejected"],
                    serde_json::json!([]),
                    "{bp:?} {node}.{field}"
                );
                let shown = find(&preview["document"], node).unwrap();
                assert_eq!(at(shown, field), value, "{bp:?} {node}.{field} previewed");

                req["cmd"] = "set".into();
                let set = call(h, req.clone());
                assert_eq!(set["ok"], true, "{bp:?} {node}.{field}: {set}");

                req["cmd"] = "screen".into();
                let screen = call(h, req);
                let saved = find(&screen["document"], node).unwrap();
                assert_eq!(at(saved, field), value, "{bp:?} {node}.{field} saved");
                // Stroke width matches the default, so it draws the same.
                if *field != "strokeWidth" {
                    assert_ne!(screen["screen"], before, "{bp:?} {node}.{field} drawn");
                }

                // The file on disk has it, where the base design or the breakpoint keeps it.
                let file: serde_json::Value = serde_json::from_slice(
                    &std::fs::read(dir.path().join("screens/home.json")).unwrap(),
                )
                .unwrap();
                let stored = match bp {
                    None => at(find(&file, node).unwrap(), field),
                    Some(bp) => at(&file["breakpoints"][bp]["overrides"][node], field),
                };
                assert_eq!(stored, value, "{bp:?} {node}.{field} in the file");
            }
        }
        unsafe { screens_close(h) };
    }

    /// A change the design system refuses says so while it is previewed,
    /// and saving it leaves the file alone.
    #[test]
    fn preview_reports_what_saving_would_refuse() {
        let dir = starter_copy();
        let h = open(dir.path());
        let file = dir.path().join("screens/home.json");
        let on_disk = std::fs::read(&file).unwrap();
        let mut req = serde_json::json!({
            "cmd": "preview", "screen": "home", "node": "card-title",
            "field": "style.color", "value": "{color.text.onAccent}",
        });
        let preview = call(h, req.clone());
        assert_eq!(preview["ok"], true, "{preview}");
        assert_eq!(preview["rejected"][0]["code"], "a11y-contrast");

        req["cmd"] = "set".into();
        let set = call(h, req.clone());
        assert_eq!(set["ok"], false);
        assert_eq!(set["rejected"][0]["code"], "a11y-contrast");
        assert_eq!(std::fs::read(&file).unwrap(), on_disk);

        // Forced writes are not refused, so their previews are not flagged.
        req["cmd"] = "preview".into();
        req["force"] = true.into();
        assert_eq!(call(h, req)["rejected"], serde_json::json!([]));
        unsafe { screens_close(h) };
    }

    #[test]
    fn git_review_commit_and_discard() {
        use serde_json::json;
        let dir = starter_copy();
        let h = open(dir.path());
        assert_eq!(call(h, json!({ "cmd": "git_status" }))["repo"], false);

        let git = |args: &[&str]| {
            let ok = std::process::Command::new("git")
                .arg("-C")
                .arg(dir.path())
                .args(args)
                .status()
                .unwrap()
                .success();
            assert!(ok, "git {args:?}");
        };
        git(&["init", "--quiet"]);
        git(&["config", "user.name", "Test"]);
        git(&["config", "user.email", "test@example.com"]);
        git(&["config", "commit.gpgsign", "false"]);
        let r = call(h, json!({ "cmd": "git_status" }));
        assert_eq!(r["repo"], true, "{r}");
        assert_eq!(r["initial"], true);
        let r = call(h, json!({ "cmd": "git_commit", "message": "Start" }));
        assert_eq!(r["ok"], true, "{r}");

        let r = call(
            h,
            json!({ "cmd": "set", "screen": "home", "node": "card", "field": "radius", "value": 14, "force": true }),
        );
        assert_eq!(r["ok"], true, "{r}");
        let r = call(h, json!({ "cmd": "git_status" }));
        assert_eq!(r["changes"][0]["path"], "screens/home.json", "{r}");
        assert_eq!(r["changes"][0]["state"], "modified");
        assert_eq!(r["changes"][0]["kind"], "screen");
        let d = call(h, json!({ "cmd": "git_diff", "path": "screens/home.json" }));
        assert!(d["diff"].as_str().unwrap().contains("14"), "{d}");

        let r = call(
            h,
            json!({ "cmd": "git_discard", "paths": ["screens/home.json"] }),
        );
        assert_eq!(r["discarded"], json!(["screens/home.json"]), "{r}");
        assert_eq!(
            call(h, json!({ "cmd": "git_status" }))["changes"],
            json!([])
        );
        // The app sees the discard like any outside change, and can undo it,
        // but it is not news to the person who did it.
        assert_eq!(
            call(h, json!({ "cmd": "reload_if_changed", "track": true }))["changed"],
            true
        );
        assert_eq!(poll(h)["group"], json!(null));
        let r = call(h, json!({ "cmd": "undo" }));
        assert_eq!(r["outside"], true, "{r}");
        let r = call(h, json!({ "cmd": "git_status" }));
        assert_eq!(r["changes"][0]["path"], "screens/home.json", "{r}");
        call(h, json!({ "cmd": "git_discard" }));
        let r = call(h, json!({ "cmd": "git_commit", "message": "Nothing" }));
        assert_eq!(r["error"], "nothing to commit");
        unsafe { screens_close(h) };
    }

    /// What the app does while files that changed are slow to read.
    #[test]
    fn changes_are_read_apart_from_the_session() {
        use serde_json::json;
        let dir = starter_copy();
        let root = dir.path();
        let write = |file: &str, from: &str, to: &str| {
            let text = std::fs::read_to_string(root.join(file)).unwrap();
            assert!(text.contains(from));
            std::fs::write(root.join(file), text.replace(from, to)).unwrap();
        };
        let mut s = Session::open(root).unwrap();
        let later = json!({ "cmd": "reload_if_changed", "track": true, "later": true });
        let name = |s: &Session, id: &str| s.project.screens[id].doc.name.clone();
        assert_eq!(s.handle(&later)["pending"], false);

        write("screens/settings.json", "\"Settings\"", "\"Preferences\"");
        let r = s.handle(&later);
        assert_eq!(
            (&r["pending"], &r["changed"]),
            (&json!(true), &json!(false))
        );
        assert_eq!(name(&s, "settings"), "Settings", "only listed");
        let reading = Reading::new(root, false);

        // Other files can be edited meanwhile, that one can't.
        let edit = |screen: &str, node: &str, percent: u32| json!({ "cmd": "set", "screen": screen, "node": node, "field": "opacity", "value": percent as f64 / 100.0 });
        let r = s.handle(&edit("home", "card", 90));
        assert_eq!(r["ok"], true, "{r}");
        let node = s.project.screens["settings"].doc.children[0].id.clone();
        let r = s.handle(&edit("settings", &node, 90));
        assert!(
            r["error"].as_str().unwrap().contains("still being read"),
            "{r}"
        );
        let r = s.handle(&json!({ "cmd": "undo" }));
        assert!(
            r["error"].as_str().unwrap().contains("still being read"),
            "{r}"
        );
        // An edit that is refused leaves everything as it was.
        let before = std::fs::read(root.join("screens/home.json")).unwrap();
        let r = s.handle(&json!({ "cmd": "set", "screen": "home", "node": "card", "field": "fill", "value": "{color.nope}" }));
        assert_eq!(r["ok"], false, "{r}");
        assert_eq!(
            std::fs::read(root.join("screens/home.json")).unwrap(),
            before
        );

        // The edit came after the reading, so that is out of date.
        let r = s.take(reading);
        assert_eq!(
            (&r["pending"], &r["changed"]),
            (&json!(true), &json!(false)),
            "{r}"
        );
        let r = s.take(Reading::new(root, false));
        assert_eq!(
            (&r["pending"], &r["changed"]),
            (&json!(false), &json!(true)),
            "{r}"
        );
        assert_eq!(
            r["outside"]["files"],
            json!(["screens/settings.json"]),
            "{r}"
        );
        assert_eq!(name(&s, "settings"), "Preferences");
        assert_eq!(s.handle(&later)["pending"], false);

        // Two undo steps, the outside change last.
        assert_eq!(s.handle(&json!({ "cmd": "undo" }))["outside"], true);
        assert_eq!(name(&s, "settings"), "Settings");
        assert_eq!(s.handle(&json!({ "cmd": "undo" }))["outside"], false);
        assert_eq!(
            s.handle(&json!({ "cmd": "undo" }))["error"],
            "nothing to undo"
        );

        // Picked up by a write in the meantime: nothing is left to take.
        write("screens/settings.json", "\"Settings\"", "\"Options\"");
        let reading = Reading::new(root, false);
        assert_eq!(
            s.handle(&json!({ "cmd": "reload_if_changed" }))["changed"],
            true
        );
        let r = s.take(reading);
        assert_eq!(
            (&r["pending"], &r["changed"]),
            (&json!(false), &json!(false)),
            "{r}"
        );
    }

    #[test]
    fn local_history_and_the_repository_around_it() {
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("app/design");
        std::fs::create_dir_all(dir.path().join("app")).unwrap();
        std::fs::rename(starter_copy().keep(), &root).unwrap();
        let mut s = Session::open(&root).unwrap();
        s.set_state_dir(Some(dir.path().join("state")));
        let mut call = |r| s.handle(&r);
        assert_eq!(call(json!({ "cmd": "git_prepare" }))["created"], true);
        assert_eq!(call(json!({ "cmd": "git_prepare" }))["created"], false);
        let r = call(json!({ "cmd": "git_status" }));
        assert_eq!(r["history"]["local"], true, "{r}");
        assert_eq!(r["history"]["surrounding"], json!(null));

        let outer = std::process::Command::new("git")
            .args(["init", "--quiet"])
            .arg(dir.path().join("app"))
            .status();
        assert!(outer.unwrap().success());
        let r = call(json!({ "cmd": "git_status" }));
        assert_eq!(r["history"]["surrounding"]["name"], "app", "{r}");
        let r = call(json!({ "cmd": "git_choose", "choice": "later" }));
        assert_eq!(r["ok"], true, "{r}");
        let r = call(json!({ "cmd": "git_choose", "choice": "perhaps" }));
        assert_eq!(r["error"], "unknown choice `perhaps`");

        let r = call(json!({ "cmd": "git_choose", "choice": "switch" }));
        let backup = r["backup"]["folder"].as_str().unwrap().to_owned();
        assert!(Path::new(&backup).is_dir());
        let r = call(json!({ "cmd": "git_status" }));
        assert_eq!(r["history"]["local"], false, "{r}");
        assert_eq!(r["history"]["backup"]["folder"], json!(backup));
        let r = call(json!({ "cmd": "git_choose", "choice": "restore" }));
        assert_eq!(r["ok"], true, "{r}");
        let r = call(json!({ "cmd": "git_status" }));
        assert_eq!(r["history"]["surrounding"]["choice"], "keep", "{r}");
    }

    #[test]
    fn git_switch_is_not_an_undo_step() {
        use serde_json::json;
        let dir = starter_copy();
        let git = |args: &[&str]| {
            let mut git = std::process::Command::new("git");
            let ok = git.arg("-C").arg(dir.path()).args(args).status();
            assert!(ok.unwrap().success(), "git {args:?}");
        };
        git(&["init", "--quiet", "--initial-branch=main"]);
        git(&["config", "user.name", "Test"]);
        git(&["config", "user.email", "test@example.com"]);
        git(&["config", "commit.gpgsign", "false"]);
        git(&["add", "."]);
        git(&["commit", "--quiet", "-m", "start"]);
        let h = open(dir.path());
        let radius = |value: u32| {
            let r = call(
                h,
                json!({ "cmd": "set", "screen": "home", "node": "card", "field": "radius", "value": value, "force": true }),
            );
            assert_eq!(r["ok"], true, "{r}");
        };
        let home = || std::fs::read_to_string(dir.path().join("screens/home.json")).unwrap();
        let start = home();

        // An edit made before the branch can still be undone on it.
        radius(13);
        let r = call(h, json!({ "cmd": "git_create_branch", "branch": "agent" }));
        assert_eq!(r["branch"], "agent", "{r}");
        assert_eq!(call(h, json!({ "cmd": "undo" }))["ok"], true);
        assert_eq!(home(), start);

        radius(14);
        call(h, json!({ "cmd": "git_commit", "message": "Round" }));
        poll(h);
        let r = call(h, json!({ "cmd": "git_switch", "branch": "main" }));
        assert_eq!(r["branch"], "main", "{r}");
        assert_eq!(home(), start);
        assert_eq!(poll(h)["group"], json!(null));
        assert_eq!(
            call(h, json!({ "cmd": "reload_if_changed" }))["changed"],
            false
        );
        // Neither the switch nor the edit on the other branch can be undone.
        assert_eq!(
            call(h, json!({ "cmd": "undo" }))["error"],
            "nothing to undo"
        );
        assert_eq!(home(), start);

        let r = call(h, json!({ "cmd": "git_branches" }));
        assert_eq!(r["branches"].as_array().unwrap().len(), 2, "{r}");
        // A refused switch leaves the edit and its undo step alone.
        radius(15);
        let r = call(h, json!({ "cmd": "git_switch", "branch": "agent" }));
        assert_eq!(r["ok"], false, "{r}");
        assert!(r["error"].as_str().unwrap().contains("screens/home.json"));
        assert_eq!(call(h, json!({ "cmd": "undo" }))["ok"], true);
        unsafe { screens_close(h) };
    }

    /// What the app does while git, on another thread, works on the files.
    #[test]
    fn files_are_held_while_git_works_on_them() {
        use crate::commands::remote_command;
        use serde_json::json;
        let dir = starter_copy();
        let root = dir.path();
        let git = |args: &[&str]| {
            let mut git = std::process::Command::new("git");
            let ok = git.arg("-C").arg(root).args(args).status();
            assert!(ok.unwrap().success(), "git {args:?}");
        };
        git(&["init", "--quiet", "--initial-branch=main"]);
        git(&["config", "user.name", "Test"]);
        git(&["config", "user.email", "test@example.com"]);
        git(&["config", "commit.gpgsign", "false"]);
        git(&["add", "."]);
        git(&["commit", "--quiet", "-m", "start"]);
        let mut s = Session::open(root).unwrap();
        let radius = |value: u32| json!({ "cmd": "set", "screen": "home", "node": "card", "field": "radius", "value": value, "force": true });
        let home = || std::fs::read_to_string(root.join("screens/home.json")).unwrap();
        let later = json!({ "cmd": "reload_if_changed", "track": true, "later": true });
        let hold = json!({ "cmd": "hold_files" });
        let start = home();

        // An agent's edit is taken over first, as its own undo step.
        std::fs::write(
            root.join("screens/home.json"),
            start.replace("Welcome back", "Hello"),
        )
        .unwrap();
        assert_eq!(s.handle(&hold)["pending"], true);
        assert_eq!(s.take(Reading::new(root, false))["changed"], true);
        assert_eq!(s.handle(&hold)["pending"], false);

        // Nothing changes or reads the files until git is done.
        let agents = home();
        let r = s.handle(&radius(13));
        assert!(
            r["error"].as_str().unwrap().contains("git is working"),
            "{r}"
        );
        assert_eq!(s.handle(&json!({ "cmd": "undo" }))["ok"], false);
        assert_eq!(s.handle(&hold)["ok"], false);
        assert_eq!(home(), agents);
        let r = remote_command(root, &json!({ "cmd": "git_discard" }));
        assert_eq!(r["discarded"], json!(["screens/home.json"]), "{r}");
        let r = s.handle(&later);
        assert_eq!(
            (&r["changed"], &r["pending"]),
            (&json!(false), &json!(false)),
            "{r}"
        );

        // Then a discard is an undo step the person isn't told about.
        let r = s.handle(&json!({ "cmd": "release_files", "landed": "edit" }));
        assert_eq!(r["pending"], true, "{r}");
        assert_eq!(s.handle(&radius(13))["ok"], false, "held until it is read");
        let r = s.take(Reading::new(root, false));
        assert_eq!(
            (&r["changed"], &r["pending"]),
            (&json!(true), &json!(false)),
            "{r}"
        );
        assert_eq!(
            s.handle(&json!({ "cmd": "outside_changes" }))["group"],
            json!(null)
        );
        assert_eq!(home(), start);
        assert_eq!(s.handle(&json!({ "cmd": "undo" }))["ok"], true);
        assert_eq!(home(), agents);

        // A new branch changes no file, so there is nothing to read.
        s.handle(&hold);
        let r = remote_command(
            root,
            &json!({ "cmd": "git_create_branch", "branch": "agent" }),
        );
        assert_eq!(r["branch"], "agent", "{r}");
        let r = s.handle(&json!({ "cmd": "release_files", "landed": "commit" }));
        assert_eq!(
            (&r["changed"], &r["pending"]),
            (&json!(true), &json!(false)),
            "{r}"
        );

        // A commit doesn't touch them, and what failed lands nothing.
        s.handle(&hold);
        let r = remote_command(root, &json!({ "cmd": "git_commit", "message": "Hello" }));
        assert_eq!(r["ok"], true, "{r}");
        s.handle(&json!({ "cmd": "release_files" }));
        assert_eq!(s.handle(&radius(14))["ok"], true);
        s.handle(&hold);
        let r = remote_command(root, &json!({ "cmd": "git_switch", "branch": "main" }));
        assert!(
            r["error"].as_str().unwrap().contains("screens/home.json"),
            "{r}"
        );
        s.handle(&json!({ "cmd": "release_files" }));
        assert_eq!(s.handle(&json!({ "cmd": "undo" }))["ok"], true);

        // A switch is no undo step, and ends those on the files it changed.
        s.handle(&hold);
        let r = remote_command(root, &json!({ "cmd": "git_switch", "branch": "main" }));
        assert_eq!(r["branch"], "main", "{r}");
        s.handle(&json!({ "cmd": "release_files", "landed": "commit" }));
        assert_eq!(s.take(Reading::new(root, false))["changed"], true);
        assert_eq!(home(), start);
        assert_eq!(s.handle(&later)["changed"], false);
        assert_eq!(
            s.handle(&json!({ "cmd": "undo" }))["error"],
            "nothing to undo"
        );
        assert_eq!(s.handle(&radius(15))["ok"], true);
    }

    #[test]
    fn git_pull_is_not_an_undo_step() {
        use serde_json::json;
        let dir = starter_copy();
        let copies = tempfile::tempdir().unwrap();
        let git = |at: &Path, args: &[&str]| {
            let mut git = std::process::Command::new("git");
            git.arg("-C").arg(at);
            git.args(["-c", "user.name=Test", "-c", "user.email=test@example.com"]);
            let ok = git.args(["-c", "commit.gpgsign=false"]).args(args).status();
            assert!(ok.unwrap().success(), "git {args:?}");
        };
        git(dir.path(), &["init", "--quiet", "--initial-branch=main"]);
        git(dir.path(), &["add", "."]);
        git(dir.path(), &["commit", "--quiet", "-m", "start"]);
        let (hub, mine) = (copies.path().join("hub"), copies.path().join("mine"));
        let (top, hub_arg) = (dir.path().to_str().unwrap(), hub.to_str().unwrap());
        git(copies.path(), &["clone", "--quiet", "--bare", top, hub_arg]);
        git(
            copies.path(),
            &["clone", "--quiet", hub_arg, mine.to_str().unwrap()],
        );

        // Someone else changes the home screen.
        let home = mine.join("screens/home.json");
        let start = std::fs::read_to_string(&home).unwrap();
        let theirs = start.replacen('\n', "\n\n", 1);
        std::fs::write(dir.path().join("screens/home.json"), &theirs).unwrap();
        git(dir.path(), &["commit", "--quiet", "-am", "Theirs"]);
        git(dir.path(), &["push", "--quiet", hub_arg, "main"]);

        let remote = |cmd: &str| {
            let path = CString::new(mine.to_str().unwrap()).unwrap();
            let request = CString::new(json!({ "cmd": cmd }).to_string()).unwrap();
            let out = unsafe { screens_remote_call(path.as_ptr(), request.as_ptr()) };
            let text = unsafe { CStr::from_ptr(out) }.to_str().unwrap().to_owned();
            unsafe { screens_string_free(out) };
            serde_json::from_str::<serde_json::Value>(&text).unwrap()
        };
        let h = open(&mine);
        let r = remote("git_fetch");
        assert_eq!((&r["ok"], &r["branch"]), (&json!(true), &json!("main")));
        assert_eq!(std::fs::read_to_string(&home).unwrap(), start);
        let r = call(h, json!({ "cmd": "git_pull" }));
        assert_eq!(r["commits"], 1, "{r}");
        assert_eq!(std::fs::read_to_string(&home).unwrap(), theirs);
        let r = call(h, json!({ "cmd": "reload_if_changed" }));
        assert_eq!(r["changed"], false);
        let r = call(h, json!({ "cmd": "undo" }));
        assert_eq!(r["error"], "nothing to undo");
        // The same answers with and without a handle.
        for cmd in ["git_status", "git_branches", "git_screens", "git_prepare"] {
            let r = remote(cmd);
            assert_eq!(r["ok"], true, "{r}");
            assert_eq!(r, call(h, json!({ "cmd": cmd })));
        }
        assert_eq!(remote("git_push")["commits"], 0);
        assert_eq!(remote("undo")["ok"], false);
        unsafe { screens_close(h) };
    }

    /// A pull that needs picks changes nothing, shows both sides, and then
    /// works with the picks.
    #[test]
    fn git_pull_with_conflicts() {
        use serde_json::json;
        let dir = starter_copy();
        let copies = tempfile::tempdir().unwrap();
        let mine = copies.path().join("mine");
        let git = |at: &Path, args: &[&str]| {
            let mut git = std::process::Command::new("git");
            let ok = git.arg("-C").arg(at).args(args).status();
            assert!(ok.unwrap().success(), "git {args:?}");
        };
        let me = |at: &Path| {
            git(at, &["config", "user.name", "Test"]);
            git(at, &["config", "user.email", "test@example.com"]);
            git(at, &["config", "commit.gpgsign", "false"]);
        };
        git(dir.path(), &["init", "--quiet", "--initial-branch=main"]);
        me(dir.path());
        git(dir.path(), &["add", "."]);
        git(dir.path(), &["commit", "--quiet", "-m", "start"]);
        let top = dir.path().to_str().unwrap();
        git(
            copies.path(),
            &["clone", "--quiet", top, mine.to_str().unwrap()],
        );
        me(&mine);
        let change = |at: &Path, title: &str, name: &str| {
            let h = open(at);
            for (node, field, value) in [("title", "text", title), ("content", "name", name)] {
                let r = call(
                    h,
                    json!({ "cmd": "set", "screen": "home", "node": node, "field": field, "value": value }),
                );
                assert_eq!(r["ok"], true, "{r}");
            }
            let r = call(h, json!({ "cmd": "git_commit", "message": title }));
            assert_eq!(r["ok"], true, "{r}");
            h
        };
        unsafe { screens_close(change(dir.path(), "Their title", "Content")) };
        let h = change(&mine, "My title", "Main content");
        git(&mine, &["fetch", "--quiet"]);

        let home = || std::fs::read_to_string(mine.join("screens/home.json")).unwrap();
        let before = home();
        let r = call(h, json!({ "cmd": "git_pull" }));
        assert_eq!((&r["ok"], &r["commits"]), (&json!(true), &json!(0)), "{r}");
        let conflicts = &r["conflicts"];
        assert_eq!(conflicts["files"].as_array().unwrap().len(), 1, "{r}");
        let file = &conflicts["files"][0];
        assert_eq!(file["path"], "screens/home.json");
        assert_eq!(file["kind"], "screen");
        assert_eq!(file["clashes"][0]["key"], "layer:title");
        assert_eq!(
            file["clashes"][0]["fields"],
            json!([{ "field": "text", "mine": "My title", "theirs": "Their title" }])
        );
        assert_eq!(home(), before);
        // Git wrote the file and put it back, which is no change to report.
        let r = call(h, json!({ "cmd": "reload_if_changed" }));
        assert_eq!(r["outside"], json!(null), "{r}");

        let sides = json!({ "before": conflicts["mine"], "after": conflicts["theirs"] });
        let path = "screens/home.json";
        let r = call(
            h,
            json!({ "cmd": "git_compare", "path": path, "commits": sides }),
        );
        let layers = r["layers"].as_array().unwrap();
        let title = layers.iter().find(|l| l["id"] == "title").expect("differs");
        assert_eq!(title["fields"][0]["before"], "My title", "{title}");
        assert_eq!(title["fields"][0]["after"], "Their title");
        for version in ["before", "after"] {
            let r = call(
                h,
                json!({ "cmd": "git_render", "path": path, "version": version, "commits": sides }),
            );
            assert!(r["png"].as_str().is_some_and(|p| p.len() > 100), "{r}");
        }
        let bad = json!({ "before": "--output=x", "after": conflicts["theirs"] });
        let r = call(
            h,
            json!({ "cmd": "git_compare", "path": path, "commits": bad }),
        );
        assert_eq!(r["ok"], false);

        let r = call(h, json!({ "cmd": "git_screens", "commits": sides }));
        assert_eq!(r["screens"][0]["path"], path, "{r}");
        assert_eq!(r["files"][0]["path"], path);
        assert_eq!(
            (r["files"].as_array().unwrap().len(), &r["others"]),
            (1, &json!(0))
        );
        let r = call(
            h,
            json!({ "cmd": "git_diff", "path": path, "commits": sides }),
        );
        assert!(r["diff"].as_str().unwrap().contains("Their title"), "{r}");

        let mut resolve = json!({ "mine": conflicts["mine"], "theirs": conflicts["theirs"] });
        let r = call(h, json!({ "cmd": "git_pull", "resolve": resolve }));
        assert_eq!(r["ok"], false, "nothing picked: {r}");
        resolve["choices"] = json!({ path: { "layer:title": "theirs" } });
        let r = call(h, json!({ "cmd": "git_pull", "resolve": resolve }));
        assert_eq!(r["commits"], 1, "{r}");
        assert!(home().contains("Their title") && home().contains("Main content"));
        let r = call(h, json!({ "cmd": "reload_if_changed" }));
        assert_eq!(r["changed"], false);
        let r = call(h, json!({ "cmd": "git_status" }));
        assert_eq!((&r["ahead"], &r["behind"]), (&json!(2), &json!(0)), "{r}");
        assert_eq!(r["changes"], json!([]));
        unsafe { screens_close(h) };
    }

    /// Comparing with the last commit shows the screens a token change
    /// affects, draws both versions, and leaves files and undo alone.
    #[test]
    fn git_compare_screens_with_the_last_commit() {
        use serde_json::json;
        let dir = starter_copy();
        let git = |args: &[&str]| {
            let mut git = std::process::Command::new("git");
            let ok = git.arg("-C").arg(dir.path()).args(args).status();
            assert!(ok.unwrap().success(), "git {args:?}");
        };
        git(&["init", "--quiet", "--initial-branch=main"]);
        git(&["config", "user.name", "Test"]);
        git(&["config", "user.email", "test@example.com"]);
        git(&["config", "commit.gpgsign", "false"]);
        let h = open(dir.path());
        let r = call(h, json!({ "cmd": "git_screens" }));
        assert_eq!(r["commit"], json!(null), "{r}");
        assert_eq!(r["screens"][0]["state"], "added");
        call(h, json!({ "cmd": "git_commit", "message": "Start" }));
        let r = call(h, json!({ "cmd": "git_screens" }));
        assert_eq!(r["screens"], json!([]), "{r}");
        assert_eq!(r["commit"].as_str().unwrap().len(), 7);

        let r = call(
            h,
            json!({ "cmd": "set", "screen": "home", "node": "title", "field": "text", "value": "Hello" }),
        );
        assert_eq!(r["ok"], true, "{r}");
        let home = std::fs::read(dir.path().join("screens/home.json")).unwrap();
        // A preview on the canvas is not part of the review, and survives it.
        call(
            h,
            json!({ "cmd": "preview", "screen": "home", "node": "title", "field": "text", "value": "Draft" }),
        );
        let r = call(h, json!({ "cmd": "git_screens" }));
        assert_eq!(r["screens"].as_array().unwrap().len(), 1, "{r}");
        assert_eq!(r["screens"][0]["path"], "screens/home.json");
        assert_eq!(r["screens"][0]["state"], "modified");

        let compare = |bp: serde_json::Value| {
            let path = "screens/home.json";
            call(
                h,
                json!({ "cmd": "git_compare", "path": path, "breakpoint": bp }),
            )
        };
        let r = compare(json!("md"));
        assert_eq!(r["layouts"].as_array().unwrap().len(), 3, "{r}");
        assert_eq!(r["before"]["width"], 768.0);
        assert_eq!(r["layers"][0]["id"], "title");
        let text = &r["layers"][0]["fields"][0];
        assert_eq!(
            *text,
            json!({ "field": "text", "before": "Welcome back", "after": "Hello" })
        );

        let render = |version: &str| {
            call(
                h,
                json!({ "cmd": "git_render", "path": "screens/home.json", "version": version, "scale": 0.5 }),
            )
        };
        let (before, after) = (render("before"), render("after"));
        assert!(before["png"].as_str().unwrap().starts_with("iVBOR"));
        assert_ne!(before["png"], after["png"]);
        assert_eq!(render("later")["ok"], false);

        // Nothing was written, the preview is still up, and undo steps back
        // through the edit alone.
        assert_eq!(
            std::fs::read(dir.path().join("screens/home.json")).unwrap(),
            home
        );
        let title = |h| {
            call(h, json!({ "cmd": "screen", "screen": "home" }))["readingOrder"][0]["name"].clone()
        };
        assert_eq!(title(h), "Draft");
        assert_eq!(call(h, json!({ "cmd": "undo" }))["outside"], false);
        assert_eq!(title(h), "Welcome back");
        assert_eq!(
            call(h, json!({ "cmd": "undo" }))["error"],
            "nothing to undo"
        );
        assert_eq!(
            call(h, json!({ "cmd": "git_screens" }))["screens"],
            json!([])
        );

        // A token every screen uses.
        let tokens = dir.path().join("tokens/base.tokens.json");
        let text = std::fs::read_to_string(&tokens).unwrap();
        std::fs::write(&tokens, text.replace("0.2101", "0.5")).unwrap();
        call(h, json!({ "cmd": "reload_if_changed" }));
        let r = call(h, json!({ "cmd": "git_screens" }));
        assert_eq!(r["screens"].as_array().unwrap().len(), 3, "{r}");
        assert_eq!(r["screens"][0]["state"], "affected");
        assert_eq!(
            r["screens"][0]["causes"],
            json!(["tokens/base.tokens.json"])
        );
        unsafe { screens_close(h) };
    }

    /// Adds shapes to the starter's top level, where nothing lays them out.
    fn add_shape(h: *mut ScreensHandle, node: serde_json::Value) {
        let r = call(
            h,
            serde_json::json!({ "cmd": "add_node", "screen": "home", "node": node }),
        );
        assert_eq!(r["ok"], true, "{r}");
    }

    fn stored_layer(h: *mut ScreensHandle, id: &str) -> serde_json::Value {
        let doc = call(
            h,
            serde_json::json!({ "cmd": "document", "screen": "home" }),
        );
        let layers = doc["document"]["children"].as_array().unwrap();
        layers
            .iter()
            .find(|n| n["id"] == id)
            .cloned()
            .unwrap_or_default()
    }

    #[test]
    fn canvas_gestures_have_one_undo_step() {
        use serde_json::json;
        let dir = starter_copy();
        let h = open(dir.path());
        add_shape(
            h,
            json!({"id":"box","type":"frame","x":20,"y":10,"width":100,"height":80}),
        );
        add_shape(
            h,
            json!({"id":"mark","type":"rect","x":24,"y":15,"width":20,"height":20}),
        );
        let before = stored_layer(h, "mark");
        let resize = |height| {
            call(
                h,
                json!({"cmd":"resize_node","screen":"home","node":"mark",
            "width":32,"height":height}),
            )
        };
        assert_eq!(resize(-1)["ok"], false);
        assert_eq!(stored_layer(h, "mark"), before);
        assert_eq!(resize(28)["ok"], true);
        assert_eq!(stored_layer(h, "mark")["height"], 28.0);
        call(h, json!({"cmd":"undo"}));
        assert_eq!(stored_layer(h, "mark"), before);

        // In a state, one side, shown before it is saved.
        let mut wider = json!({"cmd":"preview","screen":"home","node":"mark",
            "state":"error","asShown":true,"width":40});
        let shown = call(h, wider.clone());
        assert_eq!(shown["rejected"], json!([]), "{shown}");
        let box_of = |reply: &serde_json::Value| {
            let layers = reply["screen"]["children"].as_array().unwrap();
            layers.iter().find(|n| n["id"] == "mark").unwrap()["rect"].clone()
        };
        assert_eq!(box_of(&shown)["w"], 40.0);
        assert_eq!(box_of(&shown)["h"], 20.0);
        call(h, json!({"cmd":"end_preview"}));
        assert_eq!(stored_layer(h, "mark"), before);
        wider["cmd"] = json!("resize_node");
        let saved = call(h, wider);
        assert_eq!(saved["ok"], true, "{saved}");
        assert_eq!(stored_layer(h, "mark"), before);
        let doc = call(h, json!({"cmd":"document","screen":"home"}));
        assert_eq!(
            doc["document"]["states"]["error"]["overrides"]["mark"],
            json!({"width":40.0})
        );
        call(h, json!({"cmd":"undo"}));

        let r = call(
            h,
            json!({"cmd":"move_into","screen":"home","node":"mark",
            "parent":"box","dx":10,"dy":12}),
        );
        assert_eq!(r["ok"], true, "{r}");
        let frame = stored_layer(h, "box");
        assert_eq!(frame["children"][0]["x"], 14.0);
        assert_eq!(frame["children"][0]["y"], 17.0);
        let dropped = call(
            h,
            json!({"cmd":"move_into","screen":"home","node":"mark",
                "parent":"page","dx":12,"dy":20}),
        );
        assert_eq!(dropped["ok"], true, "{dropped}");
        let page = stored_layer(h, "page");
        let mark = page["children"].as_array().unwrap().last().unwrap();
        assert_eq!(mark["absolute"], true);
        assert_eq!(mark["x"], 46.0);
        assert_eq!(mark["y"], 47.0);
        call(h, json!({"cmd":"undo"}));
        assert_eq!(stored_layer(h, "box"), frame);
        let copy = call(
            h,
            json!({"cmd":"add_node","screen":"home","node":frame,"copy":true}),
        );
        assert_eq!(copy["node"], "box-2", "{copy}");
        assert_eq!(stored_layer(h, "box-2")["children"][0]["id"], "mark-2");
        call(h, json!({"cmd":"undo"}));
        call(h, json!({"cmd":"undo"}));
        assert_eq!(stored_layer(h, "mark"), before);
        unsafe { screens_close(h) };
    }

    #[test]
    fn paths_are_drawn_and_their_points_edited() {
        use serde_json::json;
        let dir = starter_copy();
        let h = open(dir.path());
        let corner = |x: f64, y: f64| json!({ "x": x, "y": y });
        let r = call(
            h,
            json!({ "cmd": "add_path", "screen": "home",
                "node": { "id": "mark", "fill": "{color.accent.default}" },
                "subpaths": [{ "closed": true, "anchors": [corner(300.0, 40.0), corner(340.0, 40.0), corner(340.0, 80.0)] }] }),
        );
        assert_eq!(r["ok"], true, "{r}");
        let mark = stored_layer(h, "mark");
        assert_eq!(mark["d"], "M0 0 L40 0 L40 40 Z", "{mark}");
        assert_eq!((&mark["x"], &mark["y"]), (&json!(300.0), &json!(40.0)));

        // The points come back where they are drawn; other layers have none.
        let points = |node: &str| call(h, json!({ "cmd": "path", "screen": "home", "node": node }));
        let r = points("mark");
        assert_eq!(r["path"]["subpaths"][0]["anchors"][2], corner(340.0, 80.0));
        assert!(points("page")["path"].is_null());

        // A preview leaves the file alone, and counts from the saved path
        // each time.
        let file = dir.path().join("screens/home.json");
        let before = std::fs::read(&file).unwrap();
        let edits = json!([{ "op": "move", "points": [[0, 0]], "dx": -10, "dy": -5 }]);
        for _ in 0..2 {
            let r = call(
                h,
                json!({ "cmd": "preview", "screen": "home", "node": "mark", "edits": edits }),
            );
            assert_eq!(r["ok"], true, "{r}");
            let r = points("mark");
            assert_eq!(r["path"]["subpaths"][0]["anchors"][0], corner(290.0, 35.0));
        }
        assert_eq!(std::fs::read(&file).unwrap(), before);

        let r = call(
            h,
            json!({ "cmd": "edit_path", "screen": "home", "node": "mark", "edits": edits }),
        );
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(r["points"], json!([[0, 0]]));
        let mark = stored_layer(h, "mark");
        assert_eq!((&mark["x"], &mark["y"]), (&json!(290.0), &json!(35.0)));
        assert_eq!(call(h, json!({ "cmd": "undo" }))["ok"], true);
        assert_eq!(std::fs::read(&file).unwrap(), before);

        // Freehand points become a curve with few anchors.
        let stroke: Vec<_> = (0..60)
            .map(|i| {
                corner(
                    300.0 + f64::from(i),
                    120.0 + 10.0 * (f64::from(i) / 10.0).sin(),
                )
            })
            .collect();
        let r = call(
            h,
            json!({ "cmd": "add_path", "screen": "home", "points": stroke,
                "node": { "id": "squiggle", "stroke": "{color.text.primary}", "strokeWidth": 2 } }),
        );
        assert_eq!(r["ok"], true, "{r}");
        // Tokens for text suit a path's paint too, as icons sit beside text.
        let r = call(h, json!({ "cmd": "screen", "screen": "home" }));
        // Whether the starter's font is installed depends on the computer.
        let mut found = r["diagnostics"].as_array().unwrap().clone();
        found.retain(|d| d["code"] != "font-missing");
        assert_eq!(found, Vec::<serde_json::Value>::new());
        let r = points("squiggle");
        let anchors = r["path"]["subpaths"][0]["anchors"].as_array().unwrap();
        assert!((2..12).contains(&anchors.len()), "{}", anchors.len());
        unsafe { screens_close(h) };
    }

    #[test]
    fn shapes_combine_into_a_path() {
        use serde_json::json;
        let dir = starter_copy();
        let h = open(dir.path());
        let rect = |id: &str, x: f64| json!({ "id": id, "type": "rect", "x": x, "y": 40.0, "width": 40.0, "height": 40.0, "fill": "{color.accent.default}" });
        for (op, x, width) in [
            ("union", 300.0, 60.0),
            ("subtract", 300.0, 20.0),
            ("intersect", 320.0, 20.0),
            ("exclude", 300.0, 60.0),
        ] {
            add_shape(h, rect("a", 300.0));
            add_shape(h, rect("b", 320.0));
            // The bottom one is kept, whatever order they are named in.
            let r = call(
                h,
                json!({ "cmd": "combine", "screen": "home", "nodes": ["b", "a"], "op": op }),
            );
            assert_eq!(r["ok"], true, "{op}: {r}");
            assert_eq!(r["node"], "a");
            let a = stored_layer(h, "a");
            assert_eq!(a["type"], "path");
            assert_eq!(a["fill"], "{color.accent.default}");
            assert_eq!(a["x"], x, "{op}: {a}");
            assert!(a["width"].is_null() && stored_layer(h, "b").is_null());
            let r = call(h, json!({ "cmd": "screen", "screen": "home" }));
            let shown = r["screen"]["children"].as_array().unwrap();
            let shown = shown.iter().find(|n| n["id"] == "a").unwrap();
            assert_eq!(shown["rect"]["w"], width, "{op}: {shown}");
            for _ in 0..3 {
                assert_eq!(call(h, json!({ "cmd": "undo" }))["ok"], true);
            }
        }

        // Nothing is left of shapes that don't touch, so nothing changes.
        add_shape(h, rect("a", 200.0));
        add_shape(h, rect("b", 320.0));
        let r = call(
            h,
            json!({ "cmd": "combine", "screen": "home", "nodes": ["a", "b"], "op": "intersect" }),
        );
        assert_eq!(r["ok"], false);
        assert_eq!(stored_layer(h, "b")["type"], "rect");

        let r = call(
            h,
            json!({ "cmd": "convert_to_path", "screen": "home", "node": "a" }),
        );
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(stored_layer(h, "a")["d"], "M0 0 L40 0 L40 40 L0 40 Z");
        unsafe { screens_close(h) };
    }

    #[test]
    fn images_that_move_say_how_long() {
        use serde_json::json;
        let dir = starter_copy();
        std::fs::create_dir_all(dir.path().join("assets")).unwrap();
        let lottie = json!({ "v": "5.5.7", "fr": 30, "ip": 0, "op": 60, "w": 40, "h": 20,
            "layers": [] });
        std::fs::write(dir.path().join("assets/a.json"), lottie.to_string()).unwrap();
        let h = open(dir.path());
        let r = call(h, json!({ "cmd": "motion", "src": "assets/a.json" }));
        let wanted = json!({ "duration": 2.0, "width": 40.0, "height": 20.0, "still": 1.0 });
        assert_eq!(r["motion"], wanted, "{r}");
        let r = call(h, json!({ "cmd": "motion", "src": "assets/none.gif" }));
        assert_eq!((&r["ok"], &r["motion"]), (&json!(true), &json!(null)));

        let node = json!({ "id": "wave", "type": "image", "src": "assets/a.json", "width": 40,
            "height": 20, "a11y": { "label": "Waving hand" } });
        let r = call(
            h,
            json!({ "cmd": "add_node", "screen": "home", "node": node }),
        );
        assert_eq!(r["ok"], true, "{r}");
        let set = |field: &str, value: serde_json::Value| {
            let r = call(
                h,
                json!({ "cmd": "set", "screen": "home", "node": "wave", "field": field,
                        "value": value }),
            );
            assert_eq!(r["ok"], true, "{r}");
            stored_layer(h, "wave")["playback"].clone()
        };
        assert_eq!(set("playback.loop", json!(false)), json!({ "loop": false }));
        assert_eq!(
            set("playback.still", json!(0.5)),
            json!({ "loop": false, "still": 0.5 })
        );
        set("playback.loop", json!(null));
        assert_eq!(
            set("playback.still", json!(null)),
            json!(null),
            "no empty object"
        );
        unsafe { screens_close(h) };
    }

    #[test]
    fn svg_goes_in_and_out() {
        use serde_json::json;
        let dir = starter_copy();
        let h = open(dir.path());
        let source = r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24"><path d="M2 2h20v20z"/><circle cx="12" cy="12" r="4" fill="#2457f5"/></svg>"##;
        let import = |node: &str, extra: serde_json::Value| {
            let mut req = json!({ "cmd": "import_svg", "screen": "home", "svg": source, "id": node, "ink": "{color.text.primary}" });
            for (k, v) in extra.as_object().unwrap() {
                req[k] = v.clone();
            }
            call(h, req)
        };
        let r = import("icon", json!({ "x": 300, "y": 40, "label": "Star" }));
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(r["warnings"], json!([]));
        let icon = stored_layer(h, "icon");
        assert_eq!(icon["x"], 300.0);
        let kids = icon["children"].as_array().unwrap();
        assert_eq!(kids.len(), 2);
        assert_eq!(kids[0]["fill"], "{color.text.primary}");
        assert!(kids[1]["fill"].as_str().unwrap().starts_with("{color."));

        // An id can only be used once, and bad files are refused.
        assert_eq!(import("icon", json!({}))["ok"], false);
        assert_eq!(import("other", json!({ "svg": "<p>" }))["ok"], false);

        let out = dir.path().join("icon.svg");
        let r = call(
            h,
            json!({ "cmd": "export_svg", "screen": "home", "node": "icon", "path": out }),
        );
        assert_eq!(r["ok"], true, "{r}");
        let written = std::fs::read_to_string(&out).unwrap();
        let r = import("again", json!({ "svg": written }));
        assert_eq!(r["ok"], true, "{r}");
        let r = call(h, json!({ "cmd": "export_svg", "screen": "home" }));
        assert!(r["svg"].as_str().unwrap().starts_with("<svg"), "{r}");
        unsafe { screens_close(h) };
    }
}
