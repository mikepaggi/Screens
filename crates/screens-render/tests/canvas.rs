//! The canvas's cache draws what a fresh drawing would, lays out only what
//! changed, and leaves out what is out of view.

use screens_core::model::Modes;
use screens_core::project::Project;
use screens_core::resolve::{resolve_screen_at, resolve_screen_locale};
use screens_core::{Color, display::display_list};
use screens_render::canvas::{Frame, ScreenCache, ViewTransform, paint};
use screens_render::{RenderOptions, Renderer, SkiaRasterRenderer};
use serde_json::{Value, json};
use skia_safe::{EncodedImageFormat, surfaces};
use std::path::Path;

fn write(root: &Path, file: &str, doc: &Value) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, doc.to_string()).unwrap();
}

fn screen(id: &str, children: Value) -> Value {
    json!({ "format": "screens/0", "id": id, "name": id, "width": 100, "height": 100,
            "fill": "#ffffff", "children": children })
}

fn dot(fill: &str) -> Value {
    json!({ "format": "screens/0", "id": "dot", "name": "Dot",
            "root": { "id": "root", "type": "rect", "width": 20, "height": 20, "fill": fill } })
}

fn color(value: &str) -> Value {
    json!({ "ink": { "$type": "color", "$value": value } })
}

/// Screens a, b (which uses a component and a token) and c.
fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "screens.json",
        &json!({ "format": "screens/0", "name": "P" }),
    );
    write(root, "tokens/base.tokens.json", &color("#112233"));
    write(root, "components/dot.json", &dot("#ff0000"));
    write(root, "screens/a.json", &screen("a", json!([])));
    let children = json!([
        { "id": "one", "type": "instance", "component": "dot", "x": 10, "y": 10 },
        { "id": "two", "type": "rect", "x": 50, "y": 50, "width": 30, "height": 30, "fill": "{ink}" }
    ]);
    write(root, "screens/b.json", &screen("b", children));
    write(root, "screens/c.json", &screen("c", json!([])));
    dir
}

fn frames(
    cache: &mut ScreenCache,
    dir: &Path,
    version: u64,
    fonts: &SkiaRasterRenderer,
) -> Vec<Frame> {
    let project = Project::open(dir).unwrap();
    let mut drawing = cache.begin(&project, version, fonts, &Modes::new(), None, false);
    drawing.all_screens().unwrap()
}

const NEAR: ViewTransform = ViewTransform {
    offset_x: 0.0,
    offset_y: 0.0,
    zoom: 1.0,
    pixel_scale: 1.0,
};

fn drawn(frames: &[Frame], fonts: &SkiaRasterRenderer, view: ViewTransform) -> (usize, Vec<u8>) {
    let mut surface = surfaces::raster_n32_premul((100, 100)).unwrap();
    let count = paint(
        surface.canvas(),
        (100, 100),
        fonts,
        frames,
        view,
        Color::BLACK,
        None,
    )
    .screens;
    let png = surface
        .image_snapshot()
        .encode(None, EncodedImageFormat::PNG, None);
    (count, png.unwrap().as_bytes().to_vec())
}

#[test]
fn only_what_changed_is_laid_out_again() {
    let dir = project();
    let root = dir.path();
    let fonts = SkiaRasterRenderer::for_project(root);
    let mut cache = ScreenCache::default();
    frames(&mut cache, root, 1, &fonts);
    assert_eq!(cache.laid_out(), 3);
    frames(&mut cache, root, 1, &fonts);
    frames(&mut cache, root, 2, &fonts);
    assert_eq!(cache.laid_out(), 3, "nothing changed");

    write(
        root,
        "screens/a.json",
        &screen(
            "a",
            json!([{ "id": "r", "type": "rect", "width": 5, "height": 5, "fill": "#000000" }]),
        ),
    );
    frames(&mut cache, root, 3, &fonts);
    assert_eq!(cache.laid_out(), 4, "one screen did");

    write(root, "components/dot.json", &dot("#00ff00"));
    frames(&mut cache, root, 4, &fonts);
    assert_eq!(cache.laid_out(), 7, "any screen can use a component");

    write(root, "tokens/base.tokens.json", &color("#445566"));
    frames(&mut cache, root, 5, &fonts);
    assert_eq!(cache.laid_out(), 10, "or a token");

    // Moving screens around lays nothing out.
    let order = json!({ "format": "screens/0", "name": "P", "screens": ["c", "a"] });
    write(root, "screens.json", &order);
    frames(&mut cache, root, 6, &fonts);
    assert_eq!(cache.laid_out(), 10);

    let other_fonts = SkiaRasterRenderer::for_project(root);
    frames(&mut cache, root, 6, &other_fonts);
    assert_eq!(cache.laid_out(), 13, "text can be another size");
}

