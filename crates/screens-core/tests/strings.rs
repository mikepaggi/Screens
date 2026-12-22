//! Strings in `strings/`: references to them, languages and their checks.

use screens_core::a11y::accessibility_tree;
use screens_core::diagnostic::{Diagnostic, has_errors};
use screens_core::edit::create_component;
use screens_core::model::Modes;
use screens_core::project::Project;
use screens_core::resolve::{
    EstimateMeasurer, ResolvedScreen, resolve_screen, resolve_screen_locale,
};
use screens_core::strings::canonical;
use screens_core::validate::validate_project;
use serde_json::{Value, json};
use std::path::Path;

fn write(root: &Path, path: &str, doc: Value) {
    let file = root.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, doc.to_string()).unwrap();
}

/// A project with one screen of `children` and the given string files.
fn project(children: Value, strings: &[(&str, Value)]) -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let manifest = json!({ "format": "screens/0", "name": "T" });
    write(root, "screens.json", manifest);
    let screen = json!({
        "format": "screens/0", "id": "home", "name": "Home", "width": 400, "height": 800,
        "children": children
    });
    write(root, "screens/home.json", screen);
    for (name, doc) in strings {
        write(root, &format!("strings/{name}"), doc.clone());
    }
    let project = Project::open(root).unwrap();
    (dir, project)
}

fn text(id: &str, s: &str) -> Value {
    json!({ "id": id, "type": "text", "text": s })
}

fn home(p: &Project) -> (ResolvedScreen, Vec<Diagnostic>) {
    resolve_screen(p, "home").unwrap()
}

/// What each text layer shows.
fn shown(p: &Project) -> Vec<String> {
    let (screen, _) = home(p);
    let texts = screen
        .walk()
        .into_iter()
        .filter_map(|(n, _)| n.text.as_ref());
    texts.map(|t| t.content.clone()).collect()
}

/// The code, file and message of every problem about strings.
fn problems(p: &Project) -> Vec<(String, String, String)> {
    validate_project(p)
        .into_iter()
        .filter(|d| d.code.contains("string") || d.message.contains("Locale"))
        .map(|d| (d.code, d.file.unwrap_or_default(), d.message))
        .collect()
}

fn codes(p: &Project) -> Vec<String> {
    problems(p).into_iter().map(|p| p.0).collect()
}

#[test]
fn a_reference_shows_the_source_text_everywhere_text_is_read() {
    let label = json!({
        "id": "close", "type": "rect", "width": 44, "height": 44,
        "a11y": { "role": "button", "label": "{strings.close}", "hint": "{strings.close_hint}" }
    });
    let en = json!({ "@@locale": "en", "title": "Settings", "close": "Close", "close_hint": "Goes back" });
    let (_dir, p) = project(
        json!([text("t", "{strings.title}"), label]),
        &[("en.arb", en)],
    );
    assert_eq!(shown(&p), ["Settings"]);
    let tree = accessibility_tree(&home(&p).0);
    assert_eq!(tree[0].name, "Settings");
    assert_eq!(tree[1].name, "Close");
    assert_eq!(tree[1].hint.as_deref(), Some("Goes back"));
    assert!(codes(&p).is_empty(), "{:?}", problems(&p));
}

#[test]
fn text_sizes_come_from_the_string_not_the_reference() {
    let en = json!({ "a": "Hi" });
    let children = json!([text("ref", "{strings.a}"), text("plain", "Hi")]);
    let (_dir, p) = project(children, &[("en.arb", en)]);
    let (screen, _) = home(&p);
    assert_eq!(screen.children[0].rect.w, screen.children[1].rect.w);
}

