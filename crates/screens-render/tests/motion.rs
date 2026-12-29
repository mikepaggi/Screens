//! Images that move: what the canvas shows as they play, and the frame shown
//! everywhere else.

use screens_core::Color;
use screens_core::display::display_list;
use screens_core::model::Modes;
use screens_core::project::Project;
use screens_core::resolve::resolve_screen;
use screens_core::svg::export_screen;
use screens_core::validate::validate_project_with;
use screens_render::canvas::{Painted, ScreenCache, ViewTransform, paint};
use screens_render::{RenderOptions, SkiaRasterRenderer};
use serde_json::{Value, json};
use skia_safe::{Data, Image, surfaces};
use std::io::Write;
use std::path::Path;

type Pixel = [u8; 3];
const WHITE: Pixel = [255; 3];
const RED: Pixel = [255, 0, 0];
const BLUE: Pixel = [0, 0, 255];
const GREEN: Pixel = [0, 128, 0];

/// Two seconds, 40 by 40: a red square that covers the left half in the first
/// second and the right half in the next.
fn lottie() -> Value {
    let half = |name: &str, x: i32, from: i32, to: i32| {
        json!({ "ty": 4, "nm": name, "ip": from, "op": to, "st": 0, "sr": 1, "ks": {},
            "shapes": [{ "ty": "gr", "it": [
                { "ty": "rc", "p": { "a": 0, "k": [x, 20] }, "s": { "a": 0, "k": [20, 40] },
                  "r": { "a": 0, "k": 0 } },
                { "ty": "fl", "c": { "a": 0, "k": [1, 0, 0, 1] }, "o": { "a": 0, "k": 100 } },
                { "ty": "tr", "p": { "a": 0, "k": [0, 0] }, "a": { "a": 0, "k": [0, 0] },
                  "s": { "a": 0, "k": [100, 100] }, "r": { "a": 0, "k": 0 },
                  "o": { "a": 0, "k": 100 } }
            ] }] })
    };
    json!({ "v": "5.5.7", "fr": 30, "ip": 0, "op": 60, "w": 40, "h": 40, "assets": [],
            "layers": [half("left", 10, 0, 30), half("right", 30, 30, 60)] })
}

/// A GIF frame: where it is, and the color that fills it.
type GifFrame = ([u8; 4], u8);

/// A 4 by 4 GIF, half a second for each frame. Color 0 is red and 1 is blue.
fn gif(frames: &[GifFrame]) -> Vec<u8> {
    let mut out = b"GIF89a\x04\0\x04\0\x81\0\0\xff\0\0\0\0\xff\0\0\0\0\0\0".to_vec();
    for ([x, y, w, h], color) in frames {
        out.extend([0x21, 0xf9, 4, 1 << 2, 50, 0, 0, 0]);
        out.extend([0x2c, *x, 0, *y, 0, *w, 0, *h, 0, 0, 2]);
        // Clearing the table before each pixel keeps every code 3 bits long.
        let pixels = (0..w * h).flat_map(|_| [4, u32::from(*color)]);
        let (mut data, mut held, mut bits) = (Vec::new(), 0u32, 0);
        for code in pixels.chain([5]) {
            held |= code << bits;
            bits += 3;
            while bits >= 8 {
                data.push(held as u8);
                held >>= 8;
                bits -= 8;
            }
        }
        data.push(held as u8);
        out.push(data.len() as u8);
        out.extend(data);
        out.push(0);
    }
    out.push(0x3b);
    out
}

/// Red, then its left half blue, then its right half too.
fn halves() -> Vec<u8> {
    gif(&[([0, 0, 4, 4], 0), ([0, 0, 2, 4], 1), ([2, 0, 2, 4], 1)])
}

/// A project with one 100 by 100 screen.
fn project(children: Value) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let write = |file: &str, bytes: &[u8]| {
        let path = dir.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    };
    let manifest = json!({ "format": "screens/0", "name": "P" });
    write("screens.json", manifest.to_string().as_bytes());
    let screen = json!({ "format": "screens/0", "id": "a", "name": "A", "width": 100,
        "height": 100, "fill": "#ffffff", "children": children });
    write("screens/a.json", screen.to_string().as_bytes());
    write("assets/move.json", lottie().to_string().as_bytes());
    write("assets/halves.gif", &halves());
    dir
}

fn image(src: &str, playback: Value) -> Value {
    json!({ "id": "motion", "type": "image", "src": src, "width": 100, "height": 100,
            "playback": playback, "a11y": { "label": "Moving" } })
}