#[test]
fn the_cache_draws_what_a_fresh_drawing_does() {
    let dir = project();
    let root = dir.path();
    let fonts = SkiaRasterRenderer::for_project(root);
    let mut cache = ScreenCache::default();
    frames(&mut cache, root, 1, &fonts);
    write(root, "components/dot.json", &dot("#00ff00"));
    write(root, "tokens/base.tokens.json", &color("#445566"));
    let after = frames(&mut cache, root, 2, &fonts);
    // b is the second in the row, 220 points in.
    let at_b = ViewTransform {
        offset_x: -220.0,
        ..NEAR
    };
    let (_, canvas) = drawn(&after, &fonts, at_b);

    let project = Project::open(root).unwrap();
    let (b, _) = resolve_screen_at(&project, "b", None, &fonts).unwrap();
    let opts = RenderOptions {
        scale: 1.0,
        assets_root: root.to_path_buf(),
    };
    let fresh = fonts.png(&display_list(&b), &opts).unwrap();
    let pixels = |png: &[u8]| {
        let image = skia_safe::Image::from_encoded(skia_safe::Data::new_copy(png)).unwrap();
        let mut surface = surfaces::raster_n32_premul((100, 100)).unwrap();
        surface.canvas().draw_image(&image, (0, 0), None);
        surface.peek_pixels().unwrap().bytes().unwrap().to_vec()
    };
    assert!(pixels(&canvas) == pixels(&fresh));
}

#[test]
fn an_image_file_that_changed_is_read_again() {
    let dir = project();
    let root = dir.path();
    let square = |size: i32| {
        let mut surface = surfaces::raster_n32_premul((size, size)).unwrap();
        let image = surface.image_snapshot();
        image
            .encode(None, EncodedImageFormat::PNG, None)
            .unwrap()
            .as_bytes()
            .to_vec()
    };
    std::fs::create_dir_all(root.join("assets")).unwrap();
    std::fs::write(root.join("assets/p.png"), square(1)).unwrap();
    let photo =
        json!([{ "id": "p", "type": "image", "src": "assets/p.png", "width": 50, "height": 50 }]);
    write(root, "screens/a.json", &screen("a", photo));
    let fonts = SkiaRasterRenderer::for_project(root);
    let mut cache = ScreenCache::default();
    frames(&mut cache, root, 1, &fonts);
    std::fs::write(root.join("assets/p.png"), square(64)).unwrap();
    frames(&mut cache, root, 1, &fonts);
    assert_eq!(cache.laid_out(), 4);
}

/// Logos and photos are usually larger than their layer. Taking one pixel of
/// several leaves edges jagged.
#[test]
fn an_image_drawn_smaller_is_smooth() {
    let dir = project();
    let root = dir.path();
    let mut surface = surfaces::raster_n32_premul((64, 64)).unwrap();
    surface.canvas().clear(skia_safe::Color::WHITE);
    let black = skia_safe::Paint::default();
    for x in (0..64).step_by(2) {
        let line = skia_safe::Rect::from_xywh(x as f32, 0.0, 1.0, 64.0);
        surface.canvas().draw_rect(line, &black);
    }
    let png = surface
        .image_snapshot()
        .encode(None, EncodedImageFormat::PNG, None)
        .unwrap();
    std::fs::create_dir_all(root.join("assets")).unwrap();
    std::fs::write(root.join("assets/p.png"), png.as_bytes()).unwrap();
    let image = json!([{ "id": "p", "type": "image", "src": "assets/p.png", "x": 0, "y": 0, "width": 16, "height": 16 }]);
    write(root, "screens/a.json", &screen("a", image));
    let project = Project::open(root).unwrap();
    let mut renderer = SkiaRasterRenderer::for_project(root);
    let (resolved, _) = resolve_screen_at(&project, "a", None, &renderer).unwrap();
    let options = RenderOptions {
        scale: 1.0,
        assets_root: root.to_path_buf(),
    };
    let png = renderer
        .render_png(&display_list(&resolved), &options)
        .unwrap();
    let drawn = skia_safe::Image::from_encoded(skia_safe::Data::new_copy(&png)).unwrap();
    let mut surface = surfaces::raster_n32_premul((16, 16)).unwrap();
    surface.canvas().draw_image(&drawn, (0, 0), None);
    let bytes = surface.peek_pixels().unwrap().bytes().unwrap().to_vec();
    // Black and white lines too thin to see are gray.
    let middle = bytes[(8 * 16 + 8) * 4];
    assert!((90..=165).contains(&middle), "{middle}");
}

