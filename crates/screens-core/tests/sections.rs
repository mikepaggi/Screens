//! Files in `sections/`: their order, their checks, and editing them.

use screens_core::edit::{self, EditError, SectionChange};
use screens_core::model::{Area, Severity};
use screens_core::validate::{validate_project, validate_sections};
use screens_core::{Diagnostic, Project};
use serde_json::{Value, json};
use std::path::Path;

/// A project with the production screens a, b, c and d, in the order d, a, b, c,
/// and explorations of b and of nothing.
fn project() -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let write = |file: &str, doc: Value| write(dir.path(), file, &doc);
    write(
        "screens.json",
        json!({ "format": "screens/0", "name": "P", "screens": ["d", "a", "b", "c"] }),
    );
    let screen = |id: &str| json!({ "format": "screens/0", "id": id, "name": id, "width": 100, "height": 100 });
    for id in ["a", "b", "c", "d"] {
        write(&format!("screens/{id}.json"), screen(id));
    }
    let mut copy = screen("b-2");
    copy["explores"] = json!("b");
    write("explorations/b-2.json", copy);
    write("explorations/an-idea.json", screen("an-idea"));
    let project = Project::open(dir.path()).unwrap();
    (dir, project)
}

fn write(root: &Path, file: &str, doc: &Value) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, doc.to_string()).unwrap();
}

fn section(id: &str, screens: Value) -> Value {
    json!({ "format": "screens/0", "id": id, "name": id, "screens": screens })
}

fn change(value: Value) -> SectionChange {
    serde_json::from_value(value).unwrap()
}

fn make(project: &mut Project, name: &str, screens: Value) -> String {
    let change = change(json!({ "name": name, "add": screens }));
    edit::new_section(project, None, &change).unwrap()
}

fn set(project: &mut Project, id: &str, value: Value) -> Result<(), EditError> {
    edit::set_section(project, id, &change(value))
}

/// The screens a section shows, and each of its notes as `after:id`.
fn shown(project: &Project, id: &str) -> (Vec<String>, Vec<String>) {
    let section = project.section(id).unwrap();
    let place = |after: Option<String>| after.unwrap_or_default();
    let notes = section.notes.into_iter();
    let notes = notes.map(|n| format!("{}:{}", place(n.after), n.id));
    (section.screens, notes.collect())
}

fn order(project: &Project) -> Vec<String> {
    let sections = project.ordered_sections().into_iter();
    sections.map(|s| s.id).collect()
}

fn codes(diags: &[Diagnostic]) -> Vec<(&str, &str, Severity)> {
    let of = |d| -> (&str, &str, Severity) {
        let d: &Diagnostic = d;
        (&d.code, d.file.as_deref().unwrap_or_default(), d.severity)
    };
    diags.iter().map(of).collect()
}

#[test]
fn order_comes_from_the_screens_not_the_section() {
    let (dir, plain) = project();
    assert!(plain.ordered_sections().is_empty());
    let before = validate_project(&plain);

    write(
        dir.path(),
        "sections/x.json",
        &section("x", json!(["an-idea", "b", "b-2", "c"])),
    );
    write(dir.path(), "sections/y.json", &section("y", json!(["d"])));
    write(dir.path(), "sections/a.json", &section("a", json!([])));
    let p = Project::open(dir.path()).unwrap();
    // An exploration follows the screen it explores.
    assert_eq!(shown(&p, "x").0, ["b", "b-2", "c", "an-idea"]);
    assert_eq!(order(&p), ["y", "x", "a"]);
    // Grouping screens changes nothing else.
    assert_eq!(p.screen_order(), plain.screen_order());
    assert_eq!(validate_project(&p), before);
}

