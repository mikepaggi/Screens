//! Spans: parts of a text layer with a look of their own, and links in it.

use screens_core::a11y::{accessibility_tree, check_screen_in};
use screens_core::diagnostic::Diagnostic;
use screens_core::diff::compare;
use screens_core::edit::{
    Words, add_span, promote_to_token, remove_span, set_field, set_field_at, set_strings,
};
use screens_core::model::Role;
use screens_core::model::Span;
use screens_core::project::Project;
use screens_core::resolve::{
    EstimateMeasurer, ResolvedScreen, ResolvedText, resolve_screen, resolve_screen_locale,
    resolve_screen_scaled,
};
use screens_core::svg::export_screen;
use screens_core::validate::validate_project;
use serde_json::{Value, json};
use std::path::Path;

fn write(root: &Path, path: &str, doc: Value) {
    let file = root.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, doc.to_string()).unwrap();
}

/// A project with one screen of `children`, and any other files.
fn project(children: Value, files: &[(&str, Value)]) -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let manifest = json!({ "format": "screens/0", "name": "T", "tokens": ["tokens/t.json"] });
    write(root, "screens.json", manifest);
    write(
        root,
        "tokens/t.json",
        json!({
            "link": { "$type": "color", "$value": "#0000cc" },
            "code": { "$type": "typography", "$value": {
                "fontFamily": "Menlo", "fontSize": { "value": 12, "unit": "px" }, "fontWeight": 500
            } }
        }),
    );
    let screen = json!({
        "format": "screens/0", "id": "home", "name": "Home", "width": 400, "height": 800,
        "children": children
    });
    write(root, "screens/home.json", screen);
    for (name, doc) in files {
        write(root, name, doc.clone());
    }
    let project = Project::open(root).unwrap();
    (dir, project)
}

fn legal(text: &str, spans: Value) -> Value {
    json!([{ "id": "legal", "type": "text", "text": text, "spans": spans }])
}

fn terms() -> Value {
    json!({ "terms": { "link": true, "style": { "color": "{link}", "underline": true } } })
}

fn home(p: &Project) -> (ResolvedScreen, Vec<Diagnostic>) {
    resolve_screen(p, "home").unwrap()
}

fn text(screen: &ResolvedScreen) -> &ResolvedText {
    let all = screen.walk();
    all.iter().find_map(|(n, _)| n.text.as_ref()).unwrap()
}

fn codes(p: &Project) -> Vec<String> {
    let found = validate_project(p).into_iter().map(|d| d.code);
    found
        .filter(|c| c.starts_with("span") || c.starts_with("a11y-link") || c.starts_with("bad"))
        .collect()
}

fn a11y(p: &Project, code: &str) -> Vec<String> {
    let found = check_screen_in(p, &home(p).0).into_iter();
    found
        .filter(|d| d.code == code)
        .map(|d| d.message)
        .collect()
}

#[test]
fn a_span_has_its_own_look_and_the_rest_of_the_layers() {
    let spans = json!({
        "b": { "style": { "fontWeight": 700 } },
        "i": { "style": { "fontStyle": "italic", "color": "#0000cc" } },
        "code": { "style": { "typography": "{code}" } }
    });
    let (_dir, p) = project(legal("a <b>b <i>c</i></b> <code>d</code>", spans), &[]);
    let (screen, diags) = home(&p);
    assert!(diags.is_empty(), "{diags:?}");
    let t = text(&screen);
    assert_eq!(t.content, "a b c d");
    let runs = t.runs();
    let runs: Vec<_> = runs
        .iter()
        .map(|r| (r.text, r.font_weight, r.font_size, r.color.to_hex()))
        .collect();
    let black = "#000000".to_owned();
    assert_eq!(
        runs,
        [
            ("a ", 400.0, 16.0, black.clone()),
            ("b ", 700.0, 16.0, black.clone()),
            ("c", 700.0, 16.0, "#0000cc".into()),
            (" ", 400.0, 16.0, black.clone()),
            ("d", 500.0, 12.0, black),
        ]
    );
    assert_eq!(t.spans[2].font_family, "Menlo");

    let (large, _) = resolve_screen_scaled(
        &p,
        "home",
        None,
        &Default::default(),
        None,
        2.0,
        &EstimateMeasurer,
    )
    .unwrap();
    assert_eq!(text(&large).spans[2].font_size, 24.0);
}

#[test]
fn marks_need_a_partner_and_a_use() {
    let (_dir, p) = project(legal("a <terms>b", terms()), &[]);
    assert_eq!(codes(&p), ["span-mark"]);
    let (_dir, p) = project(legal("a b", terms()), &[]);
    assert_eq!(codes(&p), ["span-unused"]);
    let (_dir, p) = project(legal("a < b", json!({ "1 2": {} })), &[]);
    assert_eq!(codes(&p), ["bad-value"]);
    let frame = json!([{ "id": "f", "type": "frame", "width": 9, "height": 9, "spans": terms() }]);
    let (_dir, p) = project(frame, &[]);
    assert_eq!(codes(&p), ["bad-field"]);
}