#[test]
fn props_defaults_variants_and_breakpoints_take_references() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "screens.json",
        json!({ "format": "screens/0", "name": "T" }),
    );
    write(
        root,
        "components/button.json",
        json!({
            "format": "screens/0", "id": "button", "name": "Button",
            "props": {
                "label": { "type": "string", "default": "{strings.ok}" },
                "kind": { "type": "enum", "options": ["plain", "loud"], "default": "plain" }
            },
            "variants": { "kind": { "loud": { "label": { "text": "{strings.loud}" } } } },
            "root": { "id": "button", "type": "frame", "children": [text("label", "{props.label}")] }
        }),
    );
    let instance = |id: &str, props: Value| json!({ "id": id, "type": "instance", "component": "button", "props": props });
    write(
        root,
        "screens/home.json",
        json!({
            "format": "screens/0", "id": "home", "name": "Home", "width": 400, "height": 800,
            "children": [
                instance("a", json!({})),
                instance("b", json!({ "label": "{strings.send}" })),
                instance("c", json!({ "kind": "loud" })),
                text("t", "Plain")
            ],
            "breakpoints": { "md": { "overrides": { "t": { "text": "{strings.wide}" } } } }
        }),
    );
    let en = json!({ "ok": "OK", "send": "Send", "loud": "Go!", "wide": "Wide" });
    write(root, "strings/en.arb", en);
    let p = Project::open(root).unwrap();
    assert_eq!(shown(&p), ["OK", "Send", "Go!", "Plain"]);
    let measurer = screens_core::resolve::EstimateMeasurer;
    let (md, _) =
        screens_core::resolve::resolve_screen_at(&p, "home", Some("md"), &measurer).unwrap();
    assert_eq!(md.children[3].text.as_ref().unwrap().content, "Wide");
    assert!(codes(&p).is_empty(), "{:?}", problems(&p));
}

#[test]
fn an_unknown_string_is_an_error_and_shows_its_id() {
    let children = json!([text("t", "{strings.nope}")]);
    let (_dir, p) = project(children.clone(), &[("en.arb", json!({ "a": "A" }))]);
    assert_eq!(shown(&p), ["{strings.nope}"]);
    let found = home(&p).1;
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].code, "unknown-string");
    assert_eq!(found[0].node.as_deref(), Some("t"));
    assert!(
        found[0].message.contains("strings/en.arb"),
        "{}",
        found[0].message
    );

    let (_dir, p) = project(children, &[]);
    assert!(has_errors(&home(&p).1));
}

#[test]
fn text_with_other_braces_is_left_alone() {
    let children = json!([
        text("a", "{name} and {strings"),
        text("b", "{color.x}"),
        text("c", "From {strings.a} to {strings.b}.")
    ]);
    let en = json!({ "a": "ä{", "b": "{strings.a}" });
    let (_dir, p) = project(children, &[("en.arb", en)]);
    // A string's own text is not looked up again.
    assert_eq!(
        shown(&p),
        [
            "{name} and {strings",
            "{color.x}",
            "From ä{ to {strings.a}."
        ]
    );
}

#[test]
fn placeholders_show_their_example() {
    let en = json!({
        "hi": "Hi {name}, {unknown}",
        "@hi": { "placeholders": { "name": { "example": "Ana {x}" }, "unknown": {} } }
    });
    let (_dir, p) = project(json!([text("t", "{strings.hi}")]), &[("en.arb", en)]);
    assert_eq!(shown(&p), ["Hi Ana {x}, {unknown}"]);
}

#[test]
fn plurals_are_shown_as_written_and_reported() {
    let plural = "{count, plural, one{# item} other{# items}}";
    let en = json!({ "n": plural, "ok": "Hi {name}, number, one" });
    let (_dir, p) = project(json!([text("t", "{strings.n}")]), &[("en.arb", en)]);
    assert_eq!(shown(&p), [plural]);
    let found = problems(&p);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "string-unsupported");
    assert!(
        found[0].2.starts_with("1 string ") && found[0].2.ends_with(": n"),
        "{}",
        found[0].2
    );
}

#[test]
fn missing_stale_and_extra_translations_are_one_warning_each() {
    let ids = ["a", "b", "c", "d", "e", "f", "g"];
    let en: serde_json::Map<String, Value> = ids
        .iter()
        .map(|i| (i.to_string(), json!(i.to_uppercase())))
        .collect();
    let de = json!({
        "a": "Ä", "@a": { "source_text": "Old" },
        "typo": "X"
    });
    let (_dir, p) = project(json!([]), &[("en.arb", en.into()), ("de.arb", de)]);
    let found = problems(&p);
    let codes: Vec<&str> = found.iter().map(|f| f.0.as_str()).collect();
    assert_eq!(
        codes,
        ["string-untranslated", "string-stale", "string-extra"]
    );
    assert!(found.iter().all(|f| f.1 == "strings/de.arb"));
    assert!(found[0].2.starts_with("6 strings"), "{}", found[0].2);
    assert!(
        found[0].2.ends_with("b, c, d, e, f and 1 more"),
        "{}",
        found[0].2
    );
    assert!(!has_errors(&validate_project(&p)));
}