#[test]
fn what_two_people_did_is_a_warning() {
    let (dir, _) = project();
    let mut x = section("x", json!(["a", "b", "gone"]));
    x["notes"] =
        json!({ "n": { "text": "Hi", "after": "gone" }, "m": { "text": "Ho", "after": "c" } });
    write(dir.path(), "sections/x.json", &x);
    let mut y = section("y", json!(["b", "c"]));
    y["columns"] = json!(0);
    write(dir.path(), "sections/y.json", &y);
    let p = Project::open(dir.path()).unwrap();
    let found = validate_sections(&p);
    assert_eq!(
        codes(&found),
        [
            ("section-screen", "sections/x.json", Severity::Warning),
            ("section-note", "sections/x.json", Severity::Warning),
            ("bad-value", "sections/y.json", Severity::Error),
            ("section-screen", "sections/y.json", Severity::Warning),
        ]
    );
    assert!(found[3].message.contains("section `x`, which keeps it"));
    let all = validate_project(&p);
    assert!(found.iter().all(|d| all.contains(d)));
    // The first section by id has it.
    assert_eq!(p.section_of("b").unwrap().doc.id, "x");
    assert_eq!(
        shown(&p, "x"),
        (vec!["a".into(), "b".into()], vec![":m".into(), ":n".into()])
    );
    assert_eq!(shown(&p, "y").0, ["c"]);
}

#[test]
fn a_section_that_cannot_be_read_leaves_the_rest() {
    let (dir, _) = project();
    let mut bad = section("x", json!(["a"]));
    bad["color"] = json!("red");
    write(dir.path(), "sections/x.json", &bad);
    let mut p = Project::open(dir.path()).unwrap();
    assert_eq!(
        codes(&p.load_diagnostics),
        [("parse", "sections/x.json", Severity::Error)]
    );
    assert_eq!(p.screens.len(), 6);
    // Its file is not written over.
    let named = change(json!({ "name": "X" }));
    assert!(edit::new_section(&mut p, Some("x"), &named).is_err());
    assert_eq!(edit::new_section(&mut p, None, &named).unwrap(), "x-2");
}

#[test]
fn a_new_section_is_named_and_written_in_canonical_form() {
    let (dir, mut p) = project();
    let first = change(json!({
        "name": "Onboarding flow", "add": ["c", "a", "b"], "columns": 3,
        "notes": { "goal": { "text": "Three steps at most", "after": "a" } }
    }));
    assert_eq!(
        edit::new_section(&mut p, None, &first).unwrap(),
        "onboarding-flow"
    );
    let text = std::fs::read_to_string(dir.path().join("sections/onboarding-flow.json")).unwrap();
    let expected = r#"{
  "format": "screens/0",
  "id": "onboarding-flow",
  "name": "Onboarding flow",
  "screens": [
    "a",
    "b",
    "c"
  ],
  "columns": 3,
  "notes": {
    "goal": {
      "text": "Three steps at most",
      "after": "a"
    }
  }
}
"#;
    assert_eq!(text, expected);
    assert_eq!(
        make(&mut p, "Onboarding flow", json!([])),
        "onboarding-flow-2"
    );
    assert_eq!(make(&mut p, "登録", json!([])), "section");
    for bad in [
        json!({}),
        json!({ "name": " " }),
        json!({ "name": "N", "add": ["gone"] }),
        json!({ "name": "N", "add": ["a"], "notes": { "n": { "text": "T", "after": "b" } } }),
        json!({ "name": "N", "notes": { "n": {} } }),
        json!({ "name": "N", "notes": { "../n": { "text": "T" } } }),
    ] {
        assert!(
            edit::new_section(&mut p, Some("n"), &change(bad.clone())).is_err(),
            "{bad}"
        );
        assert!(!dir.path().join("sections/n.json").exists());
    }
    let named = change(json!({ "name": "N" }));
    assert!(edit::new_section(&mut p, Some("../n"), &named).is_err());
}