/// The canvas `time` seconds in, or with nothing moving.
fn canvas(dir: &Path, time: Option<f64>) -> (Painted, Image) {
    let fonts = SkiaRasterRenderer::for_project(dir);
    canvas_with(dir, &fonts, time)
}

fn canvas_with(dir: &Path, fonts: &SkiaRasterRenderer, time: Option<f64>) -> (Painted, Image) {
    let project = Project::open(dir).unwrap();
    let mut cache = ScreenCache::default();
    let mut drawing = cache.begin(&project, 1, fonts, &Modes::new(), None, false);
    let frames = drawing.all_screens().unwrap();
    let view = ViewTransform {
        offset_x: 0.0,
        offset_y: 0.0,
        zoom: 1.0,
        pixel_scale: 1.0,
    };
    let mut surface = surfaces::raster_n32_premul((100, 100)).unwrap();
    let canvas = surface.canvas();
    let painted = paint(canvas, (100, 100), fonts, &frames, view, Color::BLACK, time);
    (painted, surface.image_snapshot())
}

fn exported(dir: &Path) -> Image {
    let project = Project::open(dir).unwrap();
    let renderer = SkiaRasterRenderer::for_project(dir);
    let (screen, _) = resolve_screen(&project, "a").unwrap();
    let opts = RenderOptions {
        scale: 1.0,
        assets_root: dir.to_owned(),
    };
    let png = renderer.png(&display_list(&screen), &opts).unwrap();
    Image::from_encoded(Data::new_copy(&png)).unwrap()
}

fn pixel(image: &Image, x: i32, y: i32) -> Pixel {
    let pixels = image.peek_pixels().map(|p| p.get_color((x, y)));
    let color = pixels.unwrap_or_else(|| {
        let raster = image.make_raster_image(None, None).unwrap();
        raster.peek_pixels().unwrap().get_color((x, y))
    });
    [color.r(), color.g(), color.b()]
}

/// The middle of the left and right halves.
fn sides(image: &Image) -> (Pixel, Pixel) {
    (pixel(image, 25, 50), pixel(image, 75, 50))
}

#[test]
fn a_lottie_file_plays_and_starts_again() {
    let dir = project(json!([image("assets/move.json", json!({}))]));
    let at = |time| canvas(dir.path(), Some(time));
    assert_eq!(sides(&at(0.5).1), (RED, WHITE));
    assert_eq!(sides(&at(1.5).1), (WHITE, RED));
    let (painted, image) = at(2.5);
    assert_eq!(sides(&image), (RED, WHITE), "the second time around");
    assert!(painted.has_motion && painted.next.is_some());
}

#[test]
fn one_that_plays_once_stays_on_its_last_frame() {
    let once = json!({ "loop": false });
    let dir = project(json!([image("assets/move.json", once)]));
    assert!(canvas(dir.path(), Some(1.0)).0.next.is_some());
    let (painted, image) = canvas(dir.path(), Some(60.0));
    assert_eq!(sides(&image), (WHITE, RED));
    assert!(painted.has_motion && !painted.next.is_some() && !painted.playing);
}

#[test]
fn where_nothing_moves_the_still_frame_shows() {
    let halfway = project(json!([image("assets/move.json", json!({}))]));
    let early = project(json!([image("assets/move.json", json!({ "still": 0.5 }))]));
    let past = project(json!([image("assets/move.json", json!({ "still": 9 }))]));
    for (dir, shown) in [
        (&halfway, (WHITE, RED)),
        (&early, (RED, WHITE)),
        (&past, (WHITE, RED)),
    ] {
        let (painted, image) = canvas(dir.path(), None);
        assert_eq!(sides(&image), shown);
        assert!(painted.has_motion && !painted.next.is_some());
        assert_eq!(sides(&exported(dir.path())), shown, "as in a PNG");
    }
}

#[test]
fn a_gif_plays_with_frames_that_only_have_what_changed() {
    let dir = project(json!([image("assets/halves.gif", json!({}))]));
    let fonts = SkiaRasterRenderer::for_project(dir.path());
    let at = |time| sides(&canvas_with(dir.path(), &fonts, Some(time)).1);
    // In order, then back, then past one.
    assert_eq!(at(0.1), (RED, RED));
    assert_eq!(at(0.6), (BLUE, RED));
    assert_eq!(at(1.1), (BLUE, BLUE));
    assert_eq!(at(0.6), (BLUE, RED));
    assert_eq!(at(0.1), (RED, RED));
    assert_eq!(at(1.1), (BLUE, BLUE));
    assert_eq!(sides(&exported(dir.path())), (RED, RED), "its first frame");
}

