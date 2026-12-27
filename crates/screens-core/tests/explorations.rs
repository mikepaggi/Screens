//! Screens in `explorations/`: which screen is final, what is relaxed for
//! them, and what stays the same as in production.

use screens_core::edit::{self, set_field};
use screens_core::git::Repo;
use screens_core::model::{Area, Severity};
use screens_core::resolve::EstimateMeasurer;
use screens_core::review::{Committed, Review, ScreenState};
use screens_core::usages::component_usages;
use screens_core::validate::{check_promotion, validate_project, validate_screen};
use screens_core::{Diagnostic, Project};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let dest = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &dest);
        } else {
            std::fs::copy(entry.path(), dest).unwrap();
        }
    }
}

/// The starter project, which has strict tokens on, with `home-b` exploring
/// its home screen.
fn exploring() -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("p.screens");
    let starter = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/starter.screens");
    copy_dir(&starter, &root);
    let mut project = Project::open(&root).unwrap();
    explore(&mut project, "home", "home-b");
    (dir, project)
}

fn explore(project: &mut Project, from: &str, id: &str) {
    let area = Area::Exploration;
    let doc = edit::screen_from_copy(project, from, id, id, area, None, None).unwrap();
    edit::write_new_screen(project, doc, area).unwrap();
}

fn with(diags: &[Diagnostic], code: &str) -> Vec<Severity> {
    let found = diags.iter().filter(|d| d.code == code);
    found.map(|d| d.severity).collect()
}

fn read(path: PathBuf) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn a_copy_names_the_final_screen_and_leaves_it_alone() {
    let (_dir, mut project) = exploring();
    let home = std::fs::read_to_string(project.root.join("screens/home.json")).unwrap();

    explore(&mut project, "home-b", "home-c");
    for id in ["home-b", "home-c"] {
        let doc = read(project.root.join(format!("explorations/{id}.json")));
        // A copy of an exploration is of the same final screen.
        assert_eq!(doc["explores"], "home");
        assert!(doc.get("code").is_none(), "{doc}");
    }
    assert_eq!(project.explorations_of("home"), ["home-b", "home-c"]);
    assert_eq!(
        std::fs::read_to_string(project.root.join("screens/home.json")).unwrap(),
        home
    );

    let project = Project::open(&project.root).unwrap();
    assert_eq!(project.screens["home-b"].area(), Area::Exploration);
    assert_eq!(project.screen_order(), ["home", "settings", "whats-new"]);
    assert!(validate_project(&project).is_empty());
}

#[test]
fn an_edit_stays_in_its_folder() {
    let (_dir, mut project) = exploring();
    set_field(&mut project, "home-b", "title", "text", json!("Hi")).unwrap();
    assert!(!project.root.join("screens/home-b.json").exists());

    // A whole new document that forgets the final screen keeps it.
    let mut doc = project.screens["home-b"].doc.clone();
    doc.explores = None;
    edit::write_screen(&mut project, doc).unwrap();
    let saved = read(project.root.join("explorations/home-b.json"));
    assert_eq!(saved["explores"], "home");
}

#[test]
fn raw_values_are_warnings_only_in_explorations() {
    let (_dir, mut project) = exploring();
    for id in ["home", "home-b"] {
        set_field(&mut project, id, "card", "fill", json!("#f5f6f8")).unwrap();
    }
    let raw = |id: &str| with(&validate_screen(&project, id), "raw-value");
    assert!(raw("home").contains(&Severity::Error));
    let found = raw("home-b");
    assert!(!found.is_empty() && !found.contains(&Severity::Error));
}

