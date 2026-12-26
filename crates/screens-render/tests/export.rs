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

#[test]
fn larger_text_adds_images_and_does_not_multiply() {
    let dir = tempfile::tempdir().unwrap();
    // A mode called what the larger text is gets its collection in front.
    let modes =
        json!({ "theme": { "contexts": { "light": [], "text-200": [] }, "default": "light" } });
    let p = translated(dir.path(), modes);
    let report = run(
        &p,
        ExportOptions {
            all_locales: true,
            // The first is what every image has, and 2 is there twice.
            add_text_scales: vec![1.0, 2.0, 2.001, 1.5],
            ..all_modes()
        },
    );
    assert_eq!(
        files(&report),
        [
            "home.png",
            "home.theme-text-200.png",
            "home.ar.png",
            "home.de.png",
            "home.text-200.png",
            "home.text-150.png",
        ]
    );
    let scales: Vec<_> = report.images.iter().map(|i| i.text_scale).collect();
    assert_eq!(scales, [1.0, 1.0, 1.0, 1.0, 2.0, 1.5].map(Some));
    let bytes = |f: &str| std::fs::read(p.root.join("out").join(f)).unwrap();
    assert_ne!(bytes("home.png"), bytes("home.text-200.png"));
    // Every image is the size of the screen.
    assert!(report.images.iter().all(|i| i.width == 200.0));
    let plain = run(&p, ExportOptions::default());
    assert!(plain.images[0].text_scale.is_none());
}

#[test]
fn one_text_scale_for_every_image() {
    let dir = tempfile::tempdir().unwrap();
    let theme = json!({ "theme": { "contexts": { "light": [], "dark": [] }, "default": "light" } });
    let p = translated(dir.path(), theme);
    let report = run(
        &p,
        ExportOptions {
            locale: Some("de".into()),
            text_scale: Some(2.0),
            add_text_scales: vec![1.0],
            ..all_modes()
        },
    );
    assert_eq!(
        files(&report),
        [
            "home.de.text-200.png",
            "home.de.dark.text-200.png",
            "home.de.png"
        ]
    );

    let mut renderer = SkiaRasterRenderer::for_project(&p.root);
    let dir = p.root.join("bad");
    for (all, add) in [(Some(9.0), vec![]), (None, vec![2.0, 0.0])] {
        let opts = ExportOptions {
            dir: dir.clone(),
            text_scale: all,
            add_text_scales: add,
            ..Default::default()
        };
        assert!(export(&p, &mut renderer, &opts).is_err());
    }
    assert!(!dir.exists(), "a bad text scale writes nothing");
}

#[test]
fn text_that_no_longer_fits_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    // "Hello" at 200% fits a screen 200 wide.
    let p = project(dir.path(), json!({}), json!({}));
    let report = run(
        &p,
        ExportOptions {
            add_text_scales: vec![2.0],
            a11y: true,
            ..Default::default()
        },
    );
    let found = |i: usize| -> Vec<&str> {
        let found = report.images[i].diagnostics.iter();
        found.map(|d| d.code.as_str()).collect()
    };
    let before = found(0);
    assert!(!before.iter().any(|c| c.starts_with("text-")), "{before:?}");
    assert_eq!(found(1), before);
    let notes = |f: &str| std::fs::read_to_string(p.root.join("out").join(f)).unwrap();
    assert!(!notes("home.a11y.md").contains("does not fit"));
    let large = notes("home.text-200.a11y.md");
    assert!(large.contains("# Home, text at 200%: "), "{large}");
    assert!(
        large.contains("## Text that does not fit at 200%\n\nAll text fits."),
        "{large}"
    );

    // On one 60 wide it only fits as designed.
    let home = p.root.join("screens/home.json");
    let text = std::fs::read_to_string(&home).unwrap();
    std::fs::write(&home, text.replace("\"width\":200", "\"width\":60")).unwrap();
    let p = Project::open(&p.root).unwrap();
    let report = run(
        &p,
        ExportOptions {
            add_text_scales: vec![2.0],
            a11y: true,
            ..Default::default()
        },
    );
    let codes = |i: usize| -> Vec<&str> {
        let found = report.images[i].diagnostics.iter();
        let codes = found.map(|d| d.code.as_str());
        codes.filter(|c| c.starts_with("text-")).collect()
    };
    assert!(codes(0).is_empty());
    assert_eq!(codes(1), ["text-clipped"]);
    let notes = std::fs::read_to_string(p.root.join("out/home.text-200.a11y.md")).unwrap();
    assert!(notes.contains("- warning[text-clipped]"), "{notes}");
}

#[test]
fn states_are_exported_with_every_layout() {
    let dir = tempfile::tempdir().unwrap();
    let theme = json!({ "theme": { "contexts": { "light": [], "dark": [] }, "default": "light" } });
    let p = project(dir.path(), theme, json!({}));
    let path = p.root.join("screens/home.json");
    let mut doc: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let look = json!({ "title": { "text": "Oops" } });
    doc["breakpoints"] = json!({ "md": {} });
    doc["states"] = json!({
        "a/b": { "when": "x", "announce": "Hi", "overrides": look },
        "A-B": { "when": "x", "focus": "title", "overrides": look },
        "offline": { "when": "No connection." }
    });
    std::fs::write(&path, doc.to_string()).unwrap();
    let p = Project::open(&p.root).unwrap();

    let report = run(
        &p,
        ExportOptions {
            all_states: true,
            a11y: true,
            ..Default::default()
        },
    );
    let names = [
        "home",
        "home+A-B",
        "home+a-b-2",
        "home@md",
        "home@md+A-B",
        "home@md+a-b-2",
    ];
    assert_eq!(files(&report), names.map(|n| format!("{n}.png")));
    assert_eq!(report.images[0].state, None);
    assert_eq!(report.images[2].state.as_deref(), Some("a/b"));
    let notes = std::fs::read_to_string(p.root.join("out/home+a-b-2.a11y.md")).unwrap();
    assert!(notes.contains("Announces \"Hi\". Focus stays"), "{notes}");
    let notes = std::fs::read_to_string(p.root.join("out/home.a11y.md")).unwrap();
    assert!(!notes.contains("When the state appears"));

    let one = |state: &str, screens: &[&str]| {
        let opts = ExportOptions {
            dir: p.root.join("one"),
            state: Some(state.into()),
            screens: screens.iter().map(|s| s.to_string()).collect(),
            breakpoints: false,
            ..Default::default()
        };
        export(&p, &mut SkiaRasterRenderer::for_project(&p.root), &opts)
    };
    assert_eq!(files(&one("a/b", &[]).unwrap()), ["home+a-b.png"]);
    assert_eq!(files(&one("default", &[]).unwrap()), ["home.png"]);
    let none = one("offline", &[]).unwrap_err().to_string();
    assert!(none.contains("no screen has a design"), "{none}");
    let named = one("offline", &["home"]).unwrap_err().to_string();
    assert!(named.contains("no design yet"), "{named}");
}
