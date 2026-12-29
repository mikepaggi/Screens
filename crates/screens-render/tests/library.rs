//! Pictures from a shared library and from the project that uses it.

use screens_core::project::Project;
use screens_core::{display::display_list, resolve::resolve_screen_at};
use screens_render::{RenderOptions, Renderer, SkiaRasterRenderer};
use skia_safe::{Data, EncodedImageFormat, Image, surfaces};
use std::path::Path;

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let to = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy(&entry.path(), &to);
        } else {
            std::fs::copy(entry.path(), to).unwrap();
        }
    }
}

fn png(color: skia_safe::Color) -> Vec<u8> {
    let mut surface = surfaces::raster_n32_premul((24, 24)).unwrap();
    surface.canvas().clear(color);
    let image = surface.image_snapshot();
    let data = image.encode(None, EncodedImageFormat::PNG, None).unwrap();
    data.as_bytes().to_vec()
}

/// The color drawn in the middle of each picture on the screen, by layer.
fn pictures(root: &Path, screen: &str) -> Vec<(String, String)> {
    let project = Project::open(root).unwrap();
    let mut renderer = SkiaRasterRenderer::for_project(root);
    let (resolved, _) = resolve_screen_at(&project, screen, None, &renderer).unwrap();
    let options = RenderOptions {
        scale: 1.0,
        assets_root: root.to_path_buf(),
    };
    let drawn = renderer
        .render_png(&display_list(&resolved), &options)
        .unwrap();
    let image = Image::from_encoded(Data::new_copy(&drawn)).unwrap();
    let mut surface = surfaces::raster_n32_premul(image.dimensions()).unwrap();
    surface.canvas().draw_image(&image, (0, 0), None);
    let pixels = surface.peek_pixels().unwrap();
    let nodes = resolved.walk();
    let images = nodes.iter().filter(|(n, _)| n.src.is_some());
    images
        .map(|(n, _)| {
            let middle = (n.rect.x + n.rect.w / 2.0, n.rect.y + n.rect.h / 2.0);
            let c = pixels.get_color((middle.0 as i32, middle.1 as i32));
            let hex = format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b());
            (n.id.clone(), hex)
        })
        .collect()
}

/// The Card sample with a PNG in place of its mark, as SVG images aren't drawn.
#[test]
fn a_new_library_picture_is_drawn_except_where_the_project_has_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    // The projects name their library by this path.
    let library = dir.path().join("systems/examples/cards");
    copy(&repo.join("systems/examples/cards"), &library);
    let examples = dir.path().join("examples/shared-library");
    copy(&repo.join("examples/shared-library"), &examples);
    for file in ["components/card.json", "components/icon.json"] {
        let text = std::fs::read_to_string(library.join(file)).unwrap();
        std::fs::write(library.join(file), text.replace("mark.svg", "mark.png")).unwrap();
    }

    let own = "#ffaa00";
    for (color, shared) in [
        (skia_safe::Color::RED, "#ff0000"),
        (skia_safe::Color::GREEN, "#00ff00"),
    ] {
        std::fs::write(library.join("assets/mark.png"), png(color)).unwrap();
        let drawn = |name: &str| pictures(&examples.join(format!("{name}.screens")), name);
        let expected = |rows: &[(&str, &str)]| -> Vec<(String, String)> {
            let rows = rows.iter();
            rows.map(|(id, c)| (id.to_string(), c.to_string()))
                .collect()
        };
        assert_eq!(
            drawn("orders"),
            expected(&[("summary/badge", shared), ("selected/badge", shared)])
        );
        assert_eq!(
            drawn("shop"),
            expected(&[
                ("featured/badge", own),
                ("product/card/badge", own),
                ("plain/badge", shared)
            ])
        );
    }
}