#[test]
fn accessibility_problems_are_errors_in_the_modes_a_screen_is_set_to() {
    let (_dir, mut project) = exploring();
    let mut contrast = |id: &str, color: &str| {
        set_field(&mut project, id, "title", "style.color", json!(color)).unwrap();
        with(&validate_screen(&project, id), "a11y-contrast")
    };
    // Too dark only in dark mode.
    assert_eq!(contrast("home-b", "#1a1a1a"), [Severity::Warning]);
    assert_eq!(contrast("home", "#1a1a1a"), [Severity::Error]);
    // Too pale in light mode, which the screen is shown in.
    assert_eq!(contrast("home-b", "#dddddd"), [Severity::Error]);

    // Set to dark, that is where it counts.
    contrast("home-b", "#1a1a1a");
    edit::set_mode(
        &mut project,
        "home-b",
        None,
        "color-mode",
        Some("dark"),
        None,
    )
    .unwrap();
    let found = with(&validate_screen(&project, "home-b"), "a11y-contrast");
    assert_eq!(found, [Severity::Error]);
}

#[test]
fn a_component_made_from_an_exploration_has_no_raw_values() {
    let (_dir, mut project) = exploring();
    set_field(&mut project, "home-b", "card", "fill", json!("#f5f6f8")).unwrap();
    let make = |project: &mut Project| {
        edit::create_component(project, "home-b", "card", "news", "News").map_err(|e| e.to_string())
    };
    let error = make(&mut project).unwrap_err();
    assert!(
        error.contains("#card") && error.contains("#f5f6f8"),
        "{error}"
    );
    assert!(!project.root.join("components/news.json").exists());

    let token = json!("{color.surface.subtle}");
    set_field(&mut project, "home-b", "card", "fill", token).unwrap();
    make(&mut project).unwrap();
}

#[test]
fn explores_must_name_a_production_screen_and_only_from_an_exploration() {
    let (_dir, project) = exploring();
    let set = |path: &str, explores: &str| {
        let file = project.root.join(path);
        let mut doc = read(file.clone());
        doc["explores"] = json!(explores);
        std::fs::write(file, doc.to_string()).unwrap();
        let project = Project::open(&project.root).unwrap();
        with(&validate_project(&project), "explores")
    };
    for other in ["gone", "home-b"] {
        let found = set("explorations/home-b.json", other);
        assert_eq!(found, [Severity::Warning], "{other}");
    }
    assert!(set("explorations/home-b.json", "home").is_empty());
    assert_eq!(set("screens/settings.json", "home"), [Severity::Error]);
}

#[test]
fn production_keeps_an_id_both_folders_use() {
    let (_dir, project) = exploring();
    let mut doc = read(project.root.join("explorations/home-b.json"));
    doc["id"] = json!("home");
    std::fs::write(project.root.join("explorations/home.json"), doc.to_string()).unwrap();
    let project = Project::open(&project.root).unwrap();
    assert_eq!(project.screens["home"].path, "screens/home.json");
    let duplicate = &project.load_diagnostics[0];
    assert_eq!(duplicate.code, "duplicate-id");
    assert_eq!(duplicate.file.as_deref(), Some("explorations/home.json"));
}

#[test]
fn explorations_have_no_place_in_the_screen_order() {
    let (_dir, mut project) = exploring();
    assert!(edit::reorder_screen(&mut project, "home-b", 0).is_err());
    project.manifest.screens = vec!["home-b".into(), "settings".into()];
    assert_eq!(project.screen_order(), ["settings", "home", "whats-new"]);
    let found = with(&validate_project(&project), "screen-order");
    assert_eq!(found, [Severity::Warning]);
}

#[test]
fn explorations_count_as_uses_of_a_component() {
    let (_dir, project) = exploring();
    let uses = json!(component_usages(&project, "button").unwrap()).to_string();
    assert!(uses.contains("\"home-b\""), "{uses}");
}

