//! Screens that are the same view on different platforms.

use screens_core::edit;
use screens_core::model::{Area, Severity};
use screens_core::resolve::EstimateMeasurer;
use screens_core::validate::{check_promotion, validate_screen};
use screens_core::views::{OtherPlatform, Version};
use screens_core::{Diagnostic, Project};
use serde_json::{Value, json};
use std::path::Path;

const CODES: [&str; 4] = ["view", "view-duplicate", "platform-mode", "bad-id"];

fn write(root: &Path, path: &str, doc: &Value) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, doc.to_string()).unwrap();
}

fn screen(id: &str, extra: Value) -> Value {
    let mut doc = json!({ "format": "screens/0", "id": id, "name": id, "width": 400, "height": 300, "children": [] });
    let fields = doc.as_object_mut().unwrap();
    fields.extend(extra.as_object().unwrap().clone());
    doc
}

fn version(view: &str, platform: &str) -> Value {
    json!({ "view": view, "platform": platform })
}

/// A project with these files, and a `platform` collection when asked for,
/// whose default is `macos`.
fn project(files: &[(&str, Value)], collection: bool) -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "screens.json",
        &json!({ "format": "screens/0", "name": "P" }),
    );
    if collection {
        let resolver = json!({
            "version": "2025.10",
            "sets": { "base": { "sources": [] } },
            "modifiers": { "platform": { "contexts": { "macos": [], "ipados": [] }, "default": "macos" } },
            "resolutionOrder": [{ "$ref": "#/sets/base" }, { "$ref": "#/modifiers/platform" }]
        });
        write(root, "tokens/p.resolver.json", &resolver);
    }
    for (path, doc) in files {
        write(root, path, doc);
    }
    let project = Project::open(root).unwrap();
    (dir, project)
}

/// Mac and iPad versions of `main`, with an idea for the iPad one.
fn linked() -> (tempfile::TempDir, Project) {
    project(
        &[
            ("screens/mac.json", screen("mac", version("main", "macos"))),
            ("screens/pad.json", screen("pad", version("main", "ipados"))),
            ("screens/alone.json", screen("alone", json!({}))),
            (
                "explorations/pad-b.json",
                screen("pad-b", json!({ "explores": "pad" })),
            ),
        ],
        false,
    )
}

fn found(project: &Project, id: &str) -> Vec<(String, Severity)> {
    let ours = |d: &Diagnostic| CODES.contains(&d.code.as_str());
    let all = validate_screen(project, id).into_iter();
    all.filter(ours).map(|d| (d.code, d.severity)).collect()
}

fn one(code: &str, severity: Severity) -> Vec<(String, Severity)> {
    vec![(code.to_owned(), severity)]
}

#[test]
fn a_screen_finds_its_other_platforms() {
    let (_dir, p) = linked();
    let pad = Version {
        view: "main",
        platform: "ipados",
    };
    assert_eq!(p.version_of("pad"), Some(pad));
    assert_eq!(p.version_of("alone"), None);
    assert!(p.other_platforms("alone").is_empty());
    let mac = OtherPlatform {
        platform: "macos",
        screen: "mac",
    };
    assert_eq!(p.other_platforms("pad"), [mac]);
    // An exploration has the version of the screen it explores.
    assert_eq!(p.version_of("pad-b"), Some(pad));
    assert_eq!(p.other_platforms("pad-b"), [mac]);
    for id in ["mac", "pad", "alone", "pad-b"] {
        assert!(found(&p, id).is_empty(), "{id}: {:?}", found(&p, id));
    }
}

#[test]
fn a_view_has_one_screen_for_each_platform() {
    let (_dir, mut p) = linked();
    let platforms = |p: &Project, id: &str| {
        let all = p.platforms_of(id).into_iter();
        all.map(|o| (o.platform.to_owned(), o.screen.to_owned()))
            .collect::<Vec<_>>()
    };
    let is = |all: &[(&str, &str)]| {
        let all = all.iter();
        all.map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
            .collect::<Vec<_>>()
    };
    let both = is(&[("macos", "mac"), ("ipados", "pad")]);
    assert_eq!(platforms(&p, "mac"), both);
    assert_eq!(platforms(&p, "pad"), both);
    // In the project's order, whichever is asked about.
    edit::place_screen(&mut p, "pad", None, 0).unwrap();
    assert_eq!(
        platforms(&p, "mac"),
        is(&[("ipados", "pad"), ("macos", "mac")])
    );
    assert!(platforms(&p, "alone").is_empty());
    // It is an idea for one of them, not one itself.
    assert!(platforms(&p, "pad-b").is_empty());
}

