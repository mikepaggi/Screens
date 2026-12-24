//! Adding a platform to a project that exists.

use screens_core::Project;
use screens_core::breakpoints::system_breakpoints;
use screens_core::resolve::EstimateMeasurer;
use screens_core::setup::{
    Content, Platform, PlatformPlan, Setup, SetupError, Size, TOUCH_TARGET, TokenSource,
    add_platform, create, plan_platform, platform_files,
};
use serde_json::{Value, json};
use std::path::Path;

fn write(root: &Path, file: &str, contents: Value) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, contents.to_string()).unwrap();
}

/// A project with one screen of this width that has a 44 point button.
fn project(width: f64, breakpoints: &[(&str, f64)], used: &[&str]) -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "screens.json",
        json!({ "format": "screens/0", "name": "Shop" }),
    );
    if !breakpoints.is_empty() {
        let mut group = json!({ "$type": "dimension" });
        for (name, width) in breakpoints {
            group[*name] =
                json!({ "$value": { "value": width, "unit": "px" }, "$description": "Ours" });
        }
        write(
            root,
            "tokens/size.tokens.json",
            json!({ "breakpoint": group }),
        );
    }
    let used: serde_json::Map<String, Value> =
        used.iter().map(|n| ((*n).to_owned(), json!({}))).collect();
    write(
        root,
        "screens/home.json",
        json!({ "format": "screens/0", "id": "home", "name": "Home", "width": width, "height": 800,
            "breakpoints": used,
            "children": [{ "id": "pay", "type": "rect", "x": 10, "y": 10, "width": 200, "height": 44,
                "a11y": { "role": "button", "label": "Pay" } }] }),
    );
    let project = Project::open(root).unwrap();
    (dir, project)
}

fn look(project: &Project, platform: Platform) -> PlatformPlan {
    plan_platform(project, platform, None, &EstimateMeasurer).unwrap()
}

fn ids(plan: &PlatformPlan) -> Vec<&str> {
    plan.changes.iter().map(|c| c.id.as_str()).collect()
}

/// The project's breakpoints on disk, without the built-in ones.
fn widths(project: &Project) -> Vec<(String, f64)> {
    let project = Project::open(&project.root).unwrap();
    let own = system_breakpoints(&project).0.into_iter();
    own.filter(|b| !b.default)
        .map(|b| (b.name, b.min_width))
        .collect()
}

fn named(list: &[(&str, f64)]) -> Vec<(String, f64)> {
    list.iter().map(|(n, w)| ((*n).to_owned(), *w)).collect()
}

fn target(project: &Project) -> f64 {
    let project = Project::open(&project.root).unwrap();
    project.manifest.rules.min_touch_target
}

#[test]
fn an_iphone_project_gains_a_mac_version() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup {
        name: "Shop".into(),
        folder: dir.path().join("shop.screens"),
        platforms: vec![Platform::Ios],
        screen: Size {
            width: 390.0,
            height: 844.0,
        },
        breakpoints: Vec::new(),
        min_touch_target: 44.0,
        tokens: TokenSource::Starter,
        content: Content::Blank,
        code_root: None,
    };
    let mut p = Project::open(create(&setup).unwrap().folder).unwrap();

    let plan = look(&p, Platform::Macos);
    assert_eq!(ids(&plan), ["breakpoint.lg"], "{plan:#?}");
    assert!(plan.problems.is_empty());
    // The Mac's smaller target doesn't lower the iPhone's.
    assert!(plan.notes.iter().any(|n| n.contains("stays 44")));

    add_platform(&mut p, Platform::Macos, None).unwrap();
    assert_eq!(widths(&p), named(&[("lg", 1024.0)]));
    assert_eq!(target(&p), 44.0);
    // What is in memory is what was written.
    assert!(!system_breakpoints(&p).0.iter().any(|b| b.default));

    let again = look(&p, Platform::Macos);
    assert!(again.changes.is_empty(), "{again:#?}");
}

#[test]
fn a_larger_target_names_the_screens_it_warns_about_and_can_be_left_out() {
    let (_dir, mut p) = project(390.0, &[], &[]);
    let before = std::fs::read(p.root.join("screens.json")).unwrap();
    let plan = look(&p, Platform::Android);
    assert_eq!(ids(&plan), ["breakpoint.md", "breakpoint.lg", TOUCH_TARGET]);
    assert_eq!(plan.changes[2].from, Some(44.0));
    assert_eq!(plan.changes[2].to, 48.0);
    let [home] = plan.problems.as_slice() else {
        panic!("{:#?}", plan.problems)
    };
    assert_eq!(
        (home.name.as_str(), home.screen.as_deref()),
        ("Home", Some("home"))
    );
    assert_eq!(home.diagnostics[0].node.as_deref(), Some("pay"));
    // Looking wrote nothing.
    assert_eq!(std::fs::read(p.root.join("screens.json")).unwrap(), before);
    assert!(!p.root.join("tokens").exists());

    let only = ["breakpoint.lg".to_owned()];
    let plan = plan_platform(&p, Platform::Android, Some(&only), &EstimateMeasurer).unwrap();
    let included: Vec<bool> = plan.changes.iter().map(|c| c.included).collect();
    assert_eq!(included, [false, true, false]);
    assert!(plan.problems.is_empty());
    add_platform(&mut p, Platform::Android, Some(&only)).unwrap();
    assert_eq!(widths(&p), named(&[("lg", 840.0)]));
    assert_eq!(target(&p), 44.0);

    let none = plan_platform(&p, Platform::Android, Some(&[]), &EstimateMeasurer).unwrap();
    assert!(none.changes.iter().all(|c| !c.included));
}