#[test]
fn a_gif_with_one_frame_does_not_move() {
    let dir = project(json!([image("assets/one.gif", json!({}))]));
    let one = gif(&[([0, 0, 4, 4], 1)]);
    std::fs::write(dir.path().join("assets/one.gif"), one).unwrap();
    let (painted, image) = canvas(dir.path(), Some(1.0));
    assert_eq!(sides(&image), (BLUE, BLUE));
    assert!(!painted.has_motion && !painted.next.is_some());
}

/// The canvas draws what moves apart from the rest, so the order and the clips
/// around it have to come out the same.
#[test]
fn what_is_around_a_moving_layer_stays_in_place() {
    let rect = |id: &str, x: i32, fill: &str| {
        json!({ "id": id, "type": "rect", "x": x, "y": 0, "width": 20, "height": 100,
                "fill": fill })
    };
    let frame = json!({ "id": "card", "type": "frame", "width": 60, "height": 100,
        "fill": "#ffffff", "children": [
            rect("under", 0, "#008000"),
            image("assets/move.json", json!({})),
            rect("over", 30, "#0000ff"),
            rect("cut", 50, "#0000ff")
        ] });
    let dir = project(json!([frame, rect("after", 80, "#008000")]));
    let row = |image: &Image| [5, 25, 40, 55, 70, 90].map(|x| pixel(image, x, 50));
    let left = canvas(dir.path(), Some(0.5)).1;
    assert_eq!(row(&left), [RED, RED, BLUE, BLUE, WHITE, GREEN]);
    let right = canvas(dir.path(), Some(1.5)).1;
    assert_eq!(row(&right), [GREEN, WHITE, BLUE, BLUE, WHITE, GREEN]);
    let still = canvas(dir.path(), None).1;
    assert_eq!(row(&still), row(&exported(dir.path())));
}

