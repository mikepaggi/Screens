//! Exporting screens in token modes: which images there are, what they are
//! called, and that accessibility issues are those of the mode shown.

use screens_core::project::Project;
use screens_render::SkiaRasterRenderer;
use screens_render::export::{ExportOptions, ExportReport, export};
use serde_json::{Value, json};
use std::path::Path;

/// A project with one screen, `home`: ink on a page, which `contrast` and
/// others change.
fn project(root: &Path, modifiers: Value, screen_modes: Value) -> Project {
    let write = |path: &str, doc: Value| {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, doc.to_string()).unwrap();
    };
    write(
        "screens.json",
        json!({ "format": "screens/0", "name": "Test", "tokens": ["tokens/test.resolver.json"] }),
    );
    let mut order = vec![json!({ "$ref": "#/sets/base" })];
    for name in modifiers.as_object().unwrap().keys() {
        order.push(json!({ "$ref": format!("#/modifiers/{name}") }));
    }
    write(
        "tokens/test.resolver.json",
        json!({
            "version": "2025.10",
            "sets": { "base": { "sources": [color("ink", "#000000"), color("page", "#ffffff")] } },
            "modifiers": modifiers,
            "resolutionOrder": order
        }),
    );
    write(
        "screens/home.json",
        json!({
            "format": "screens/0", "id": "home", "name": "Home", "width": 200, "height": 100,
            "fill": "{color.page}", "modes": screen_modes,
            "children": [{
                "id": "title", "type": "text", "x": 10, "y": 10, "text": "Hello",
                "a11y": { "role": "heading", "level": 1 },
                "style": { "color": "{color.ink}", "fontSize": 16 }
            }]
        }),
    );
    Project::open(root).unwrap()
}

fn color(name: &str, value: &str) -> Value {
    json!({ "color": { "$type": "color", name: { "$value": value } } })
}

fn run(project: &Project, opts: ExportOptions) -> ExportReport {
    let opts = ExportOptions {
        dir: project.root.join("out"),
        scale: 1.0,
        ..opts
    };
    let mut renderer = SkiaRasterRenderer::for_project(&project.root);
    export(project, &mut renderer, &opts).unwrap()
}

fn all_modes() -> ExportOptions {
    ExportOptions {
        all_modes: true,
        ..Default::default()
    }
}

fn files(report: &ExportReport) -> Vec<&str> {
    report.images.iter().map(|i| i.image.as_str()).collect()
}

#[test]
fn issues_are_those_of_the_mode_shown() {
    let dir = tempfile::tempdir().unwrap();
    let theme = json!({ "theme": {
        "contexts": { "light": [], "dark": [color("page", "#111111")] }, "default": "light"
    } });
    let p = project(dir.path(), theme, json!({}));
    let report = run(
        &p,
        ExportOptions {
            a11y: true,
            ..all_modes()
        },
    );
    assert_eq!(files(&report), ["home.png", "home.dark.png"]);
    let codes = |i: usize| -> Vec<&str> {
        let a11y = report.images[i].a11y.as_ref().unwrap();
        a11y.issues.iter().map(|d| d.code.as_ref()).collect()
    };
    assert!(codes(0).is_empty(), "{:?}", codes(0));
    assert_eq!(codes(1), ["a11y-contrast"]);
    let notes = std::fs::read_to_string(p.root.join("out/home.dark.a11y.md")).unwrap();
    assert!(notes.contains("a11y-contrast"), "{notes}");
}

#[test]
fn a_mode_the_screen_sets_is_in_its_first_image() {
    let dir = tempfile::tempdir().unwrap();
    let theme = json!({ "theme": {
        "contexts": { "light": [], "dark": [color("ink", "#ffffff"), color("page", "#000000")] },
        "default": "light"
    } });
    let p = project(dir.path(), theme, json!({ "theme": "dark" }));
    let report = run(&p, all_modes());
    assert_eq!(files(&report), ["home.png", "home.light.png"]);
    assert_eq!(report.images[0].modes["theme"], "dark");
    assert_eq!(report.images[1].modes["theme"], "light");
}