#[test]
fn a_translation_puts_the_marks_where_it_wants() {
    let en = json!({ "@@locale": "en", "legal": "Agree to the <terms>Terms</terms> now" });
    let de = json!({ "@@locale": "de", "legal": "Den <terms>AGB</terms> jetzt zustimmen" });
    let fr = json!({ "@@locale": "fr", "legal": "Acceptez les conditions" });
    let files = [
        ("strings/en.arb", en),
        ("strings/de.arb", de),
        ("strings/fr.arb", fr),
    ];
    let (_dir, mut p) = project(legal("{strings.legal}", terms()), &files);
    let shown = |locale: &str| {
        let modes = Default::default();
        let r = resolve_screen_locale(&p, "home", None, &modes, Some(locale), &EstimateMeasurer);
        let (screen, diags) = r.unwrap();
        assert!(diags.is_empty(), "{diags:?}");
        let t = text(&screen).clone();
        (t.content, t.spans.first().map(|s| s.text.clone()))
    };
    assert_eq!(
        shown("de"),
        ("Den AGB jetzt zustimmen".into(), Some("AGB".into()))
    );
    // The test language changes the words and not the marks.
    let (content, term) = shown("en-XA");
    assert_eq!(term.as_deref(), Some("Ţéŕmš"));
    assert!(!content.contains('<'), "{content}");

    let left_out: Vec<_> = validate_project(&p)
        .into_iter()
        .filter(|d| d.code == "span-untranslated")
        .collect();
    assert_eq!(left_out.len(), 1, "{left_out:?}");
    assert_eq!(left_out[0].locale.as_deref(), Some("fr"));
    let fixed = [("legal".to_owned(), Some("Les <terms>conditions".to_owned()))];
    set_strings(&mut p, Some("fr"), &fixed.into(), &Default::default()).unwrap();
    assert_eq!(codes(&p), ["span-untranslated"]);
}

#[test]
fn a_link_is_read_after_its_text() {
    let (_dir, p) = project(legal("Agree to the <terms>Terms</terms>", terms()), &[]);
    let (screen, _) = home(&p);
    let read = accessibility_tree(&screen);
    let read: Vec<_> = read
        .iter()
        .map(|e| (e.node.as_str(), e.role, e.name.as_str()))
        .collect();
    assert_eq!(
        read,
        [
            ("legal", Role::Text, "Agree to the Terms"),
            ("legal/terms", Role::Link, "Terms")
        ]
    );
}

#[test]
fn links_have_checks_of_their_own() {
    let text = "Agree to the <terms>Terms</terms>";
    let look = |style: Value| json!({ "terms": { "link": true, "style": style } });
    let warned = |spans: Value| {
        let (_dir, p) = project(legal(text, spans), &[]);
        a11y(&p, "a11y-link-color").len()
    };
    assert_eq!(warned(look(json!({ "color": "{link}" }))), 1);
    assert_eq!(warned(look(json!({}))), 1);
    assert_eq!(warned(look(json!({ "underline": true }))), 0);
    assert_eq!(warned(look(json!({ "fontWeight": 700 }))), 0);
    assert_eq!(
        warned(json!({ "terms": { "style": { "color": "{link}" } } })),
        0
    );
    // Nothing around it to tell it from.
    let (_dir, p) = project(
        legal("<terms>Terms</terms>", look(json!({ "color": "{link}" }))),
        &[],
    );
    assert!(a11y(&p, "a11y-link-color").is_empty());
    let (_dir, p) = project(legal("Terms: <terms></terms>", terms()), &[]);
    assert_eq!(a11y(&p, "a11y-name").len(), 1);

    let mut inside = legal(text, terms());
    inside =
        json!([{ "id": "b", "type": "frame", "a11y": { "role": "button" }, "children": inside }]);
    let (_dir, p) = project(inside, &[]);
    assert_eq!(a11y(&p, "a11y-link-nested").len(), 1);
    assert_eq!(accessibility_tree(&home(&p).0).len(), 1);
}

#[test]
fn contrast_is_checked_for_each_look() {
    let pale = json!({ "p": { "style": { "color": "#cccccc" } } });
    let (_dir, p) = project(legal("a <p>b</p> <p>c</p>", pale.clone()), &[]);
    let found = a11y(&p, "a11y-contrast");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("`<p>` text contrast is 1."),
        "{found:?}"
    );
    // A look nobody sees is not checked.
    let mut all = legal(
        "<p>b</p>",
        json!({ "p": { "style": { "color": "#000000" } } }),
    );
    all[0]["style"] = json!({ "color": "#cccccc" });
    let (_dir, p) = project(all, &[]);
    assert!(a11y(&p, "a11y-contrast").is_empty());
}

