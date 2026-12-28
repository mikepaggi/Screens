//! Fonts that come with a project. The test fonts are made by
//! `fixtures/make_fonts.py`: every character is a box 1em wide, 0.75em in
//! italic, or 0.5em to 1em by weight in the variable one.

use screens_core::model::FontStyle;
use screens_core::project::Project;
use screens_core::resolve::{ResolvedText, TextMeasurer};
use screens_core::validate::validate_project_with;
use screens_render::SkiaRasterRenderer;
use std::path::Path;

const STATIC: &[u8] = include_bytes!("fixtures/ScreensTest.ttf");
const ITALIC: &[u8] = include_bytes!("fixtures/ScreensTest-Italic.ttf");
const VARIABLE: &[u8] = include_bytes!("fixtures/ScreensTestVariable.ttf");

fn text(family: &str, weight: f64) -> ResolvedText {
    ResolvedText {
        content: "abcd".into(),
        font_family: family.into(),
        font_size: 20.0,
        font_weight: weight,
        font_style: FontStyle::Normal,
        line_height: 1.0,
        color: screens_core::Color::BLACK,
        align: Default::default(),
        wrap: false,
        right_to_left: false,
        underline: false,
        spans: Vec::new(),
    }
}

fn width(r: &SkiaRasterRenderer, family: &str, weight: f64) -> f64 {
    r.measure(&text(family, weight), None).0
}