#[test]
fn file_names_do_not_collide() {
    let dir = tempfile::tempdir().unwrap();
    let modes = |names: [&str; 3]| {
        let contexts: serde_json::Map<String, Value> =
            names.iter().map(|n| (n.to_string(), json!([]))).collect();
        json!({ "contexts": contexts, "default": names[0] })
    };
    let modifiers = json!({
        "contrast": modes(["normal", "high", "a11y"]),
        "motion": modes(["full", "High", "../1.5x"]),
        "other": modes(["none", "contrast-high", "low"]),
    });
    let p = project(dir.path(), modifiers, json!({}));
    let report = run(
        &p,
        ExportOptions {
            a11y: true,
            ..all_modes()
        },
    );
    let mut names = files(&report);
    names.sort();
    assert_eq!(
        names,
        [
            "home.---1-5x.png",
            "home.contrast-a11y.png",
            "home.contrast-high-2.png",
            "home.contrast-high.png",
            "home.low.png",
            "home.motion-High.png",
            "home.png",
        ]
    );
    // Seven images with a copy and notes each, and the index.
    let written = std::fs::read_dir(p.root.join("out")).unwrap().count();
    assert_eq!(written, 7 * 3 + 1);
}

#[test]
fn no_collections_means_one_image() {
    let dir = tempfile::tempdir().unwrap();
    let p = project(dir.path(), json!({}), json!({}));
    let report = run(&p, all_modes());
    assert_eq!(files(&report), ["home.png"]);
}

/// `project`, with its title in English, German and Arabic.
fn translated(root: &Path, modifiers: Value) -> Project {
    project(root, modifiers, json!({}));
    let home = root.join("screens/home.json");
    let text = std::fs::read_to_string(&home).unwrap();
    std::fs::write(&home, text.replace("Hello", "{strings.hi}")).unwrap();
    std::fs::create_dir(root.join("strings")).unwrap();
    for (locale, hi) in [("en", "Hello"), ("de", "Guten Tag"), ("ar", "مرحبا")] {
        let file = root.join(format!("strings/{locale}.arb"));
        std::fs::write(file, json!({ "hi": hi }).to_string()).unwrap();
    }
    Project::open(root).unwrap()
}

#[test]
fn every_language_adds_one_image_and_does_not_multiply_with_modes() {
    let dir = tempfile::tempdir().unwrap();
    // A mode with a language's name gets its collection in front.
    let modes = json!({ "theme": { "contexts": { "light": [], "dark": [], "DE": [] }, "default": "light" } });
    let p = translated(dir.path(), modes);
    let opts = ExportOptions {
        all_locales: true,
        a11y: true,
        ..all_modes()
    };
    let report = run(&p, opts);
    assert_eq!(
        files(&report),
        [
            "home.png",
            "home.dark.png",
            "home.theme-DE.png",
            "home.ar.png",
            "home.de.png"
        ]
    );
    let locales: Vec<_> = report.images.iter().map(|i| i.locale.as_deref()).collect();
    assert_eq!(
        locales,
        [Some("en"), Some("en"), Some("en"), Some("ar"), Some("de")]
    );
    let bytes = |f: &str| std::fs::read(p.root.join("out").join(f)).unwrap();
    assert_ne!(bytes("home.png"), bytes("home.de.png"));
    let notes = String::from_utf8(bytes("home.de.a11y.md")).unwrap();
    assert!(notes.contains("# Home, in de: "), "{notes}");
    assert!(
        notes.contains("| 1 | heading (level 1) | Guten Tag | de |  | `title` |"),
        "{notes}"
    );
}

#[test]
fn one_language_for_every_image() {
    let dir = tempfile::tempdir().unwrap();
    let p = translated(
        dir.path(),
        json!({ "theme": { "contexts": { "light": [], "dark": [] }, "default": "light" } }),
    );
    let german = |all_locales| ExportOptions {
        locale: Some("DE".into()),
        all_locales,
        ..all_modes()
    };
    let report = run(&p, german(false));
    assert_eq!(files(&report), ["home.de.png", "home.de.dark.png"]);
    let plain = run(&p, ExportOptions::default());
    assert!(plain.images[0].locale.is_none());

    let mut renderer = SkiaRasterRenderer::for_project(&p.root);
    let dir = p.root.join("bad");
    let unknown = ExportOptions {
        locale: Some("fr".into()),
        ..Default::default()
    };
    for opts in [german(true), unknown] {
        let opts = ExportOptions {
            dir: dir.clone(),
            ..opts
        };
        assert!(export(&p, &mut renderer, &opts).is_err());
    }
    assert!(!dir.exists(), "a bad language writes nothing");
}