#[test]
fn a_translation_with_no_source_text_is_not_called_stale() {
    let (_dir, p) = project(
        json!([]),
        &[
            ("en.arb", json!({ "a": "A" })),
            ("de.arb", json!({ "a": "Ä" })),
        ],
    );
    assert!(codes(&p).is_empty(), "{:?}", problems(&p));
}

#[test]
fn a_regional_language_needs_only_what_differs() {
    let en = json!({ "a": "A", "b": "B" });
    let files = [
        ("en.arb", en),
        ("en-GB.arb", json!({ "a": "Ay" })),
        ("pt.arb", json!({ "a": "Á", "b": "Bê" })),
        ("pt-BR.arb", json!({ "b": "Be" })),
    ];
    let (_dir, p) = project(json!([]), &files);
    assert!(codes(&p).is_empty(), "{:?}", problems(&p));
}

#[test]
fn the_source_language_can_be_another_one() {
    let children = json!([text("t", "{strings.a}")]);
    let files = [
        ("de.arb", json!({ "a": "Hallo" })),
        ("en.arb", json!({ "a": "Hello" })),
    ];
    let (dir, p) = project(children, &files);
    assert_eq!(shown(&p), ["Hello"]);
    let mut manifest = json!({ "format": "screens/0", "name": "T", "sourceLocale": "de" });
    write(dir.path(), "screens.json", manifest.clone());
    assert_eq!(shown(&Project::open(dir.path()).unwrap()), ["Hallo"]);

    // One with no file, and one that is no language.
    manifest["sourceLocale"] = json!("fr");
    write(dir.path(), "screens.json", manifest.clone());
    let p = Project::open(dir.path()).unwrap();
    let found = problems(&p);
    assert!(
        found
            .iter()
            .any(|f| f.0 == "string-file" && f.2.contains("strings/fr.arb")),
        "{found:?}"
    );
    manifest["sourceLocale"] = json!("no language");
    write(dir.path(), "screens.json", manifest);
    let p = Project::open(dir.path()).unwrap();
    assert!(problems(&p).iter().any(|f| f.0 == "bad-value"));
}

#[test]
fn mistakes_in_a_file_keep_the_rest_of_it() {
    let en = json!({ "@@locale": "de", "a": "A", "n": 3, "bad id": "B", "@a": "note" });
    let files = [
        ("en.arb", en),
        ("app_en.arb.arb", json!({})),
        ("pt-BR.arb", json!({ "a": "Á" })),
        ("pt_BR.arb", json!({ "a": "Á" })),
    ];
    let (dir, p) = project(json!([text("t", "{strings.a}")]), &files);
    assert_eq!(shown(&p), ["A"]);
    let count = |code: &str| codes(&p).iter().filter(|c| *c == code).count();
    // Three keys, the file name and the second Brazilian Portuguese.
    assert_eq!(count("string-file"), 5, "{:?}", problems(&p));
    assert_eq!(count("string-locale"), 1);

    std::fs::write(dir.path().join("strings/en.arb"), "{").unwrap();
    let p = Project::open(dir.path()).unwrap();
    assert!(codes(&p).contains(&"string-file".to_owned()));
}

#[test]
fn a_new_component_keeps_references_as_prop_defaults() {
    let card = json!({ "id": "card", "type": "frame", "children": [text("title", "{strings.a}")] });
    let (_dir, mut p) = project(json!([card]), &[("en.arb", json!({ "a": "A" }))]);
    create_component(&mut p, "home", "card", "card", "Card").unwrap();
    let default = &p.components["card"].doc.props["title"].default;
    assert_eq!(default, &Some(json!("{strings.a}")));
    assert_eq!(shown(&p), ["A"]);
}