#[test]
fn a_review_shows_a_renamed_exploration_as_one_change() {
    let (_dir, project) = exploring();
    let root = &project.root;
    let git = |args: &[&str]| {
        let identity = ["-c", "user.name=T", "-c", "user.email=t@example.com"];
        let out = Command::new("git")
            .args(identity)
            .args(args)
            .current_dir(root)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    };
    git(&["init", "-q"]);
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "Start"]);

    let mut doc = read(root.join("explorations/home-b.json"));
    doc["id"] = json!("home-z");
    std::fs::remove_file(root.join("explorations/home-b.json")).unwrap();
    let text = screens_core::project::to_canonical_json(
        &serde_json::from_value::<screens_core::Screen>(doc).unwrap(),
    );
    std::fs::write(root.join("explorations/home-z.json"), text).unwrap();

    let after = Project::open(root).unwrap();
    let repo = Repo::open(root).unwrap();
    let before = Committed::load(&repo).unwrap();
    let status = repo.status().unwrap();
    let review = Review::new(&repo, &before, &after, &status, &EstimateMeasurer);
    let review = review.unwrap();
    let screens = review.screens();
    assert_eq!(screens.len(), 1, "{screens:?}");
    assert_eq!(screens[0].path, "explorations/home-z.json");
    assert_ne!(screens[0].state, ScreenState::Added);
}

// MARK: Promoting

fn comment(project: &mut Project, screen: &str, text: &str) {
    let comment = serde_json::from_value(json!({ "id": "", "text": text })).unwrap();
    edit::add_comment(project, screen, comment).unwrap();
}

#[test]
fn promoting_replaces_the_design_and_keeps_who_the_screen_is() {
    let (_dir, mut project) = exploring();
    explore(&mut project, "home", "home-c");
    comment(&mut project, "home", "From production");
    comment(&mut project, "home-b", "From the idea");
    comment(&mut project, "home-b", "Another");
    set_field(&mut project, "home-b", "title", "text", json!("Hi")).unwrap();
    let old = project.screens["home"].doc.clone();

    assert_eq!(
        edit::promote(&mut project, "home-b", false).unwrap(),
        "home"
    );
    let on_disk = Project::open(&project.root).unwrap();
    for project in [&project, &on_disk] {
        assert!(!project.screens.contains_key("home-b"));
        let new = &project.screens["home"];
        assert_eq!(new.path, "screens/home.json");
        assert_eq!(new.doc.name, old.name);
        assert_eq!(new.doc.description, old.description);
        assert_eq!(new.doc.code, old.code);
        assert_eq!(new.doc.explores, None);
        let comments = new.doc.comments.iter();
        let comments: Vec<_> = comments.map(|c| (c.id.as_str(), c.text.as_str())).collect();
        assert_eq!(
            comments,
            [
                ("c1", "From production"),
                ("c2", "From the idea"),
                ("c3", "Another")
            ]
        );
        // The other idea is still about this screen.
        assert_eq!(project.explorations_of("home"), ["home-c"]);
        assert_eq!(project.screen_order(), ["home", "settings", "whats-new"]);
    }
    let text = std::fs::read_to_string(project.root.join("screens/home.json")).unwrap();
    assert!(text.contains("\"Hi\""));
    assert!(!project.root.join("explorations/home-b.json").exists());
}

#[test]
fn promoting_as_new_leaves_the_explored_screen_alone() {
    let (_dir, mut project) = exploring();
    let home = || std::fs::read_to_string(project.root.join("screens/home.json")).unwrap();
    let before = home();
    let mut draft = project.clone();
    assert_eq!(edit::promote(&mut draft, "home-b", true).unwrap(), "home-b");
    assert_eq!(home(), before);
    project = Project::open(&project.root).unwrap();
    assert_eq!(project.screens["home-b"].path, "screens/home-b.json");
    assert_eq!(project.screens["home-b"].doc.explores, None);
    assert!(validate_project(&project).is_empty());
}

#[test]
fn a_promotion_is_checked_as_production_and_changes_nothing() {
    let (_dir, mut project) = exploring();
    let check =
        |project: &Project| check_promotion(project, "home-b", false, &EstimateMeasurer).unwrap();
    assert_eq!(check(&project), ("home".into(), vec![]));

    set_field(&mut project, "home-b", "card", "fill", json!("#fff4e5")).unwrap();
    let (_, found) = check(&project);
    assert!(with(&found, "raw-value").contains(&Severity::Error));
    // Only in dark mode, where it was a warning.
    assert!(with(&found, "a11y-contrast").contains(&Severity::Error));
    for d in &found {
        assert_eq!(d.file.as_deref(), Some("explorations/home-b.json"));
    }
    assert!(project.root.join("explorations/home-b.json").exists());
    assert!(project.screens.contains_key("home-b"));
}

