//! Plays image files that move: Lottie through ThorVG, GIF through Skia. Each
//! gives one frame at a time as an image, so everything else about the layer,
//! such as its corners and opacity, is drawn as for a still one.

use screens_core::motion::{MotionFormat, needed_fonts, read_lottie};
use serde_json::Value as Json;
use skia_safe::codec::{self, Codec, codec_animation::DisposalMethod};
use skia_safe::font_style::{Slant, Weight, Width};
use skia_safe::textlayout::FontCollection;
use skia_safe::{
    AlphaType, ColorSpace, ColorType, Data, FontStyle, ISize, Image, ImageInfo, Typeface, images,
};
use std::collections::{BTreeMap, HashMap};
use std::ffi::CString;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::ptr::null;
use std::sync::{Mutex, OnceLock};
use thorvg_sys as tvg;

/// The longest side, in pixels, that a vector animation is drawn at. Zoomed in
/// further it gets softer, instead of slower with every step.
const MAX_SIDE: f64 = 2048.0;

/// A file that moves, ready to give the frame at any time.
pub(crate) struct Motion {
    player: Player,
    /// In seconds.
    pub duration: f64,
    /// The size it was made at.
    pub size: (f64, f64),
    /// The last frame given, by number and size, as a canvas that is panned
    /// draws the same one again.
    last: Option<(FrameKey, Image)>,
}

/// A frame's number, and its size in pixels.
type FrameKey = (u32, (i32, i32));

enum Player {
    Lottie(Lottie),
    Gif(Gif),
}

impl Motion {
    /// `None` when the file can't be read, or is a GIF that doesn't move.
    pub fn open(path: &Path, fonts: &FontCollection) -> Option<Self> {
        match MotionFormat::of(path.to_str()?)? {
            MotionFormat::Lottie => {
                let mut doc = read_lottie(path).ok()?;
                give_fonts(&mut doc, fonts);
                let size = (doc["w"].as_f64()?, doc["h"].as_f64()?);
                let lottie = Lottie::new(&doc.to_string())?;
                let duration = f64::from(lottie.frames) / doc["fr"].as_f64()?;
                Some(Motion {
                    player: Player::Lottie(lottie),
                    duration,
                    size,
                    last: None,
                })
            }
            MotionFormat::Gif => {
                let gif = Gif::new(&std::fs::read(path).ok()?)?;
                let size = gif.info.dimensions();
                Some(Motion {
                    duration: *gif.ends.last()?,
                    size: (f64::from(size.width), f64::from(size.height)),
                    player: Player::Gif(gif),
                    last: None,
                })
            }
        }
    }

    /// The time of the frame to show where nothing moves, if the layer doesn't
    /// say.
    pub fn default_still(&self) -> f64 {
        match self.player {
            Player::Lottie(_) => self.duration / 2.0,
            Player::Gif(_) => 0.0,
        }
    }

    /// Which frame is shown `time` seconds in, and when the one after it is due.
    /// Lottie could draw what is between two frames, but its frame rate is how
    /// it was made to look, and drawing more often takes that much more work.
    fn frame_at(&self, time: f64) -> (u32, f64) {
        match &self.player {
            Player::Lottie(lottie) => {
                let rate = f64::from(lottie.frames) / self.duration;
                // A time that is a frame's own start can come out a little less.
                let index = (time * rate + 1e-6).floor();
                // A layer that ends with the animation is gone at the very end.
                let last = (f64::from(lottie.frames) - 1.0).max(0.0).ceil();
                let index = index.min(last);
                (index as u32, ((index + 1.0) / rate).min(self.duration))
            }
            Player::Gif(gif) => {
                let index = gif.ends.partition_point(|end| *end <= time + 1e-6);
                let index = index.min(gif.ends.len() - 1);
                (index as u32, gif.ends[index])
            }
        }
    }

    /// How long after `time` another frame is due.
    pub fn next_in(&self, time: f64) -> f64 {
        (self.frame_at(time).1 - time).max(0.0)
    }