#[test]
fn canonical_form_sorts_by_id_with_attributes_after() {
    let doc =
        json!({ "b": "B", "@a": { "description": "D" }, "@@locale": "en", "a": "A", "@z": {} });
    let text = canonical(doc.as_object().unwrap());
    let again: serde_json::Map<String, Value> = serde_json::from_str(&text).unwrap();
    let keys: Vec<&String> = again.keys().collect();
    assert_eq!(keys, ["@@locale", "a", "@a", "b", "@z"]);
    assert_eq!(canonical(&again), text);
    assert!(text.ends_with("}\n"));
}

/// The screen in a language, as front ends ask for it.
fn home_in(p: &Project, locale: &str) -> ResolvedScreen {
    let locale = p.strings.locale(locale).unwrap();
    let modes = Modes::new();
    resolve_screen_locale(p, "home", None, &modes, Some(&locale), &EstimateMeasurer)
        .unwrap()
        .0
}

fn texts_in(p: &Project, locale: &str) -> Vec<String> {
    let screen = home_in(p, locale);
    let texts = screen
        .walk()
        .into_iter()
        .filter_map(|(n, _)| n.text.as_ref());
    texts.map(|t| t.content.clone()).collect()
}

#[test]
fn a_screen_in_another_language_falls_back_to_wider_ones_then_the_source() {
    let children = json!([
        text("a", "{strings.a}"),
        text("b", "{strings.b}"),
        text("c", "{strings.c}"),
        text("d", "Plain"),
        text("e", "42")
    ]);
    let files = [
        ("en.arb", json!({ "a": "A", "b": "B", "c": "C" })),
        ("pt.arb", json!({ "a": "pt a", "b": "pt b" })),
        ("pt-BR.arb", json!({ "a": "br a" })),
    ];
    let (_dir, p) = project(children, &files);
    assert_eq!(shown(&p), ["A", "B", "C", "Plain", "42"]);
    assert_eq!(texts_in(&p, "pt-BR"), ["br a", "pt b", "C", "Plain", "42"]);
    // Case and `_` don't matter; the file's spelling is used.
    let screen = home_in(&p, "PT_br");
    assert_eq!(screen.locale.as_deref(), Some("pt-BR"));
    let langs: Vec<_> = screen.children.iter().map(|n| n.lang.as_deref()).collect();
    assert_eq!(langs, [None, Some("pt"), Some("en"), Some("en"), None]);
    assert_eq!(home(&p).0.locale, None);
}

#[test]
fn a_longer_translation_moves_what_is_after_it() {
    let row = json!([{
        "id": "row", "type": "frame", "layout": { "direction": "row" },
        "children": [text("a", "{strings.a}"), text("b", "End")]
    }]);
    let files = [
        ("en.arb", json!({ "a": "Hi" })),
        ("de.arb", json!({ "a": "Guten Morgen" })),
    ];
    let (_dir, p) = project(row, &files);
    let x = |s: &ResolvedScreen| s.children[0].children[1].rect.x;
    assert!(x(&home_in(&p, "de")) > x(&home(&p).0));
}

#[test]
fn a_screen_reader_is_told_the_language_of_each_name() {
    let button = |id: &str, children: Value| json!({ "id": id, "type": "frame", "a11y": { "role": "button" }, "children": children });
    let mut labelled = text("l", "{strings.b}");
    labelled["a11y"] = json!({ "label": "{strings.a}" });
    let children = json!([
        button(
            "both",
            json!([text("x", "{strings.a}"), text("y", "{strings.b}")])
        ),
        button("source", json!([text("z", "{strings.b}")])),
        labelled
    ]);
    let files = [
        ("en.arb", json!({ "a": "A", "b": "B" })),
        ("de.arb", json!({ "a": "Ä" })),
    ];
    let (_dir, p) = project(children, &files);
    let tree = accessibility_tree(&home_in(&p, "de"));
    let got: Vec<_> = tree
        .iter()
        .map(|e| (e.name.as_str(), e.lang.as_deref()))
        .collect();
    assert_eq!(
        got,
        [("Ä B", Some("de")), ("B", Some("en")), ("Ä", Some("de"))]
    );
    assert!(
        accessibility_tree(&home(&p).0)
            .iter()
            .all(|e| e.lang.is_none())
    );
}