#[test]
fn what_cannot_be_promoted() {
    let (_dir, mut project) = exploring();
    let error = |project: &mut Project, id: &str, as_new: bool| {
        edit::promote(project, id, as_new).unwrap_err().to_string()
    };
    assert!(error(&mut project, "home", false).contains("already"));
    assert!(error(&mut project, "gone", false).contains("does not exist"));

    // A file that can't be read is not in the project, but is not lost.
    let unreadable = project.root.join("screens/home-b.json");
    std::fs::write(&unreadable, "{").unwrap();
    assert!(error(&mut project, "home-b", true).contains("already exists"));
    std::fs::remove_file(unreadable).unwrap();

    std::fs::remove_file(project.root.join("screens/home.json")).unwrap();
    let mut project = Project::open(&project.root).unwrap();
    assert!(error(&mut project, "home-b", false).contains("nothing to replace"));
    edit::promote(&mut project, "home-b", true).unwrap();
}

#[test]
fn an_exploration_knows_when_the_final_screen_changed_since() {
    let (_dir, mut project) = exploring();
    let changed = |project: &Project, id: &str| edit::explored_changed(project, id);
    // What a replaced screen keeps doesn't count, and neither does the copy's own design.
    comment(&mut project, "home", "A note");
    project.screens.get_mut("home").unwrap().doc.name.push('!');
    set_field(&mut project, "home-b", "title", "text", json!("Hi")).unwrap();
    assert!(!changed(&project, "home-b"));

    set_field(&mut project, "home", "title", "text", json!("Hello")).unwrap();
    assert!(changed(&project, "home-b"));
    assert!(changed(&Project::open(&project.root).unwrap(), "home-b"));

    // A copy of the copy started from the same design; a new copy is up to date.
    explore(&mut project, "home-b", "home-c");
    explore(&mut project, "home", "home-d");
    assert!(changed(&project, "home-c"));
    assert!(!changed(&project, "home-d"));

    // An agent writing the whole document can't say it is up to date.
    let mut doc = project.screens["home-b"].doc.clone();
    doc.explores_version = None;
    edit::write_screen(&mut project, doc).unwrap();
    assert!(changed(&project, "home-b"));

    // A new document starts from the design there is now, but one copied from
    // an older exploration does not.
    let mut doc = project.screens["home-b"].doc.clone();
    doc.id = "home-e".into();
    edit::write_exploration(&mut project, doc.clone()).unwrap();
    assert!(changed(&project, "home-e"));
    doc.id = "home-f".into();
    doc.explores_version = None;
    edit::write_exploration(&mut project, doc).unwrap();
    assert!(!changed(&project, "home-f"));

    // Promoting one changes the screen for the others.
    edit::promote(&mut project, "home-b", false).unwrap();
    assert!(changed(&project, "home-d"));
    let promoted = read(project.root.join("screens/home.json"));
    assert!(promoted.get("exploresVersion").is_none());
}

#[test]
fn explorations_are_named_after_the_final_screen() {
    let (_dir, mut project) = exploring();
    let next = |project: &Project, from: &str| edit::next_exploration(project, from).unwrap();
    let c = ("home-c".to_owned(), "Home C".to_owned());
    assert_eq!(next(&project, "home"), c);
    assert_eq!(next(&project, "home-b"), c);
    // A file that can't be read still has its name.
    std::fs::write(project.root.join("explorations/home-c.json"), "{").unwrap();
    assert_eq!(next(&project, "home").0, "home-d");
    for mark in 'd'..='z' {
        explore(&mut project, "home", &format!("home-{mark}"));
    }
    assert_eq!(next(&project, "home"), ("home-27".into(), "Home 27".into()));
}