    /// The frame `time` seconds in, for a layer of `size` pixels.
    pub fn frame(&mut self, time: f64, size: (f64, f64)) -> Option<Image> {
        let (index, _) = self.frame_at(time.clamp(0.0, self.duration));
        match &mut self.player {
            Player::Lottie(lottie) => {
                // In its own proportions; the caller stretches it to the layer.
                let (w, h) = self.size;
                let scale = (size.0 / w).max(size.1 / h).min(MAX_SIDE / w.max(h));
                let pixels = |side: f64| (side * scale).ceil().max(1.0) as i32;
                let size = (pixels(w), pixels(h));
                let key = (index, size);
                if let Some((last, image)) = &self.last
                    && *last == key
                {
                    return Some(image.clone());
                }
                let image = lottie.draw(index as f32, size)?;
                self.last = Some((key, image.clone()));
                Some(image)
            }
            Player::Gif(gif) => {
                let key = (index, (0, 0));
                if let Some((last, image)) = &self.last
                    && *last == key
                {
                    return Some(image.clone());
                }
                let image = gif.draw(index as usize)?;
                self.last = Some((key, image.clone()));
                Some(image)
            }
        }
    }
}

/// Where a layer that plays is `time` seconds after it started, and whether it
/// goes on moving after that.
pub(crate) fn position(time: f64, duration: f64, repeat: bool) -> (f64, bool) {
    if repeat {
        (time.rem_euclid(duration), true)
    } else {
        (time.min(duration), time < duration)
    }
}

/// An animation on a ThorVG canvas of its own.
struct Lottie {
    animation: tvg::Tvg_Animation,
    canvas: tvg::Tvg_Canvas,
    /// What ThorVG draws into. It keeps a pointer to this, so it is only
    /// replaced together with the target.
    pixels: Vec<u32>,
    size: (i32, i32),
    frames: f32,
}

fn ok(result: tvg::Tvg_Result) -> Option<()> {
    (result == tvg::Tvg_Result::TVG_RESULT_SUCCESS).then_some(())
}

/// Starts ThorVG, once. It stays for as long as the program runs.
fn engine() -> bool {
    static STARTED: OnceLock<bool> = OnceLock::new();
    // SAFETY: called once, before anything else of ThorVG. No threads of its own.
    *STARTED.get_or_init(|| ok(unsafe { tvg::tvg_engine_init(0) }).is_some())
}

/// Gives ThorVG the fonts a file's text needs, as it has none itself and leaves
/// out text without one. It keeps fonts by name for the whole program, so each
/// gets a name of its own here: two projects can have different fonts that are
/// called the same.
fn give_fonts(doc: &mut Json, fonts: &FontCollection) {
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    let mut given = Vec::new();
    for (i, font) in needed_fonts(doc) {
        let family = font["fFamily"].as_str().unwrap_or_default();
        let style = font_style(font["fStyle"].as_str().unwrap_or_default());
        let mut faces = fonts.clone().find_typefaces(&[family], style);
        let other = fonts.fallback_manager();
        faces.extend(other.and_then(|m| m.legacy_make_typeface(None, style)));
        let found = faces.iter().find_map(|f| Some((f, load_font(f)?)));
        if let (Some((face, name)), Some(old)) = (found, font["fName"].as_str()) {
            names.insert(old.to_owned(), name.clone());
            given.push((i, name, face.font_style().slant() != Slant::Upright));
        }
    }
    for (i, name, italic) in given {
        let font = &mut doc["fonts"]["list"][i];
        font["fName"] = name.into();
        if italic {
            // It would slant the letters once more.
            font["fStyle"] = "".into();
        }
    }
    if names.is_empty() {
        return;
    }
    rename_fonts(&mut doc["layers"], &names);
    for asset in doc["assets"].as_array_mut().into_iter().flatten() {
        if let Some(layers) = asset.get_mut("layers") {
            rename_fonts(layers, &names);
        }
    }
}

/// Changes the fonts that text layers ask for.
fn rename_fonts(layers: &mut Json, names: &BTreeMap<String, String>) {
    for layer in layers.as_array_mut().into_iter().flatten() {
        let texts = layer.pointer_mut("/t/d/k").and_then(Json::as_array_mut);
        for text in texts.into_iter().flatten() {
            if let Some(font) = text.pointer_mut("/s/f")
                && let Some(name) = font.as_str().and_then(|f| names.get(f))
            {
                *font = name.as_str().into();
            }
        }
    }
}

/// What a style's name, such as `SemiBold Italic`, asks for.
fn font_style(name: &str) -> FontStyle {
    let name = name.to_lowercase().replace([' ', '-'], "");
    // Names that are part of another one come after it.
    let weight = [
        ("extralight", 200),
        ("ultralight", 200),
        ("semibold", 600),
        ("demi", 600),
        ("extrabold", 800),
        ("ultrabold", 800),
        ("thin", 100),
        ("light", 300),
        ("medium", 500),
        ("bold", 700),
        ("black", 900),
        ("heavy", 900),
    ]
    .into_iter()
    .find_map(|(word, weight)| name.contains(word).then_some(weight));
    let slanted = name.contains("italic") || name.contains("oblique");
    let slant = if slanted {
        Slant::Italic
    } else {
        Slant::Upright
    };
    FontStyle::new(Weight::from(weight.unwrap_or(400)), Width::NORMAL, slant)
}