#[test]
fn a_screen_moves_between_sections_and_notes_keep_their_place() {
    let (_dir, mut p) = project();
    make(&mut p, "X", json!(["d", "a", "b"]));
    make(&mut p, "Y", json!(["c"]));
    let notes = json!({ "notes": {
        "first": { "text": "1", "after": "d" },
        "last": { "text": "2", "after": "b" }
    } });
    set(&mut p, "x", notes).unwrap();
    assert_eq!(shown(&p, "x").1, ["d:first", "b:last"]);

    set(&mut p, "y", json!({ "add": ["b"] })).unwrap();
    assert_eq!(
        shown(&p, "x"),
        (
            vec!["d".into(), "a".into()],
            vec!["d:first".into(), "a:last".into()]
        )
    );
    assert_eq!(shown(&p, "y").0, ["b", "c"]);
    set(
        &mut p,
        "x",
        json!({ "remove": ["d"], "name": "Z", "columns": 2 }),
    )
    .unwrap();
    assert_eq!(
        shown(&p, "x"),
        (vec!["a".into()], vec![":first".into(), "a:last".into()])
    );

    // Only what is given changes.
    set(
        &mut p,
        "x",
        json!({ "notes": { "last": { "text": "3" }, "first": null } }),
    )
    .unwrap();
    let info = p.section("x").unwrap();
    assert_eq!((info.name.as_str(), info.columns), ("Z", Some(2)));
    assert_eq!((info.notes.len(), info.notes[0].text.as_str()), (1, "3"));
    assert_eq!(info.notes[0].after.as_deref(), Some("a"));
    set(
        &mut p,
        "x",
        json!({ "columns": null, "notes": { "last": { "after": null } } }),
    )
    .unwrap();
    assert_eq!(p.section("x").unwrap().columns, None);
    assert_eq!(shown(&p, "x").1, [":last"]);

    assert!(set(&mut p, "x", json!({ "remove": ["c"] })).is_err());
    assert!(set(&mut p, "x", json!({ "notes": { "gone": null } })).is_err());
    assert!(matches!(
        set(&mut p, "gone", json!({})),
        Err(EditError::NoSection(_))
    ));
    assert_eq!(validate_sections(&p), []);
    // What is in memory is what was written.
    assert_eq!(
        Project::open(&p.root).unwrap().ordered_sections(),
        p.ordered_sections()
    );
}

#[test]
fn moving_a_section_moves_its_screens_together() {
    let (_dir, mut p) = project();
    make(&mut p, "X", json!(["a", "c", "b-2"]));
    make(&mut p, "Ideas", json!(["an-idea"]));
    edit::reorder_section(&mut p, "x", 0).unwrap();
    assert_eq!(p.screen_order(), ["a", "c", "d", "b"]);
    edit::reorder_section(&mut p, "x", 99).unwrap();
    assert_eq!(p.screen_order(), ["d", "b", "a", "c"]);
    // Explorations have no place in the order.
    assert!(edit::reorder_section(&mut p, "ideas", 0).is_err());
    let p = Project::open(&p.root).unwrap();
    assert_eq!(p.manifest.screens, ["d", "b", "a", "c"]);
}

#[test]
fn removing_a_section_keeps_its_screens() {
    let (dir, mut p) = project();
    make(&mut p, "X", json!(["a"]));
    edit::remove_section(&mut p, "x").unwrap();
    assert!(!dir.path().join("sections/x.json").exists());
    assert!(p.sections.is_empty() && p.is_production("a"));
    assert!(edit::remove_section(&mut p, "x").is_err());
}

#[test]
fn promoting_leaves_a_screen_in_its_section() {
    let note = json!({ "notes": { "n": { "text": "T", "after": "b-2" } } });
    // Beside the screen it replaces, or alone, which that screen joins.
    for screens in [json!(["b", "b-2", "c"]), json!(["b-2", "c"])] {
        let (_dir, mut p) = project();
        make(&mut p, "X", screens);
        set(&mut p, "x", note.clone()).unwrap();
        assert_eq!(edit::promote(&mut p.detached(), "b-2", false).unwrap(), "b");
        assert!(
            Project::open(&p.root).unwrap().sections["x"]
                .doc
                .screens
                .contains("b-2")
        );
        edit::promote(&mut p, "b-2", false).unwrap();
        assert_eq!(
            shown(&p, "x"),
            (vec!["b".into(), "c".into()], vec!["b:n".into()])
        );
        assert_eq!(validate_sections(&Project::open(&p.root).unwrap()), []);
    }
    // The screen it replaces stays where it is.
    let (_dir, mut p) = project();
    make(&mut p, "X", json!(["c", "b-2"]));
    make(&mut p, "Y", json!(["b"]));
    edit::promote(&mut p, "b-2", false).unwrap();
    assert_eq!(
        (shown(&p, "x").0, shown(&p, "y").0),
        (vec!["c".into()], vec!["b".into()])
    );
    // As a screen of its own it has the same id.
    let (_dir, mut p) = project();
    make(&mut p, "X", json!(["b-2"]));
    edit::promote(&mut p, "b-2", true).unwrap();
    assert_eq!(shown(&p, "x").0, ["b-2"]);
    assert_eq!(p.screens["b-2"].area(), Area::Production);
}

