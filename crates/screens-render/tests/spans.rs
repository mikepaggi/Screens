//! Spans as they are measured and drawn. The test font's characters are boxes
//! 1em wide, with ink 0.7em tall from the baseline.

use screens_core::project::Project;
use screens_core::resolve::{Rect, ResolvedScreen, View, resolve_view};
use screens_render::{RenderOptions, SkiaRasterRenderer};
use serde_json::{Value, json};

const FONT: &[u8] = include_bytes!("fixtures/ScreensTest.ttf");

fn shown(node: Value) -> (tempfile::TempDir, ResolvedScreen, SkiaRasterRenderer) {
    let dir = tempfile::tempdir().unwrap();
    let write = |path: &str, bytes: &[u8]| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    };
    write("assets/ScreensTest.ttf", FONT);
    let manifest = json!({ "format": "screens/0", "name": "T" });
    write("screens.json", manifest.to_string().as_bytes());
    let screen = json!({
        "format": "screens/0", "id": "s", "name": "S", "width": 100, "height": 60,
        "children": [node]
    });
    write("screens/s.json", screen.to_string().as_bytes());
    let project = Project::open(dir.path()).unwrap();
    let fonts = SkiaRasterRenderer::for_project(dir.path());
    let (screen, diags) = resolve_view(&project, "s", &View::default(), &fonts).unwrap();
    assert!(diags.is_empty(), "{diags:?}");
    (dir, screen, fonts)
}

fn text(content: &str, width: Value, style: Value) -> Value {
    json!({ "id": "t", "type": "text", "x": 10, "y": 10, "width": width, "text": content,
        "style": { "fontFamily": "Screens Test", "fontSize": 10, "lineHeight": 1 },
        "spans": { "a": { "link": true, "style": style } } })
}

fn link(screen: &ResolvedScreen) -> Vec<Rect> {
    screen.children[0].text.as_ref().unwrap().spans[0]
        .rects
        .clone()
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { x, y, w, h }
}

#[test]
fn a_link_is_where_its_words_are() {
    let (_dir, screen, _) = shown(text("aa <a>bb</a> c", json!("hug"), json!({})));
    assert_eq!(link(&screen), [rect(40.0, 10.0, 20.0, 10.0)]);
    // Over two lines, one place on each.
    let (_dir, screen, _) = shown(text("aa <a>bb cc</a>", json!(50), json!({})));
    assert_eq!(
        link(&screen),
        [rect(40.0, 10.0, 20.0, 10.0), rect(10.0, 20.0, 20.0, 10.0)]
    );
    // An emoji is two units in Skia's count, and four bytes.
    let (_dir, screen, _) = shown(text("a\u{1F600}b <a>cc</a>", json!("hug"), json!({})));
    assert_eq!(link(&screen)[0].w, 20.0);
}

#[test]
fn a_typography_of_its_own_changes_the_size() {
    let mut node = text("aa <a>bb</a>", json!("hug"), json!({}));
    let (_dir, screen, _) = shown(node.clone());
    assert_eq!(screen.children[0].rect.w, 50.0);
    node["spans"]["a"]["style"] = json!({ "fontWeight": 700, "underline": true });
    let (_dir, screen, _) = shown(node);
    assert_eq!(screen.children[0].rect.h, 10.0);
}

#[test]
fn a_span_is_drawn_in_its_color_with_its_line() {
    let node = text(
        "aa <a>bb</a>",
        json!("hug"),
        json!({ "color": "#ff0000", "underline": true }),
    );
    let (dir, screen, fonts) = shown(node);
    let list = screens_core::display::display_list(&screen);
    let opts = RenderOptions {
        assets_root: dir.path().to_owned(),
        ..RenderOptions::default()
    };
    let png = fonts.png(&list, &opts).unwrap();
    let image = skia_safe::Image::from_encoded(skia_safe::Data::new_copy(&png)).unwrap();
    let scale = image.width() as f64 / 100.0;
    let pixels = image.peek_pixels();
    let image = pixels
        .is_none()
        .then(|| image.make_raster_image(None, None));
    let image = image.flatten().expect("a raster image");
    let pixels = image.peek_pixels().unwrap();
    let red = |x: f64, y: f64| {
        let c = pixels.get_color(((x * scale) as i32, (y * scale) as i32));
        i32::from(c.r()) - i32::from(c.g()) > 40
    };
    assert!(red(45.0, 14.0) && !red(15.0, 14.0));
    // Below the letters, between two of them, there is only the line.
    let line = |x: f64| (180..210).any(|y| red(x, f64::from(y) / 10.0));
    assert!(line(50.0) && !line(20.0));
}