#[test]
fn a_control_already_too_small_is_not_a_new_problem() {
    let (_dir, mut p) = project(390.0, &[], &[]);
    p.manifest.rules.min_touch_target = 46.0;
    let plan = look(&p, Platform::Android);
    assert!(ids(&plan).contains(&TOUCH_TARGET));
    assert!(plan.problems.is_empty(), "{:#?}", plan.problems);
}

#[test]
fn peoples_own_values_stay() {
    let own = [("md", 700.0), ("desk", 1024.0)];
    let (_dir, mut p) = project(390.0, &own, &[]);
    p.manifest.rules.min_touch_target = 60.0;
    p.save_manifest().unwrap();
    let file = p.root.join("tokens/size.tokens.json");
    let before = std::fs::read(&file).unwrap();

    let plan = look(&p, Platform::Web);
    assert!(plan.changes.is_empty(), "{plan:#?}");
    let notes = plan.notes.join("\n");
    assert!(notes.contains("md stays at 700"), "{notes}");
    assert!(notes.contains("desk already starts at 1024"), "{notes}");
    add_platform(&mut p, Platform::Web, None).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), before);

    // One is added next to the others, which keep their descriptions.
    add_platform(&mut p, Platform::Android, None).unwrap();
    assert_eq!(
        widths(&p),
        named(&[("md", 700.0), ("lg", 840.0), ("desk", 1024.0)])
    );
    assert_eq!(
        std::fs::read_to_string(&file)
            .unwrap()
            .matches("Ours")
            .count(),
        2
    );
    assert_eq!(target(&p), 60.0);
}

#[test]
fn a_built_in_breakpoint_a_screen_uses_is_kept() {
    let (_dir, mut p) = project(390.0, &[], &["md"]);
    let plan = look(&p, Platform::Android);
    assert_eq!(ids(&plan), ["breakpoint.lg", TOUCH_TARGET]);
    let notes = plan.notes.join("\n");
    assert!(notes.contains("md stays at 768"), "{notes}");
    assert!(notes.contains("No screen uses sm or xl"), "{notes}");
    assert!(notes.contains("since Home uses it"), "{notes}");

    // Without a new breakpoint the built-in ones stay, so nothing is said.
    let only = [TOUCH_TARGET.to_owned()];
    let plan = plan_platform(&p, Platform::Android, Some(&only), &EstimateMeasurer).unwrap();
    assert!(!plan.notes.join("\n").contains("sm or xl"));

    add_platform(&mut p, Platform::Android, None).unwrap();
    assert_eq!(widths(&p), named(&[("md", 768.0), ("lg", 840.0)]));
}

#[test]
fn breakpoints_narrower_than_every_screen_are_not_added() {
    let (_dir, p) = project(1280.0, &[], &[]);
    let plan = look(&p, Platform::Web);
    assert!(plan.changes.is_empty(), "{plan:#?}");
    assert!(plan.notes[0].contains("1280"), "{:?}", plan.notes);
}

#[test]
fn breakpoints_go_in_the_group_the_project_names() {
    let (_dir, mut p) = project(390.0, &[], &[]);
    p.manifest.breakpoints = Some("{size.screen}".into());
    p.save_manifest().unwrap();
    assert_eq!(look(&p, Platform::Macos).changes[0].id, "size.screen.lg");
    let files = platform_files(&p);
    add_platform(&mut p, Platform::Macos, None).unwrap();
    assert_eq!(widths(&p), named(&[("lg", 1024.0)]));
    assert!(files.iter().all(|f| f.exists()), "{files:?}");
}

#[test]
fn a_change_that_is_not_there_is_refused() {
    let (_dir, mut p) = project(390.0, &[], &[]);
    let only = ["breakpoint.sm".to_owned()];
    for error in [
        plan_platform(&p, Platform::Web, Some(&only), &EstimateMeasurer).err(),
        add_platform(&mut p, Platform::Web, Some(&only)).err(),
    ] {
        assert!(
            matches!(
                error,
                Some(SetupError::Invalid {
                    field: "changes",
                    ..
                })
            ),
            "{error:?}"
        );
    }
    assert!(!p.root.join("tokens").exists());
}