/// Loads a font into ThorVG, once, and gives the name it has there. `None` when
/// ThorVG can't draw its letters.
fn load_font(face: &Typeface) -> Option<String> {
    static LOADED: Mutex<Option<HashMap<u64, bool>>> = Mutex::new(None);
    if !engine() {
        return None;
    }
    let file = font_file(face)?;
    let mut hasher = DefaultHasher::new();
    file.hash(&mut hasher);
    let id = hasher.finish();
    let name = format!("screens-{id:x}");
    let mut loaded = LOADED.lock().unwrap_or_else(|e| e.into_inner());
    let works = *loaded.get_or_insert_default().entry(id).or_insert_with(|| {
        let (Ok(name), Ok(size)) = (CString::new(name.as_str()), u32::try_from(file.len())) else {
            return false;
        };
        // SAFETY: `file` has `size` bytes, and is copied.
        let result = unsafe {
            tvg::tvg_font_load_data(
                name.as_ptr(),
                file.as_ptr().cast(),
                size,
                c"ttf".as_ptr(),
                true,
            )
        };
        ok(result).is_some()
    });
    works.then_some(name)
}

/// A font file with the tables that ThorVG reads. An installed font can be one
/// of several in a file, or have no file to open.
fn font_file(face: &Typeface) -> Option<Vec<u8>> {
    // Sorted, as they have to be in the file.
    let tags = [
        b"CFF ", b"cmap", b"glyf", b"head", b"hhea", b"hmtx", b"kern", b"loca", b"maxp",
    ];
    let tables: Vec<(&[u8; 4], Data)> = tags
        .into_iter()
        .filter_map(|tag| {
            let data = face.copy_table_data(u32::from_be_bytes(*tag))?;
            // Apple's own version of this one makes ThorVG refuse the font, and
            // text only loses its kerning without it.
            (tag != b"kern" || data.as_bytes().starts_with(&[0, 0])).then_some((tag, data))
        })
        .collect();
    let has = |tag: &[u8; 4]| tables.iter().any(|(t, _)| *t == tag);
    let kind: u32 = match (has(b"glyf"), has(b"CFF ")) {
        (true, _) => 0x0001_0000,
        (_, true) => u32::from_be_bytes(*b"OTTO"),
        // Its letters are pictures, or in a format ThorVG doesn't know.
        _ => return None,
    };
    let mut out = kind.to_be_bytes().to_vec();
    out.extend((tables.len() as u16).to_be_bytes());
    // Three numbers that only help to search the list.
    out.extend([0; 6]);
    let mut at = out.len() + 16 * tables.len();
    for (tag, data) in &tables {
        out.extend(*tag);
        for number in [0, at, data.len()] {
            out.extend(u32::try_from(number).ok()?.to_be_bytes());
        }
        at += data.len().next_multiple_of(4);
    }
    for (_, data) in &tables {
        out.extend(data.as_bytes());
        out.resize(out.len().next_multiple_of(4), 0);
    }
    Some(out)
}

impl Lottie {
    fn new(json: &str) -> Option<Self> {
        if !engine() {
            return None;
        }
        // SAFETY: both handles are made here and freed once, by `drop`. The
        // canvas shares the picture, which belongs to the animation. The JSON
        // is copied, so it need not outlive the call.
        unsafe {
            let mut lottie = Lottie {
                animation: tvg::tvg_animation_new(),
                canvas: tvg::tvg_swcanvas_create(tvg::Tvg_Engine_Option::TVG_ENGINE_OPTION_DEFAULT),
                pixels: Vec::new(),
                size: (0, 0),
                frames: 0.0,
            };
            if lottie.animation.is_null() || lottie.canvas.is_null() {
                return None;
            }
            let picture = tvg::tvg_animation_get_picture(lottie.animation);
            let length = u32::try_from(json.len()).ok()?;
            let kind = c"lottie+json".as_ptr();
            ok(tvg::tvg_picture_load_data(
                picture,
                json.as_ptr().cast(),
                length,
                kind,
                null(),
                true,
            ))?;
            ok(tvg::tvg_animation_get_total_frame(
                lottie.animation,
                &mut lottie.frames,
            ))?;
            (lottie.frames > 0.0).then_some(lottie)
        }
    }