#[test]
fn a_dotlottie_file_brings_its_images() {
    let dir = project(json!([image("assets/photo.lottie", json!({}))]));
    let mut doc = lottie();
    doc["assets"] = json!([{ "id": "pic", "w": 40, "h": 40, "u": "/images/", "p": "blue.png",
        "e": 0 }]);
    doc["layers"] = json!([{ "ty": 2, "nm": "pic", "refId": "pic", "ip": 0, "op": 60, "st": 0,
        "sr": 1, "ks": {} }]);
    let blue = {
        let mut surface = surfaces::raster_n32_premul((40, 40)).unwrap();
        surface.canvas().clear(skia_safe::Color::BLUE);
        let image = surface.image_snapshot();
        let format = skia_safe::EncodedImageFormat::PNG;
        image.encode(None, format, None).unwrap()
    };
    let file = std::fs::File::create(dir.path().join("assets/photo.lottie")).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let manifest = json!({ "version": "1.0", "animations": [{ "id": "main" }] }).to_string();
    let doc = doc.to_string();
    for (name, bytes) in [
        ("manifest.json", manifest.as_bytes()),
        ("animations/main.json", doc.as_bytes()),
        ("images/blue.png", blue.as_bytes()),
    ] {
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        zip.start_file(name, options).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
    assert_eq!(sides(&canvas(dir.path(), Some(0.5)).1), (BLUE, BLUE));
}

#[test]
fn a_file_that_changes_is_read_again() {
    let dir = project(json!([image("assets/move.json", json!({}))]));
    let fonts = SkiaRasterRenderer::for_project(dir.path());
    let info = |file: &str| fonts.motion(&dir.path().join(file));
    let found = info("assets/move.json").unwrap();
    assert_eq!((found.duration, found.still), (2.0, 1.0));
    assert_eq!((found.width, found.height), (40.0, 40.0));

    let mut longer = lottie();
    longer["op"] = json!(120);
    std::fs::write(dir.path().join("assets/move.json"), longer.to_string()).unwrap();
    assert_eq!(info("assets/move.json").unwrap().duration, 4.0);
    assert_eq!(info("assets/halves.gif").unwrap().still, 0.0);
    assert_eq!(info("assets/none.json"), None);
}

#[test]
fn an_svg_has_the_still_frame() {
    let dir = project(json!([image("assets/move.json", json!({}))]));
    let project = Project::open(dir.path()).unwrap();
    let renderer = SkiaRasterRenderer::for_project(dir.path());
    let (screen, _) = resolve_screen(&project, "a").unwrap();
    let svg = export_screen(&screen, &renderer, dir.path());
    assert!(svg.contains("href=\"data:image/png;base64,iVBOR"), "{svg}");
}

#[test]
fn files_that_cannot_be_shown_say_why() {
    for (src, bytes, code) in [
        ("assets/hero.riv", "RIVE", "image-unsupported"),
        ("assets/hero.mp4", "", "image-unsupported"),
        ("assets/logo.svg", "<svg/>", "image-unsupported"),
        ("assets/photo.WEBP", "RIFF", "image-unsupported"),
        ("assets/other.json", "{\"name\":\"x\"}", "image-unreadable"),
        ("assets/broken.json", "{", "image-unreadable"),
        ("assets/broken.lottie", "not a zip", "image-unreadable"),
        ("assets/gone.json", "", "image-missing"),
    ] {
        let dir = project(json!([image(src, json!({}))]));
        if code != "image-missing" {
            std::fs::write(dir.path().join(src), bytes).unwrap();
        }
        let project = Project::open(dir.path()).unwrap();
        let renderer = SkiaRasterRenderer::for_project(dir.path());
        let found = validate_project_with(&project, &renderer);
        let images: Vec<&str> = found.iter().map(|d| d.code.as_ref()).collect();
        assert!(images.contains(&code), "{src}: {found:#?}");
        // The canvas draws it as missing.
        assert!(!canvas(dir.path(), Some(0.0)).0.has_motion);
    }
}

#[test]
fn playback_is_checked() {
    let still = project(json!([image("assets/move.json", json!({ "still": -1 }))]));
    let rect = json!({ "id": "r", "type": "rect", "width": 10, "height": 10,
        "playback": { "loop": false } });
    for (dir, code) in [
        (&still, "bad-value"),
        (&project(json!([rect])), "bad-field"),
    ] {
        let project = Project::open(dir.path()).unwrap();
        let found = validate_project_with(&project, &SkiaRasterRenderer::for_project(dir.path()));
        assert!(found.iter().any(|d| d.code == code), "{found:#?}");
    }
}

#[test]
fn an_unsupported_file_says_what_to_use() {
    for (src, wanted) in [
        ("assets/logo.svg", "`screens svg import`"),
        ("assets/photo.webp", "use a PNG, JPEG or GIF file"),
        ("assets/hero.riv", "use a Lottie or GIF file"),
    ] {
        let dir = project(json!([image(src, json!({}))]));
        std::fs::write(dir.path().join(src), "").unwrap();
        let project = Project::open(dir.path()).unwrap();
        let found = validate_project_with(&project, &SkiaRasterRenderer::for_project(dir.path()));
        let problem = found.iter().find(|d| d.code == "image-unsupported");
        assert!(problem.unwrap().message.contains(wanted), "{found:#?}");
    }
}

/// The canvas isn't drawn more often than something in it changes.
#[test]
fn the_canvas_says_when_the_next_frame_is_due() {
    let next = |children: Value, time| {
        let next = canvas(project(children).path(), Some(time)).0.next;
        next.map(|n| (n * 1000.0).round() / 1000.0)
    };
    // 30 frames a second, for two seconds.
    let lottie = || image("assets/move.json", json!({}));
    assert_eq!(next(json!([lottie()]), 0.51), Some(0.533));
    assert_eq!(
        next(json!([lottie()]), 2.51),
        Some(2.533),
        "the next time around"
    );
    // Half a second for each frame.
    let gif = || image("assets/halves.gif", json!({}));
    assert_eq!(next(json!([gif()]), 0.51), Some(1.0));
    // The one that changes first.
    let mut other = gif();
    other["id"] = "other".into();
    assert_eq!(next(json!([lottie(), other]), 0.98), Some(1.0));
    // At its end, one that plays once is drawn again to say that it is over.
    let once = json!([image("assets/move.json", json!({ "loop": false }))]);
    assert_eq!(next(once.clone(), 1.98), Some(2.0));
    assert_eq!(next(once, 2.0), None);
}

/// Drawing at the time a frame is due shows that frame, not the one before.
#[test]
fn each_frame_is_drawn_once() {
    let dir = project(json!([image("assets/move.json", json!({}))]));
    let fonts = SkiaRasterRenderer::for_project(dir.path());
    let (mut time, mut drawn) = (0.0, 0);
    while time < 4.0 - 1e-6 {
        let next = canvas_with(dir.path(), &fonts, Some(time)).0.next.unwrap();
        assert!(next - time > 0.03, "{next} after {time}");
        (time, drawn) = (next, drawn + 1);
    }
    assert_eq!(drawn, 120);
}

/// One line of text, on a file of its own size.
fn text(family: &str, style: &str) -> Value {
    json!({ "v": "5.5.7", "fr": 30, "ip": 0, "op": 60, "w": 100, "h": 100, "assets": [],
        "fonts": { "list": [{ "fName": "Main", "fFamily": family, "fStyle": style }] },
        "layers": [{ "ty": 5, "ip": 0, "op": 60, "st": 0, "sr": 1,
            "ks": { "p": { "a": 0, "k": [5, 80] } },
            "t": { "a": [], "m": { "g": 1, "a": { "a": 0, "k": [0, 0] } }, "p": {},
                "d": { "k": [{ "t": 0, "s": { "s": 60, "f": "Main", "t": "HAH", "j": 0,
                    "tr": 0, "lh": 72, "ls": 0, "fc": [0, 0, 0] } }] } } }] })
}

/// Its pixels, and the codes and messages of what validation finds.
fn drawn_text(animation: &Value, fonts: &[&str]) -> (Vec<Pixel>, Vec<(String, String)>) {
    let dir = project(json!([image("assets/text.json", json!({}))]));
    let assets = dir.path().join("assets");
    std::fs::write(assets.join("text.json"), animation.to_string()).unwrap();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    for font in fonts {
        std::fs::copy(fixtures.join(font), assets.join("font.ttf")).unwrap();
    }
    let shown = exported(dir.path());
    let pixels = (0..100 * 100).map(|i| pixel(&shown, i % 100, i / 100));
    let project = Project::open(dir.path()).unwrap();
    let found = validate_project_with(&project, &SkiaRasterRenderer::for_project(dir.path()));
    let found = found.into_iter().map(|d| (d.code.to_string(), d.message));
    (pixels.collect(), found.collect())
}

fn has_ink(pixels: &[Pixel]) -> bool {
    pixels.iter().any(|p| p[0] < 100)
}

#[test]
fn text_is_drawn_in_the_projects_font() {
    let (own, found) = drawn_text(&text("Screens Test", "Regular"), &["ScreensTest.ttf"]);
    assert!(has_ink(&own));
    assert!(
        found.iter().all(|(code, _)| code != "font-missing"),
        "{found:?}"
    );

    // Inside a composition too.
    let mut nested = text("Screens Test", "Regular");
    let layers = nested["layers"].take();
    nested["assets"] = json!([{ "id": "inner", "layers": layers }]);
    nested["layers"] = json!([{ "ty": 0, "refId": "inner", "ip": 0, "op": 60, "st": 0,
        "sr": 1, "w": 100, "h": 100, "ks": {} }]);
    assert!(drawn_text(&nested, &["ScreensTest.ttf"]).0 == own);
}

#[test]
fn text_in_a_font_that_is_not_there_gets_another_and_a_warning() {
    let (pixels, found) = drawn_text(&text("No Such Font", "Bold"), &[]);
    let warning = found.iter().find(|(code, _)| code == "font-missing");
    let message = &warning.expect("a warning").1;
    assert!(message.contains("No Such Font") && message.contains("assets/text.json"));
    // Computers without any font have nothing to draw it with.
    if SkiaRasterRenderer::new().installed_families().is_empty() {
        return;
    }
    assert!(has_ink(&pixels));
}

/// Helvetica has tables that only Apple uses.
#[cfg(target_os = "macos")]
#[test]
fn text_is_drawn_in_an_installed_font() {
    for style in ["Regular", "Bold Oblique"] {
        assert!(
            has_ink(&drawn_text(&text("Helvetica", style), &[]).0),
            "{style}"
        );
    }
}

#[test]
fn letters_that_come_with_the_file_need_no_font() {
    let mut animation = text("No Such Font", "Regular");
    animation["chars"] = json!([{ "ch": "H", "size": 60, "style": "Regular", "w": 70,
        "fFamily": "No Such Font", "data": { "shapes": [] } }]);
    let (_, found) = drawn_text(&animation, &[]);
    assert!(
        found.iter().all(|(code, _)| code != "font-missing"),
        "{found:?}"
    );
}

/// Projects are compared and exported on other threads while the canvas plays.
#[test]
fn animations_play_on_several_threads() {
    let dir = project(json!([image("assets/move.json", json!({}))]));
    std::thread::scope(|threads| {
        for _ in 0..4 {
            threads.spawn(|| {
                for i in 0..20 {
                    let right = i % 2 == 1;
                    let time = if right { 1.5 } else { 0.5 };
                    let shown = if right { (WHITE, RED) } else { (RED, WHITE) };
                    assert_eq!(sides(&canvas(dir.path(), Some(time)).1), shown);
                }
            });
        }
    });
}