#[test]
fn placing_a_screen_changes_its_section_and_order_at_once() {
    let (_dir, mut p) = project();
    make(&mut p, "X", json!(["d", "b"]));
    let place = |p: &mut Project, screen: &str, section: Option<&str>, index: usize| {
        edit::place_screen(p, screen, section, index).unwrap();
        (p.screen_order().join(" "), shown(p, "x").0.join(" "))
    };
    let is = |order: &str, screens: &str| (order.to_owned(), screens.to_owned());
    // d and b trade places around a, and the section stays first.
    assert_eq!(place(&mut p, "d", Some("x"), 1), is("b a d c", "b d"));
    // Into the section, at its start, middle and past its end.
    assert_eq!(place(&mut p, "c", Some("x"), 0), is("c b a d", "c b d"));
    assert_eq!(place(&mut p, "a", Some("x"), 1), is("c a b d", "c a b d"));
    // Out of it: the section is one place.
    assert_eq!(place(&mut p, "c", None, 1), is("a b d c", "a b d"));
    assert_eq!(place(&mut p, "c", None, 0), is("c a b d", "a b d"));
    assert_eq!(place(&mut p, "b", None, 9), is("c a d b", "a d"));
    // An exploration only changes section.
    assert_eq!(place(&mut p, "b-2", Some("x"), 0), is("c a d b", "a d b-2"));
    assert_eq!(place(&mut p, "b-2", None, 0), is("c a d b", "a d"));
    assert!(edit::place_screen(&mut p, "a", Some("gone"), 0).is_err());
    assert!(edit::place_screen(&mut p, "gone", None, 0).is_err());
}

#[test]
fn an_added_note_gets_an_id() {
    let (_dir, mut p) = project();
    make(&mut p, "X", json!(["a"]));
    set(&mut p, "x", json!({ "addNote": { "text": "One" } })).unwrap();
    let after = json!({ "addNote": { "text": "Two", "after": "a" } });
    set(&mut p, "x", after).unwrap();
    assert_eq!(shown(&p, "x").1, [":note", "a:note-2"]);
    assert!(set(&mut p, "x", json!({ "addNote": { "text": " " } })).is_err());
}

#[test]
fn all_screens_are_placed_in_rows_by_section() {
    let (dir, plain) = project();
    let places = |p: &Project| -> Vec<(String, f64, f64)> {
        let screens = p.all_screens().screens.into_iter();
        screens.map(|s| (s.id, s.x, s.y)).collect()
    };
    let at = |id: &str, x: f64, y: f64| (id.to_owned(), x, y);
    // Without sections: production in its order, then a row of explorations.
    assert_eq!(
        places(&plain),
        [
            at("d", 0.0, 0.0),
            at("a", 220.0, 0.0),
            at("b", 440.0, 0.0),
            at("c", 660.0, 0.0),
            at("an-idea", 0.0, 220.0),
            at("b-2", 220.0, 220.0),
        ]
    );
    assert!(plain.all_screens().sections.is_empty());

    let mut x = section("x", json!(["a", "b", "b-2"]));
    x["columns"] = json!(2);
    write(dir.path(), "sections/x.json", &x);
    write(
        dir.path(),
        "sections/none.json",
        &section("none", json!([])),
    );
    let p = Project::open(dir.path()).unwrap();
    assert_eq!(
        places(&p),
        [
            at("d", 0.0, 0.0),
            // The section starts a row, with space around its screens.
            at("a", 0.0, 500.0),
            at("b", 220.0, 500.0),
            at("b-2", 0.0, 720.0),
            // So does what follows it.
            at("c", 0.0, 1160.0),
            at("an-idea", 0.0, 2240.0),
        ]
    );
    let canvas = p.all_screens();
    let areas: Vec<_> = canvas
        .sections
        .iter()
        .map(|s| (s.id.as_str(), s.x, s.y, s.width, s.height))
        .collect();
    assert_eq!(
        areas,
        [
            ("x", -60.0, 380.0, 440.0, 500.0),
            ("none", -60.0, 1540.0, 510.0, 420.0),
        ]
    );
    let of: Vec<_> = canvas
        .screens
        .iter()
        .map(|s| s.section.as_deref())
        .collect();
    assert_eq!(of, [None, Some("x"), Some("x"), Some("x"), None, None]);
}