#[test]
fn a_link_can_have_behavior_and_get_focus() {
    let (_dir, p) = project(legal("The <terms>Terms</terms>", terms()), &[]);
    let mut doc = serde_json::to_value(&p.screens["home"].doc).unwrap();
    doc["behavior"] = json!({ "layers": { "legal/terms": { "action": "Opens the terms" } } });
    write(&p.root, "screens/home.json", doc.clone());
    let there = |p: &Project| {
        let all = validate_project(p);
        !all.iter().any(|d| d.code == "behavior-node")
    };
    assert!(there(&Project::open(&p.root).unwrap()));
    doc["children"][0]["spans"]["terms"]["link"] = json!(false);
    write(&p.root, "screens/home.json", doc);
    assert!(!there(&Project::open(&p.root).unwrap()));
}

#[test]
fn a_span_is_edited_by_its_path() {
    let (_dir, mut p) = project(legal("The <terms>Terms</terms>", json!({})), &[]);
    let set = |p: &mut Project, field: &str, value: Value| {
        set_field(p, "home", "legal", field, value).unwrap();
    };
    assert_eq!(text(&home(&p).0).content, "The <terms>Terms</terms>");
    set(&mut p, "spans.terms.link", json!(true));
    set(&mut p, "spans.terms.style.color", json!("#123456"));
    assert_eq!(text(&home(&p).0).content, "The Terms");
    promote_to_token(
        &mut p,
        "home",
        "legal",
        "spans.terms.style.color",
        "ink",
        None,
    )
    .unwrap();
    let span = |p: &Project, bp: Option<&str>| {
        let modes = Default::default();
        let r = resolve_screen_locale(p, "home", bp, &modes, None, &EstimateMeasurer);
        let span = text(&r.unwrap().0).spans.first().cloned();
        span.map(|s| (s.color.to_hex(), s.underline, s.link))
    };
    assert_eq!(span(&p, None), Some(("#123456".into(), false, true)));

    // A breakpoint changes one part of it, or takes it away.
    let field = "spans.terms.style.underline";
    set_field_at(&mut p, "home", "legal", field, json!(true), Some("md")).unwrap();
    assert_eq!(span(&p, None), Some(("#123456".into(), false, true)));
    assert_eq!(span(&p, Some("md")), Some(("#123456".into(), true, true)));
    set(&mut p, "spans.terms", Value::Null);
    assert_eq!(span(&p, None), None);
}

#[test]
fn a_component_takes_marked_text_and_changes_the_look() {
    let button = json!({
        "format": "screens/0", "id": "note", "name": "Note",
        "props": { "text": { "type": "string", "default": "See <a>this</a>" } },
        "states": { "hover": { "overrides": { "words": { "spans": { "a": { "style": { "underline": true } } } } } } },
        "root": { "id": "root", "type": "frame", "children": [
            { "id": "words", "type": "text", "text": "{props.text}",
              "spans": { "a": { "link": true, "style": { "color": "{link}" } } } }
        ] }
    });
    let used = json!([{ "id": "n", "type": "instance", "component": "note", "states": ["hover"],
        "props": { "text": "Read <a>more</a>" } }]);
    let (_dir, p) = project(used, &[("components/note.json", button)]);
    let (screen, diags) = home(&p);
    assert!(diags.is_empty(), "{diags:?}");
    let span = &text(&screen).spans[0];
    assert_eq!(span.text, "more");
    // The state adds to the span and keeps the rest of its style.
    assert_eq!(
        (span.color.to_hex(), span.underline),
        ("#0000cc".into(), true)
    );
    assert_eq!(accessibility_tree(&screen)[1].node, "n/words/a");
}