fn add(root: &Path, file: &str, bytes: &[u8]) {
    let path = root.join("assets").join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

#[test]
fn text_uses_the_projects_own_fonts() {
    let dir = tempfile::tempdir().unwrap();
    add(dir.path(), "fonts/ScreensTest.ttf", STATIC);
    let r = SkiaRasterRenderer::for_project(dir.path());
    assert_eq!(width(&r, "Screens Test", 400.0), 80.0);
    // Family names are not case sensitive.
    assert_eq!(width(&r, "screens test", 400.0), 80.0);
    assert!(r.has_font("Screens Test"));
    assert!(!SkiaRasterRenderer::new().has_font("Screens Test"));
}

#[test]
fn a_variable_font_is_set_to_the_texts_weight() {
    let dir = tempfile::tempdir().unwrap();
    add(dir.path(), "ScreensTestVariable.ttf", VARIABLE);
    let r = SkiaRasterRenderer::for_project(dir.path());
    assert_eq!(width(&r, "Screens Test Variable", 400.0), 40.0);
    assert_eq!(width(&r, "Screens Test Variable", 650.0), 60.0);
    assert_eq!(width(&r, "Screens Test Variable", 900.0), 80.0);
}

#[test]
fn italic_text_uses_the_italic_when_there_is_one() {
    let dir = tempfile::tempdir().unwrap();
    add(dir.path(), "ScreensTest.ttf", STATIC);
    let mut r = SkiaRasterRenderer::for_project(dir.path());
    let italic = ResolvedText {
        font_style: FontStyle::Italic,
        ..text("Screens Test", 400.0)
    };
    assert_eq!(r.measure(&italic, None).0, 80.0);
    assert!(!r.font_styles("Screens Test").unwrap().italic);
    add(dir.path(), "ScreensTest-Italic.ttf", ITALIC);
    r.refresh_fonts(dir.path());
    assert_eq!(r.measure(&italic, None).0, 60.0);
    assert_eq!(width(&r, "Screens Test", 400.0), 80.0);
    assert!(r.font_styles("Screens Test").unwrap().italic);
}

#[test]
fn a_familys_weights_are_listed() {
    let dir = tempfile::tempdir().unwrap();
    add(dir.path(), "ScreensTest.ttf", STATIC);
    add(dir.path(), "ScreensTestVariable.ttf", VARIABLE);
    let r = SkiaRasterRenderer::for_project(dir.path());
    let weights = |family: &str| Vec::from_iter(r.font_styles(family).unwrap().weights);
    assert_eq!(weights("screens test"), [400]);
    let variable = weights("Screens Test Variable");
    assert_eq!(variable, [400, 500, 600, 700, 800, 900]);
    assert_eq!(r.font_styles("No Such Font"), None);
    // The project's own fonts are not listed as installed ones.
    let installed = r.installed_families();
    assert!(!installed.iter().any(|f| f.starts_with("Screens Test")));
    assert!(!installed.iter().any(|f| f.starts_with('.')));
}

/// `system-ui` is no family of its own, so Skia would draw it as it does a font
/// that is not there.
#[cfg(target_os = "macos")]
#[test]
fn system_ui_is_the_macs_own_font() {
    let r = SkiaRasterRenderer::new();
    for weight in [400.0, 700.0] {
        let system = width(&r, "system-ui", weight);
        assert_eq!(system, width(&r, ".AppleSystemUIFont", weight));
        assert_eq!(system, width(&r, "System-UI", weight));
        assert_ne!(system, width(&r, "Screens Test", weight));
    }
    assert!(r.has_font("system-ui"));
    let styles = r.font_styles("system-ui").unwrap();
    assert!(styles.weights.contains(&400) && styles.weights.contains(&700));
}

/// The same for Windows: Segoe UI Variable Text is the system's own font there.
/// On Windows 10 and earlier it is not installed, and then both widths come from
/// whatever Skia falls back to, which the first two asserts still hold for.
#[cfg(target_os = "windows")]
#[test]
fn system_ui_is_the_windows_own_font() {
    let r = SkiaRasterRenderer::new();
    for weight in [400.0, 700.0] {
        let system = width(&r, "system-ui", weight);
        assert_eq!(system, width(&r, "Segoe UI Variable Text", weight));
        assert_eq!(system, width(&r, "System-UI", weight));
    }
    assert!(r.has_font("system-ui"));
    let styles = r.font_styles("system-ui").unwrap();
    assert!(styles.weights.contains(&400) && styles.weights.contains(&700));
}

#[test]
fn text_uses_the_librarys_fonts() {
    let dir = tempfile::tempdir().unwrap();
    let (app, system) = (dir.path().join("app"), dir.path().join("system"));
    add(&system, "ScreensTest.ttf", STATIC);
    std::fs::create_dir(&app).unwrap();
    let mut r = SkiaRasterRenderer::for_project(&app);
    assert!(!r.has_font("Screens Test"));
    let manifest =
        r#"{ "format": "screens/0", "name": "A", "libraries": [{ "path": "../system" }] }"#;
    std::fs::write(app.join("screens.json"), manifest).unwrap();
    assert!(r.fonts_changed(&app, Some(&app.join("../system"))));
    assert!(r.refresh_fonts(&app));
    assert!(r.has_font("Screens Test"));
    assert!(!r.fonts_changed(&app, Some(&app.join("../system"))));
}

#[test]
fn fonts_are_read_again_when_their_files_change() {
    let dir = tempfile::tempdir().unwrap();
    let mut r = SkiaRasterRenderer::for_project(dir.path());
    assert!(!r.refresh_fonts(dir.path()));
    assert!(!r.has_font("Screens Test"));
    add(dir.path(), "ScreensTest.ttf", STATIC);
    assert!(r.refresh_fonts(dir.path()));
    assert!(r.has_font("Screens Test"));
    assert!(!r.refresh_fonts(dir.path()));
    std::fs::remove_file(dir.path().join("assets/ScreensTest.ttf")).unwrap();
    assert!(r.refresh_fonts(dir.path()));
    assert!(!r.has_font("Screens Test"));
}

#[test]
fn files_that_are_not_fonts_are_ignored() {
    let dir = tempfile::tempdir().unwrap();
    add(dir.path(), "broken.ttf", b"not a font");
    add(dir.path(), "broken.ttc", b"ttcf\0\x01\0\0\xff\xff\xff\xff");
    let r = SkiaRasterRenderer::for_project(dir.path());
    assert_eq!(r.project_fonts().count(), 0);
}

#[test]
fn validation_warns_once_about_a_missing_font() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let write = |path: &str, json: &str| {
        std::fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
        std::fs::write(root.join(path), json).unwrap();
    };
    write(
        "screens.json",
        r#"{ "format": "screens/0", "name": "Fonts" }"#,
    );
    write(
        "screens/home.json",
        r#"{ "format": "screens/0", "id": "home", "name": "Home", "width": 390, "height": 844, "children": [
            { "id": "a", "type": "text", "text": "One", "style": { "fontFamily": "Screens Test" } },
            { "id": "b", "type": "text", "text": "Two", "style": { "fontFamily": "Screens Test" } },
            { "id": "c", "type": "text", "text": "Any", "style": { "fontFamily": "sans-serif" } }
        ] }"#,
    );
    let missing = || {
        let project = Project::open(root).unwrap();
        let fonts = SkiaRasterRenderer::for_project(root);
        let mut found = validate_project_with(&project, &fonts);
        found.retain(|d| d.code == "font-missing");
        found
    };
    let found = missing();
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].message.contains("`Screens Test`"));
    assert_eq!(found[0].severity, screens_core::model::Severity::Warning);
    add(root, "ScreensTest.ttf", STATIC);
    assert!(missing().is_empty());
}