#[test]
fn two_screens_cannot_be_the_same_version() {
    let (_dir, p) = project(
        &[
            ("screens/a.json", screen("a", version("main", "macos"))),
            ("screens/b.json", screen("b", version("main", "macos"))),
            ("screens/c.json", screen("c", version("other", "macos"))),
            // An idea for something new may share one with a screen.
            ("explorations/d.json", screen("d", version("main", "macos"))),
        ],
        false,
    );
    for id in ["a", "b"] {
        assert_eq!(found(&p, id), one("view-duplicate", Severity::Error));
    }
    assert!(found(&p, "c").is_empty() && found(&p, "d").is_empty());
    // It can't become production beside the screen that has it.
    let (_, diags) = check_promotion(&p, "d", true, &EstimateMeasurer).unwrap();
    assert!(diags.iter().any(|d| d.code == "view-duplicate"));
}

#[test]
fn half_a_link_and_one_in_a_copy_are_warnings() {
    let (_dir, p) = project(
        &[
            ("screens/a.json", screen("a", json!({ "view": "main" }))),
            ("screens/b.json", screen("b", json!({ "platform": "ios" }))),
            ("screens/c.json", screen("c", version("my view", "ios"))),
            (
                "explorations/d.json",
                screen(
                    "d",
                    json!({ "explores": "a", "view": "x", "platform": "web" }),
                ),
            ),
        ],
        false,
    );
    for id in ["a", "b", "d"] {
        assert_eq!(found(&p, id), one("view", Severity::Warning), "{id}");
        assert_eq!(p.version_of(id), None);
    }
    assert_eq!(found(&p, "c"), one("bad-id", Severity::Error));
}

#[test]
fn the_platform_and_its_mode_should_agree() {
    let with_mode = |mode: &str| {
        let mut doc = version("main", "ipados");
        doc["modes"] = json!({ "platform": mode });
        doc
    };
    let files = |ipad: Value| {
        [
            ("screens/pad.json", screen("pad", ipad)),
            // `web` is not a mode, so there is nothing to compare.
            ("screens/web.json", screen("web", version("main", "web"))),
        ]
    };
    // Left out, the default mode is the Mac's.
    for ipad in [version("main", "ipados"), with_mode("macos")] {
        let (_dir, p) = project(&files(ipad), true);
        assert_eq!(found(&p, "pad"), one("platform-mode", Severity::Warning));
        assert!(found(&p, "web").is_empty());
    }
    let (_dir, p) = project(&files(with_mode("ipados")), true);
    assert!(found(&p, "pad").is_empty());
    let (_dir, p) = project(&files(version("main", "ipados")), false);
    assert!(found(&p, "pad").is_empty());
}

#[test]
fn copies_leave_the_link_and_promoting_keeps_it() {
    let (_dir, mut p) = linked();
    for (id, area) in [("copy", Area::Production), ("idea", Area::Exploration)] {
        let doc = edit::screen_from_copy(&p, "mac", id, id, area, None, None).unwrap();
        assert_eq!((doc.view, doc.platform), (None, None));
    }
    assert_eq!(edit::promote(&mut p, "pad-b", false).unwrap(), "pad");
    let pad = Version {
        view: "main",
        platform: "ipados",
    };
    assert_eq!(p.version_of("pad"), Some(pad));

    let (_dir, mut p) = linked();
    edit::promote(&mut p, "pad-b", true).unwrap();
    assert_eq!(p.version_of("pad-b"), None);
    assert!(found(&p, "pad").is_empty() && found(&p, "pad-b").is_empty());
}

#[test]
fn linking_a_screen_does_not_change_its_design() {
    let (_dir, mut p) = linked();
    let doc = edit::screen_from_copy(&p, "alone", "alone-b", "B", Area::Exploration, None, None);
    edit::write_new_screen(&mut p, doc.unwrap(), Area::Exploration).unwrap();
    edit::set_view(&mut p, "alone", Some(("side", "macos"))).unwrap();
    assert!(!edit::explored_changed(&p, "alone-b"));

    let p2 = Project::open(&p.root).unwrap();
    let side = Version {
        view: "side",
        platform: "macos",
    };
    assert_eq!(p2.version_of("alone"), Some(side));
    assert!(edit::set_view(&mut p, "alone-b", Some(("side", "web"))).is_err());
    assert!(edit::set_view(&mut p, "alone", Some(("a b", "web"))).is_err());
    edit::set_view(&mut p, "alone", None).unwrap();
    assert_eq!(p.version_of("alone"), None);
}