#[test]
fn placeholder_examples_come_from_the_translation_or_the_source() {
    let files = [
        (
            "en.arb",
            json!({ "a": "{n} of {m}", "@a": { "placeholders": { "n": { "example": "1" }, "m": { "example": "2" } } } }),
        ),
        (
            "de.arb",
            json!({ "a": "{n} von {m}", "@a": { "placeholders": { "m": { "example": "zwei" } } } }),
        ),
    ];
    let (_dir, p) = project(json!([text("t", "{strings.a}")]), &files);
    assert_eq!(texts_in(&p, "de"), ["1 von zwei"]);
}

#[test]
fn the_test_language_is_longer_and_still_readable() {
    let plural = "{n, plural, other{# items}}";
    let long = "This sentence is long enough that a translation of it grows less.";
    let en = json!({ "ok": "OK", "n": plural, "long": long, "empty": "" });
    let children = json!([
        text("a", "{strings.ok}"),
        text("b", "{strings.n}"),
        text("c", "Plain"),
        text("d", "{strings.empty}"),
        text("e", "{strings.long}")
    ]);
    let (_dir, p) = project(children, &[("en.arb", en)]);
    let got = texts_in(&p, "en-xa");
    assert_eq!(got[..4], ["[ÖĶ one]", plural, "Plain", ""]);
    let growth = got[4].chars().count() as f64 / long.chars().count() as f64;
    assert!((1.4..1.7).contains(&growth), "{growth}");
    // Text left plain is text nobody can translate, and is marked.
    assert_eq!(home_in(&p, "en-XA").children[2].lang.as_deref(), Some("en"));

    // Before there are strings, everything is changed.
    let (_dir, p) = project(json!([text("a", "Plain")]), &[]);
    assert_eq!(texts_in(&p, "en-XA"), ["[Þļåîñ one two]".replace('Þ', "P")]);
}

#[test]
fn right_to_left_languages_mirror_the_screen() {
    let files = [
        ("en.arb", json!({ "hi": "Hello", "only": "Only" })),
        ("ar.arb", json!({ "hi": "مرحبا" })),
        ("az-Arab.arb", json!({})),
        ("uz-Latn.arb", json!({})),
    ];
    let children = json!([text("a", "{strings.hi}"), text("b", "{strings.only}")]);
    let (dir, p) = project(children, &files);
    for (asked, rtl) in [
        ("ar", true),
        ("az-Arab", true),
        ("uz-Latn", false),
        ("en", false),
    ] {
        assert_eq!(p.strings.locale(asked).unwrap(), asked);
        let screen = home_in(&p, asked);
        assert_eq!(screen.right_to_left, rtl, "{asked}");
        // Text with no translation is in a right-to-left paragraph too.
        for n in &screen.children {
            assert_eq!(n.text.as_ref().unwrap().right_to_left, rtl, "{asked}");
        }
    }
    assert_eq!(home_in(&p, "ar").children[1].lang.as_deref(), Some("en"));

    // The test language keeps the source text, even with Arabic there.
    assert_eq!(p.strings.locale("ar-xb").unwrap(), "ar-XB");
    assert_eq!(texts_in(&p, "ar-XB"), ["Hello", "Only"]);
    let test = home_in(&p, "ar-XB");
    assert!(test.right_to_left);
    assert_eq!(test.children[0].lang.as_deref(), Some("en"));

    let message = p.strings.locale("fr").unwrap_err();
    assert!(message.contains("strings/fr.arb"), "{message}");
    let names = "are en, ar, az-Arab, uz-Latn, en-XA, ar-XB";
    assert!(message.ends_with(names), "{message}");

    // A design written in Arabic is right to left without asking.
    let manifest = json!({ "format": "screens/0", "name": "T", "sourceLocale": "ar" });
    write(dir.path(), "screens.json", manifest);
    let p = Project::open(dir.path()).unwrap();
    assert!(home(&p).0.right_to_left);
    assert!(!home_in(&p, "en").right_to_left);
}