#[test]
fn a_mirrored_image_is_turned_around_right_to_left() {
    let dir = project();
    let root = dir.path();
    // Black on the left, white on the right.
    let mut surface = surfaces::raster_n32_premul((20, 20)).unwrap();
    surface.canvas().clear(skia_safe::Color::WHITE);
    let left = skia_safe::Rect::from_xywh(0.0, 0.0, 10.0, 20.0);
    surface
        .canvas()
        .draw_rect(left, &skia_safe::Paint::default());
    let png = surface
        .image_snapshot()
        .encode(None, EncodedImageFormat::PNG, None)
        .unwrap();
    std::fs::create_dir_all(root.join("assets")).unwrap();
    std::fs::write(root.join("assets/p.png"), png.as_bytes()).unwrap();
    let image = json!([{ "id": "p", "type": "image", "mirror": true, "src": "assets/p.png", "x": 10, "y": 0, "width": 20, "height": 20 }]);
    write(root, "screens/a.json", &screen("a", image));
    let project = Project::open(root).unwrap();
    let mut renderer = SkiaRasterRenderer::for_project(root);
    let options = RenderOptions {
        scale: 1.0,
        assets_root: root.to_path_buf(),
    };
    for (locale, expected) in [(None, [0, 255]), (Some("ar-XB"), [255, 0])] {
        let modes = Default::default();
        let (resolved, _) =
            resolve_screen_locale(&project, "a", None, &modes, locale, &renderer).unwrap();
        let png = renderer
            .render_png(&display_list(&resolved), &options)
            .unwrap();
        let drawn = skia_safe::Image::from_encoded(skia_safe::Data::new_copy(&png)).unwrap();
        let mut surface = surfaces::raster_n32_premul((40, 20)).unwrap();
        surface.canvas().draw_image(&drawn, (0, 0), None);
        let bytes = surface.peek_pixels().unwrap().bytes().unwrap().to_vec();
        let at = |x: usize| bytes[(10 * 40 + x) * 4];
        assert_eq!([at(14), at(26)], expected, "{locale:?}");
    }
}

#[test]
fn screens_out_of_view_are_left_out() {
    let dir = project();
    let root = dir.path();
    // A path from c that reaches far to its left, over b and a.
    let line = json!([{ "id": "line", "type": "path", "x": -400, "y": 0, "width": 450, "height": 10,
        "d": "M 0 0 L 450 0 L 450 10 L 0 10 Z", "fill": "#ff0000" }]);
    let fonts = SkiaRasterRenderer::for_project(root);
    let mut cache = ScreenCache::default();
    let plain = frames(&mut cache, root, 1, &fonts);
    assert_eq!(drawn(&plain, &fonts, NEAR).0, 1);
    let far = ViewTransform {
        offset_x: 5000.0,
        ..NEAR
    };
    assert_eq!(drawn(&plain, &fonts, far).0, 0);
    let all = ViewTransform { zoom: 0.1, ..NEAR };
    assert_eq!(drawn(&plain, &fonts, all).0, 3);

    write(root, "screens/c.json", &screen("c", line));
    let reaching = frames(&mut cache, root, 2, &fonts);
    assert_eq!(drawn(&reaching, &fonts, NEAR).0, 2, "c's path is in view");
}