#[test]
fn a_diff_names_the_span() {
    let (_a, before) = project(legal("The <terms>Terms</terms>", terms()), &[]);
    let mut spans = terms();
    spans["terms"]["style"]["color"] = json!("#111111");
    let (_b, after) = project(legal("<terms>The Terms</terms>", spans), &[]);
    let changes = compare(&home(&before).0, &home(&after).0);
    let changes = serde_json::to_string(&changes).unwrap();
    assert!(
        changes.contains(r#""field":"spans.terms","before":"Terms","after":"The Terms""#),
        "{changes}"
    );
    assert!(
        changes.contains(r#""field":"spans.terms.style.color""#),
        "{changes}"
    );
    assert!(!changes.contains(r#""field":"text""#), "{changes}");
}

#[test]
fn svg_keeps_the_looks() {
    let (_dir, p) = project(legal("The <terms>Terms & more</terms>", terms()), &[]);
    let svg = export_screen(&home(&p).0, &EstimateMeasurer, &p.root);
    let part = r##">The <tspan fill="#0000cc" text-decoration="underline">Terms &amp; more</tspan></tspan></text>"##;
    assert!(svg.contains(part), "{svg}");
}

fn words(words: &str) -> Words<'_> {
    Words {
        words,
        nth: 0,
        locale: None,
    }
}

fn link() -> Option<Span> {
    Some(serde_json::from_value(json!({ "link": true, "style": { "underline": true } })).unwrap())
}

fn stored(p: &Project) -> String {
    p.screens["home"].doc.children[0].text.clone().unwrap()
}

#[test]
fn words_are_marked_and_unmarked() {
    let (_dir, mut p) = project(legal("See the Terms, the Terms", json!({})), &[]);
    let second = Words {
        nth: 1,
        ..words("the Terms")
    };
    let name = add_span(&mut p, "home", "legal", second, None, link(), None).unwrap();
    assert_eq!(name, "the-terms");
    assert_eq!(
        stored(&p),
        "See the Terms, <the-terms>the Terms</the-terms>"
    );
    // Inside another is fine, across its edge is not.
    let bold = add_span(
        &mut p,
        "home",
        "legal",
        words("See the"),
        Some("b"),
        link(),
        None,
    );
    assert_eq!(bold.unwrap(), "b");
    for wrong in ["the</b> Terms", "Nothing", " ", "b", "ee <"] {
        let r = add_span(&mut p, "home", "legal", words(wrong), None, link(), None);
        assert!(r.is_err(), "{wrong}: {r:?}");
    }
    assert!(add_span(&mut p, "home", "legal", words("See"), Some("x"), None, None).is_err());
    remove_span(&mut p, "home", "legal", "b").unwrap();
    remove_span(&mut p, "home", "legal", "the-terms").unwrap();
    assert_eq!(stored(&p), "See the Terms, the Terms");
    assert!(p.screens["home"].doc.children[0].spans.is_empty());
}

#[test]
fn a_strings_marks_go_in_its_files() {
    let files = [
        (
            "strings/en.arb",
            json!({ "@@locale": "en", "legal": "Agree to the Terms" }),
        ),
        (
            "strings/de.arb",
            json!({ "@@locale": "de", "legal": "Den AGB zustimmen", "@legal": { "source_text": "Agree to the Terms" } }),
        ),
    ];
    let (_dir, mut p) = project(legal("{strings.legal}", json!({})), &files);
    let name = add_span(&mut p, "home", "legal", words("Terms"), None, link(), None).unwrap();
    assert_eq!(stored(&p), "{strings.legal}");
    assert_eq!(codes(&p), ["span-untranslated"]);
    let german = Words {
        locale: Some("de"),
        ..words("AGB")
    };
    add_span(&mut p, "home", "legal", german, Some(&name), None, None).unwrap();
    assert!(codes(&p).is_empty());
    let texts = |p: &Project| {
        let all = p.strings.files.values().map(|f| f.texts["legal"].clone());
        all.collect::<Vec<_>>()
    };
    assert_eq!(
        texts(&p),
        [
            "Den <terms>AGB</terms> zustimmen",
            "Agree to the <terms>Terms</terms>"
        ]
    );
    remove_span(&mut p, "home", "legal", "terms").unwrap();
    assert_eq!(texts(&p), ["Den AGB zustimmen", "Agree to the Terms"]);
    // The translation is as up to date as it was.
    assert!(
        !validate_project(&p)
            .iter()
            .any(|d| d.code == "string-stale")
    );
}

#[test]
fn removing_a_link_takes_what_it_did_with_it() {
    let (_dir, p) = project(legal("The <terms>Terms</terms>", terms()), &[]);
    let mut doc = serde_json::to_value(&p.screens["home"].doc).unwrap();
    doc["behavior"] = json!({ "layers": { "legal/terms": { "action": "Opens" } } });
    doc["states"] = json!({ "error": { "focus": "legal/terms", "overrides": {
        "legal": { "text": "No <terms>Terms</terms>", "spans": { "terms": { "style": { "underline": false } } } } } } });
    write(&p.root, "screens/home.json", doc);
    let mut p = Project::open(&p.root).unwrap();
    remove_span(&mut p, "home", "legal", "terms").unwrap();
    let doc = &p.screens["home"].doc;
    assert!(doc.behavior.is_empty());
    assert_eq!(doc.states["error"].focus, None);
    let left = serde_json::to_value(&doc.states["error"].overrides).unwrap();
    assert_eq!(left, json!({ "legal": { "text": "No Terms" } }));
}