#[test]
fn all_screens_have_room_for_notes_beside_what_they_follow() {
    let (dir, _) = project();
    let mut x = section("x", json!(["a", "b", "c"]));
    x["columns"] = json!(2);
    x["notes"] = json!({
        "goal": { "text": "First" },
        "one": { "text": "One", "after": "a" },
        "two": { "text": "Two", "after": "a" },
        "end": { "text": "Last", "after": "c" },
    });
    write(dir.path(), "sections/x.json", &x);
    let mut none = section("none", json!([]));
    none["notes"] = json!({ "why": { "text": "Nothing here yet" } });
    write(dir.path(), "sections/none.json", &none);
    let canvas = Project::open(dir.path()).unwrap().all_screens();

    let notes: Vec<_> = canvas
        .notes
        .iter()
        .map(|n| (n.id.as_str(), n.screens_before, n.x, n.y, n.height))
        .collect();
    let screen = |id: &str| canvas.screens.iter().find(|s| s.id == id).unwrap();
    let (a, b, c) = (screen("a"), screen("b"), screen("c"));
    // Notes don't count as one of the two screens in a row.
    assert_eq!((a.x, b.x, c.x), (540.0, 1840.0, 0.0));
    assert_eq!(a.y, b.y);
    assert_eq!(
        notes,
        [
            ("goal", 1, 0.0, a.y, 200.0),
            // Two after one screen stand side by side.
            ("one", 2, 760.0, a.y, 200.0),
            ("two", 2, 1300.0, a.y, 200.0),
            ("end", 4, 220.0, c.y, 200.0),
            ("why", 4, 0.0, canvas.sections[1].y + 120.0, 240.0),
        ]
    );
    assert_eq!(c.y, a.y + 200.0 + 120.0);
    // Where the edge would be with 1, 2 and 3 screens in a row.
    let (x, none) = (&canvas.sections[0], &canvas.sections[1]);
    assert_eq!((x.columns, none.columns), (2, 1));
    assert_eq!(x.edges, [1780.0, x.x + x.width, 2760.0]);
    assert!(none.edges.is_empty());

    let mut areas: Vec<_> = canvas
        .screens
        .iter()
        .map(|s| (s.x, s.y, s.width, s.height))
        .collect();
    areas.extend(canvas.notes.iter().map(|n| (n.x, n.y, n.width, n.height)));
    for (i, p) in areas.iter().enumerate() {
        for q in &areas[i + 1..] {
            let apart =
                p.0 + p.2 <= q.0 || q.0 + q.2 <= p.0 || p.1 + p.3 <= q.1 || q.1 + q.3 <= p.1;
            assert!(apart, "{p:?} overlaps {q:?}");
        }
    }
    for n in &canvas.notes {
        let s = canvas.sections.iter().find(|s| s.id == n.section).unwrap();
        assert!(n.x >= s.x && n.x + n.width <= s.x + s.width);
        assert!(n.y >= s.y && n.y + n.height <= s.y + s.height);
    }
}

#[test]
fn screens_placed_together_stay_together() {
    let (_dir, mut p) = project();
    make(&mut p, "X", json!(["d", "b"]));
    let place = |p: &mut Project, screens: &[&str], section: Option<&str>, index: usize| {
        edit::place_screens(p, screens, section, index).unwrap();
        (p.screen_order().join(" "), shown(p, "x").0.join(" "))
    };
    let is = |order: &str, screens: &str| (order.to_owned(), screens.to_owned());
    // The index leaves both out, wherever they were.
    assert_eq!(place(&mut p, &["a", "c"], Some("x"), 1).1, "d a c b");
    assert_eq!(place(&mut p, &["a", "b"], Some("x"), 0).1, "a b d c");
    assert_eq!(place(&mut p, &["a", "b"], Some("x"), 1).1, "d a b c");
    assert_eq!(place(&mut p, &["a", "b"], Some("x"), 9).1, "d c a b");
    assert_eq!(place(&mut p, &["a", "b"], None, 0), is("a b d c", "d c"));
    assert_eq!(place(&mut p, &["a", "b"], None, 1), is("d c a b", "d c"));
}