    fn draw(&mut self, frame: f32, size: (i32, i32)) -> Option<Image> {
        let (w, h) = size;
        // SAFETY: the handles are valid until `drop`. `pixels` has room for
        // `w * h`, is not resized while it is the target, and drawing is over
        // after `tvg_canvas_sync`.
        unsafe {
            let picture = tvg::tvg_animation_get_picture(self.animation);
            if self.size != size {
                let first = self.pixels.is_empty();
                let mut pixels = vec![0; w as usize * h as usize];
                ok(tvg::tvg_swcanvas_set_target(
                    self.canvas,
                    pixels.as_mut_ptr(),
                    w as u32,
                    w as u32,
                    h as u32,
                    tvg::Tvg_Colorspace::TVG_COLORSPACE_ABGR8888,
                ))?;
                self.pixels = pixels;
                self.size = size;
                ok(tvg::tvg_picture_set_size(picture, w as f32, h as f32))?;
                if first {
                    ok(tvg::tvg_canvas_add(self.canvas, picture))?;
                }
            }
            // Refused when it is the frame shown already, which is fine.
            tvg::tvg_animation_set_frame(self.animation, frame);
            ok(tvg::tvg_canvas_update(self.canvas))?;
            ok(tvg::tvg_canvas_draw(self.canvas, true))?;
            ok(tvg::tvg_canvas_sync(self.canvas))?;
        }
        let mut bytes = vec![0; self.pixels.len() * 4];
        for (to, pixel) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(&self.pixels) {
            *to = pixel.to_le_bytes();
        }
        image(&bytes, &info(ISize::new(w, h)))
    }
}

impl Drop for Lottie {
    fn drop(&mut self) {
        // SAFETY: neither handle is used after this. The canvas goes first, as
        // it draws the animation's picture. Null is refused, not followed.
        unsafe {
            tvg::tvg_canvas_destroy(self.canvas);
            tvg::tvg_animation_del(self.animation);
        }
    }
}

struct Gif {
    codec: Codec<'static>,
    info: ImageInfo,
    /// When each frame ends, in seconds from the start.
    ends: Vec<f64>,
    /// The frame drawn last, and which one it is. Most frames only have what is
    /// different from the one before.
    pixels: Vec<u8>,
    drawn: Option<usize>,
}

impl Gif {
    fn new(bytes: &[u8]) -> Option<Self> {
        let mut codec = Codec::from_data(Data::new_copy(bytes))?;
        let count = codec.get_frame_count();
        if count < 2 {
            return None;
        }
        let mut end = 0.0;
        let ends = (0..count)
            .map(|i| {
                // Browsers show frames that say they take no time for 0.1 seconds.
                let ms = codec.get_frame_info(i).map_or(0, |f| f.duration);
                end += if ms <= 10 {
                    0.1
                } else {
                    f64::from(ms) / 1000.0
                };
                end
            })
            .collect();
        let info = info(codec.dimensions());
        Some(Gif {
            codec,
            pixels: vec![0; info.compute_min_byte_size()],
            info,
            ends,
            drawn: None,
        })
    }

    fn draw(&mut self, index: usize) -> Option<Image> {
        let needs = self.codec.get_frame_info(index)?.required_frame;
        // Skia draws every frame this one builds on, unless it is told that one
        // is there already.
        let prior = self.drawn.filter(|&at| {
            needs != codec::NO_FRAME
                && at < index
                && at as i64 >= i64::from(needs)
                && self
                    .codec
                    .get_frame_info(at)
                    .is_some_and(|f| f.disposal_method != DisposalMethod::RestorePrevious)
        });
        let options = codec::Options {
            frame_index: index,
            prior_frame: prior,
            ..Default::default()
        };
        self.drawn = None;
        let row = self.info.min_row_bytes();
        let result =
            self.codec
                .get_pixels_with_options(&self.info, &mut self.pixels, row, Some(&options));
        if result != codec::Result::Success {
            return None;
        }
        self.drawn = Some(index);
        image(&self.pixels, &self.info)
    }
}

fn info(size: ISize) -> ImageInfo {
    ImageInfo::new(
        size,
        ColorType::RGBA8888,
        AlphaType::Premul,
        ColorSpace::new_srgb(),
    )
}

fn image(pixels: &[u8], info: &ImageInfo) -> Option<Image> {
    images::raster_from_data(info, Data::new_copy(pixels), info.min_row_bytes())
}
