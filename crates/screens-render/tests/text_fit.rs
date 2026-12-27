//! Warnings for text that does not fit. The test font's characters are all
//! boxes 1em wide, with ink from 0.1em to 0.9em across and 0.7em tall, so text
//! at 10 points is 10 points per character and 10 per line.

use screens_core::Diagnostic;
use screens_core::model::Severity;
use screens_core::project::Project;
use screens_core::validate::validate_project_with;
use screens_render::SkiaRasterRenderer;
use serde_json::{Map, Value, json};

const FONT: &[u8] = include_bytes!("fixtures/ScreensTest.ttf");

/// The fit warnings of a project of one screen, 400 by 300 with the
/// breakpoints `md` at 600 and `lg` at 1000, after merging `extra` into it.
fn check(children: Value, extra: Value) -> Vec<Diagnostic> {
    check_in("en", children, extra)
}

/// [`check`] for a project whose source language is `locale`.
fn check_in(locale: &str, children: Value, extra: Value) -> Vec<Diagnostic> {
    check_with(locale, &[], children, extra)
}

/// [`check_in`] with the string `hi` in each of `languages`.
fn check_with(
    locale: &str,
    languages: &[(&str, &str)],
    children: Value,
    extra: Value,
) -> Vec<Diagnostic> {
    let files: Vec<(String, Value)> = languages
        .iter()
        .map(|(l, hi)| {
            (
                format!("strings/{l}.arb"),
                json!({ "@@locale": l, "hi": hi }),
            )
        })
        .collect();
    check_files(locale, &files, children, extra)
}

/// [`check_in`] with more files in the project.
fn check_files(
    locale: &str,
    files: &[(String, Value)],
    children: Value,
    extra: Value,
) -> Vec<Diagnostic> {
    let mut found = check_all(locale, files, children, extra);
    found.retain(|d| d.code.starts_with("text-") || d.code == "screen-overflow");
    found
}

/// Every warning of a project like the one [`check_files`] makes.
fn check_all(
    locale: &str,
    files: &[(String, Value)],
    children: Value,
    extra: Value,
) -> Vec<Diagnostic> {
    let dir = tempfile::tempdir().unwrap();
    let write = |path: &str, bytes: &[u8]| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    };
    let write_json = |path: &str, v: &Value| write(path, v.to_string().as_bytes());
    write("assets/ScreensTest.ttf", FONT);
    write_json(
        "screens.json",
        &json!({ "format": "screens/0", "name": "Fit", "sourceLocale": locale }),
    );
    write_json(
        "tokens/t.tokens.json",
        &json!({ "breakpoint": { "$type": "dimension", "md": { "$value": { "value": 600, "unit": "px" } }, "lg": { "$value": { "value": 1000, "unit": "px" } } } }),
    );
    write_json(
        "components/tag.json",
        &json!({
            "format": "screens/0", "id": "tag", "name": "Tag",
            "props": { "label": { "type": "string" } },
            "root": {
                "id": "root", "type": "frame", "width": 60, "height": 20,
                "layout": { "direction": "row" },
                "children": [text("label", "{props.label}", json!({}))]
            }
        }),
    );
    let mut screen = json!({
        "format": "screens/0", "id": "s", "name": "S",
        "width": 400, "height": 300, "children": children
    });
    let fields = screen.as_object_mut().unwrap();
    fields.extend(extra.as_object().cloned().unwrap_or_default());
    write_json("screens/s.json", &screen);
    for (path, file) in files {
        write_json(path, file);
    }

    let project = Project::open(dir.path()).unwrap();
    let fonts = SkiaRasterRenderer::for_project(dir.path());
    let found = validate_project_with(&project, &fonts);
    let errors: Vec<_> = found
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
    found
}

/// The layer, breakpoint and state of each warning about text at 200%.
fn at_200(children: Value, extra: Value) -> Vec<(String, Option<String>, Option<String>)> {
    let found = check_all("en", &[], children, extra).into_iter();
    let large = found.filter(|d| d.code == "a11y-text-scale");
    large
        .map(|d| {
            assert!(d.message.starts_with("with text at 200%, "), "{d:?}");
            (d.node.unwrap(), d.breakpoint, d.state)
        })
        .collect()
}

fn text(id: &str, content: &str, fields: Value) -> Value {
    let mut node = json!({
        "id": id, "type": "text", "text": content,
        "style": { "fontFamily": "Screens Test", "fontSize": 10, "lineHeight": 1 }
    });
    let map: &mut Map<String, Value> = node.as_object_mut().unwrap();
    map.extend(fields.as_object().cloned().unwrap_or_default());
    node
}

fn frame(id: &str, w: f64, h: f64, children: Value) -> Value {
    json!({ "id": id, "type": "frame", "width": w, "height": h, "children": children })
}

/// Code and layer of each warning in the base design.
fn found(children: Value) -> Vec<(String, String)> {
    let found = check(children, json!({}));
    assert!(found.iter().all(|d| d.breakpoint.is_none()), "{found:#?}");
    let pair = |d: Diagnostic| (d.code, d.node.unwrap());
    found.into_iter().map(pair).collect()
}

fn one(code: &str, node: &str) -> Vec<(String, String)> {
    vec![(code.into(), node.into())]
}

#[test]
fn text_that_fits_has_no_warnings() {
    let column = json!({
        "id": "column", "type": "frame", "width": 100,
        "layout": { "direction": "column" },
        "children": [
            text("wraps", "some words that wrap", json!({ "width": "fill" })),
            text("hugs", "more words that wrap", json!({})),
            text("exact", "ten letter", json!({ "width": 100, "height": 10 })),
            text("hyphen", "well-known-name", json!({ "width": 60 })),
            text("empty", "", json!({ "height": 0 })),
            { "id": "tag", "type": "instance", "component": "tag", "props": { "label": "Sixsix" } }
        ]
    });
    assert_eq!(found(json!([column])), []);
}

#[test]
fn a_label_wider_than_its_frame_is_clipped() {
    let label = || json!([text("label", "ten letter", json!({}))]);
    let d = check(json!([frame("box", 60.0, 20.0, label())]), json!({}));
    assert_eq!(d.len(), 1, "{d:#?}");
    assert_eq!(d[0].code, "text-clipped");
    assert_eq!(d[0].severity, Severity::Warning);
    assert_eq!(d[0].file.as_deref(), Some("screens/s.json"));
    assert_eq!(
        d[0].message,
        "part of the text is outside `box`, which cuts it off"
    );

    let mut open = frame("box", 60.0, 20.0, label());
    open["clip"] = json!(false);
    assert_eq!(found(json!([open.clone()])), []);
    // A frame further out clips too.
    assert_eq!(
        found(json!([frame("outer", 80.0, 40.0, json!([open]))])),
        one("text-clipped", "label")
    );
}

#[test]
fn text_past_the_edge_of_the_screen_is_clipped() {
    let at = |x: f64, y: f64| {
        let d = check(
            json!([text("t", "word", json!({ "x": x, "y": y }))]),
            json!({}),
        );
        d.into_iter().map(|d| d.message).collect::<Vec<_>>()
    };
    assert_eq!(at(360.0, 290.0), [""; 0]);
    let part = "part of the text is outside the screen, which cuts it off";
    assert_eq!(at(370.0, 0.0), [part]);
    assert_eq!(at(-10.0, 0.0), [part]);
    let all = "the text is outside the screen, which cuts it off";
    assert_eq!(at(400.0, 0.0), [all]);
    assert_eq!(at(0.0, -20.0), [all]);
    // Only the space around the letters is outside, or less than a point.
    assert_eq!(at(361.5, 0.0), [""; 0]);
}

#[test]
fn where_the_letters_are_counts_not_the_box() {
    let boxed = |align: &str| {
        let mut t = text("t", "word", json!({ "width": 100 }));
        t["style"]["align"] = json!(align);
        found(json!([frame("box", 60.0, 20.0, json!([t]))]))
    };
    assert_eq!(boxed("start"), []);
    assert_eq!(boxed("end"), one("text-clipped", "t"));
}

#[test]
fn lines_that_do_not_fit_the_height_overflow() {
    let three = |h: f64| {
        text(
            "t",
            "one two three",
            json!({ "width": 50, "height": h, "y": 20 }),
        )
    };
    let d = check(json!([three(10.0)]), json!({}));
    assert_eq!(d.len(), 1, "{d:#?}");
    assert_eq!(d[0].code, "text-overflow");
    assert_eq!(d[0].message, "text takes 50x30pt but its box is 50x10pt");
    assert_eq!(found(json!([three(30.0)])), []);
    // Sizes are rounded, so a fraction of a point is not a problem.
    assert_eq!(found(json!([three(29.5)])), []);
    // Lines the text has itself count too.
    assert_eq!(
        found(json!([text("t", "a\nb", json!({ "height": 10 }))])),
        one("text-overflow", "t")
    );
}

#[test]
fn a_word_wider_than_its_box_is_broken() {
    let d = check(
        json!([text("t", "Die Straßenbahn fährt", json!({ "width": 60 }))]),
        json!({}),
    );
    assert_eq!(d.len(), 1, "{d:#?}");
    assert_eq!(d[0].code, "text-broken-word");
    assert!(
        d[0].message.starts_with("`Straßenbahn` is split"),
        "{}",
        d[0].message
    );
    // Too wide by one letter, and then not.
    let word = |width: f64| found(json!([text("t", "Word", json!({ "width": width }))]));
    assert_eq!(word(39.0), one("text-broken-word", "t"));
    assert_eq!(word(40.0), []);
    // Japanese wraps between letters, which breaks no word.
    let japanese = json!([text("t", "設定を変更する", json!({ "width": 30 }))]);
    assert_eq!(found(japanese), []);
}

#[test]
fn one_cause_gives_one_warning() {
    // The narrow box breaks the word, and that alone makes it two lines.
    let word = text("t", "tenletters", json!({ "width": 60, "height": 10 }));
    assert_eq!(found(json!([word])), one("text-broken-word", "t"));

    // Making the text's box taller also solves the clipping.
    let tall = text("t", "one two three", json!({ "width": 50, "height": 10 }));
    let d = check(json!([frame("box", 50.0, 10.0, json!([tall]))]), json!({}));
    assert_eq!(d.len(), 1, "{d:#?}");
    assert_eq!(d[0].code, "text-overflow");
    assert!(d[0].message.ends_with("part of it is cut off"));

    // Two causes give two: the box is outside the frame as well.
    let both = text(
        "t",
        "one two three",
        json!({ "x": 30, "width": 50, "height": 10 }),
    );
    let codes: Vec<_> = found(json!([frame("box", 50.0, 10.0, json!([both]))]))
        .into_iter()
        .map(|(code, _)| code)
        .collect();
    assert_eq!(codes, ["text-overflow", "text-clipped"]);
}

#[test]
fn text_in_instances_is_checked_with_its_props() {
    let tag = |id: &str, y: f64, label: &str| json!({ "id": id, "type": "instance", "component": "tag", "y": y, "props": { "label": label } });
    assert_eq!(
        found(json!([
            tag("short", 0.0, "Short"),
            tag("long", 40.0, "Much longer")
        ])),
        one("text-clipped", "long/label")
    );
}

#[test]
fn layers_nobody_sees_are_skipped() {
    let hidden = |fields: Value| {
        found(json!([{
            "id": "box", "type": "frame", "width": 60, "height": 20,
            "visible": fields["visible"].as_bool().unwrap_or(true),
            "opacity": fields["opacity"].as_f64().unwrap_or(1.0),
            "children": [text("t", "ten letter", json!({}))]
        }]))
    };
    assert_eq!(hidden(json!({})), one("text-clipped", "t"));
    assert_eq!(hidden(json!({ "visible": false })), []);
    assert_eq!(hidden(json!({ "opacity": 0 })), []);
}

#[test]
fn breakpoints_report_only_what_the_base_does_not() {
    let children = json!([
        frame(
            "a",
            60.0,
            20.0,
            json!([text("both", "ten letter", json!({}))])
        ),
        frame(
            "b",
            100.0,
            20.0,
            json!([text("wide", "ten letter", json!({}))])
        ),
        text(
            "tall",
            "one two three",
            json!({ "y": 40, "width": 50, "height": 10 })
        ),
    ]);
    // `tall` has other numbers in its message at `md`, and is the same problem.
    let extra = json!({ "breakpoints": { "md": { "width": 600, "overrides": {
        "b": { "width": 60 },
        "tall": { "width": 60 }
    } } } });
    let d = check(children, extra);
    let d: Vec<_> = d
        .iter()
        .map(|d| (d.node.as_deref().unwrap(), d.breakpoint.as_deref()))
        .collect();
    assert_eq!(d, [("both", None), ("tall", None), ("wide", Some("md"))]);
}

/// Ten texts 40 points apart, on a screen 300 tall: the last three are below.
fn long_page() -> Vec<Value> {
    (0..10)
        .map(|i| text(&format!("t{i}"), "word", json!({ "y": i * 40 })))
        .collect()
}

#[test]
fn a_long_page_gets_one_warning() {
    let mut page = long_page();
    let d = check(json!(page), json!({}));
    assert_eq!(d.len(), 1, "{d:#?}");
    assert_eq!(d[0].code, "screen-overflow");
    assert_eq!(d[0].severity, Severity::Warning);
    assert_eq!(d[0].node.as_deref(), Some("t8"));
    assert_eq!(
        d[0].message,
        "2 texts are cut off by the bottom of the screen at 300pt, starting with `t8`; to show all text, make the screen at least 370pt tall"
    );
    // Doing what it says solves it.
    assert_eq!(check(json!(page), json!({ "height": 370 })), []);

    // Texts with problems of their own are still reported, wherever they are.
    let label = |id: &str| json!([text(id, "ten letter", json!({}))]);
    for (id, y) in [("in", 10.0), ("low", 340.0)] {
        let mut clip = frame(&format!("clip-{id}"), 60.0, 20.0, label(id));
        clip["x"] = json!(100);
        clip["y"] = json!(y);
        page.push(clip);
    }
    page.push(text("side", "word", json!({ "x": 380, "y": 340 })));
    page.push(text(
        "word",
        "tenletters",
        json!({ "x": 200, "y": 340, "width": 60 }),
    ));
    page.push(text(
        "lines",
        "a\nb",
        json!({ "x": 300, "y": 340, "height": 10 }),
    ));
    let found = found(json!(page));
    let expected = [
        ("text-clipped", "in"),
        ("text-clipped", "low"),
        ("text-clipped", "side"),
        ("text-broken-word", "word"),
        ("text-overflow", "lines"),
        ("screen-overflow", "t8"),
    ];
    assert_eq!(found, expected.map(|(c, n)| (c.to_owned(), n.to_owned())));
}

#[test]
fn text_the_bottom_edge_cuts_through_is_named() {
    let mut page = long_page();
    page.push(text("cut", "word", json!({ "y": 296 })));
    let d = check(json!(page), json!({}));
    assert_eq!(d.len(), 1, "{d:#?}");
    assert_eq!(d[0].node.as_deref(), Some("cut"));
    assert!(d[0].message.contains("3 texts are"), "{}", d[0].message);
    assert!(
        d[0].message.contains("cutting through `cut`;"),
        "{}",
        d[0].message
    );
    // Only the space under the letters is past the edge.
    assert_eq!(found(json!([text("t", "word", json!({ "y": 291.5 }))])), []);
}

#[test]
fn a_frame_that_fills_the_screen_counts_as_the_screen() {
    let page = frame("page", 400.0, 300.0, json!(long_page()));
    let d = check(json!([page]), json!({}));
    assert_eq!(d.len(), 1, "{d:#?}");
    assert_eq!(d[0].code, "screen-overflow");
    assert!(
        d[0].message
            .ends_with("make the screen and `page` at least 370pt tall"),
        "{}",
        d[0].message
    );
    // A smaller frame clips as usual, and what it hides is not below the screen.
    let part = frame("part", 400.0, 200.0, json!(long_page()));
    let codes: Vec<_> = found(json!([part])).into_iter().map(|(c, _)| c).collect();
    assert_eq!(codes, ["text-clipped"; 5]);
}

#[test]
fn a_long_page_is_reported_at_one_breakpoint_at_most() {
    let screen = |height: f64, md: f64, lg: f64| {
        let extra = json!({ "height": height, "breakpoints": {
            "lg": { "width": 1000, "height": lg },
            "md": { "width": 600, "height": md, "overrides": { "t8": { "visible": false } } }
        } });
        let d = check(json!(long_page()), extra);
        d.into_iter()
            .map(|d| (d.code, d.breakpoint))
            .collect::<Vec<_>>()
    };
    let one = |bp: Option<&str>| vec![("screen-overflow".to_owned(), bp.map(str::to_owned))];
    assert_eq!(screen(300.0, 300.0, 300.0), one(None));
    assert_eq!(screen(400.0, 300.0, 200.0), one(Some("md")));
    assert_eq!(screen(400.0, 400.0, 200.0), one(Some("lg")));
    assert_eq!(screen(400.0, 400.0, 400.0), []);
}

#[test]
fn right_to_left_text_is_checked_where_it_is_drawn() {
    let boxed = |locale: &str, align: &str| {
        let mut t = text("t", "word", json!({ "width": 100 }));
        t["style"]["align"] = json!(align);
        let d = check_in(
            locale,
            json!([frame("box", 60.0, 20.0, json!([t]))]),
            json!({}),
        );
        d.len()
    };
    // Lines start at the right, outside the frame.
    assert_eq!([boxed("en", "start"), boxed("en", "end")], [0, 1]);
    assert_eq!([boxed("ar", "start"), boxed("ar", "end")], [1, 0]);

    // Letters are drawn 1 point further left than they are laid out, so these
    // end half a point past the edge of the screen, and not 1.5 points.
    let hug = |x: f64| {
        let label = text("t", "word", json!({ "x": x }));
        check_in("ar", json!([label]), json!({})).len()
    };
    assert_eq!([hug(0.0), hug(361.5), hug(363.0)], [0, 0, 1]);
}

/// Code, layer, breakpoint and language of each warning for a screen with the
/// text `{strings.hi}`, "Word" in English, 60 points wide unless `node` says
/// otherwise.
fn translated(node: Value, texts: &[(&str, &str)], extra: Value) -> Vec<String> {
    let mut fields = json!({ "width": 60 });
    let map = fields.as_object_mut().unwrap();
    map.extend(node.as_object().cloned().unwrap());
    let mut files = vec![("en", "Word")];
    files.extend(texts);
    let d = check_with(
        "en",
        &files,
        json!([text("t", "{strings.hi}", fields)]),
        extra,
    );
    d.into_iter()
        .map(|d| {
            let at = d.breakpoint.map(|b| format!(" @{b}")).unwrap_or_default();
            let locale = d.locale.as_deref().unwrap_or("source");
            format!("{} {}{at} {locale}", d.code, d.node.unwrap())
        })
        .collect()
}

#[test]
fn every_language_is_checked() {
    let long = "Longerword";
    assert_eq!(
        translated(json!({}), &[("de", long), ("fr", "Mot")], json!({})),
        ["text-broken-word t de"]
    );
    // Not again for a variant that shows the same text, but for one of its own.
    assert_eq!(
        translated(json!({}), &[("de", long), ("de-AT", long)], json!({})),
        ["text-broken-word t de"]
    );
    assert_eq!(
        translated(json!({}), &[("de", "Wort"), ("de-AT", long)], json!({})),
        ["text-broken-word t de-AT"]
    );
    // What the source language shows too is reported for it alone.
    assert_eq!(
        translated(json!({ "width": 30 }), &[("de", long)], json!({})),
        ["text-broken-word t source"]
    );
}

#[test]
fn languages_are_checked_at_every_breakpoint() {
    let md = |width: f64| json!({ "breakpoints": { "md": { "width": 600, "overrides": { "t": { "width": width } } } } });
    let de = [("de", "Longerword")];
    assert_eq!(
        translated(json!({ "width": 100 }), &de, md(60.0)),
        ["text-broken-word t @md de"]
    );
    // Once when the base design has it too.
    assert_eq!(
        translated(json!({}), &de, md(50.0)),
        ["text-broken-word t de"]
    );
    // English breaks at `md` only, German in the base design as well.
    assert_eq!(
        translated(json!({}), &de, md(30.0)),
        ["text-broken-word t @md source", "text-broken-word t de"]
    );
}

#[test]
fn right_to_left_languages_are_checked_mirrored() {
    // The English starts at the left of a box that sticks out at the right.
    let d = check_with(
        "en",
        &[("en", "Word"), ("ar", "Word")],
        json!([frame(
            "box",
            60.0,
            20.0,
            json!([text("t", "{strings.hi}", json!({ "width": 100 }))])
        )]),
        json!({}),
    );
    assert_eq!(d.len(), 1, "{d:#?}");
    assert_eq!(d[0].locale.as_deref(), Some("ar"));
    assert!(d[0].to_string().contains(" (language: ar): "), "{}", d[0]);
}

#[test]
fn a_long_page_is_reported_for_the_source_language_alone() {
    let check = |height: f64| {
        let extra = json!({ "height": height });
        let words = [("en", "Word"), ("de", "Lang lang lang")];
        let t = text("t", "{strings.hi}", json!({ "width": 40, "y": 30 }));
        let d = check_with("en", &words, json!([t]), extra);
        d.into_iter()
            .map(|d| (d.code, d.locale))
            .collect::<Vec<_>>()
    };
    let one =
        |locale: Option<&str>| vec![("screen-overflow".to_owned(), locale.map(str::to_owned))];
    assert_eq!(check(35.0), one(None));
    assert_eq!(check(45.0), one(Some("de")));
    assert_eq!(check(60.0), []);
}

#[test]
fn a_language_is_compared_in_the_modes_the_screen_is_set_to() {
    let size = |px: f64| json!({ "type": { "$type": "dimension", "t": { "$value": { "value": px, "unit": "px" } } } });
    let check = |de: &str| {
        let files = [
            ("strings/en.arb", json!({ "@@locale": "en", "hi": "Word" })),
            ("strings/de.arb", json!({ "@@locale": "de", "hi": de })),
            ("tokens/base.tokens.json", size(10.0)),
            ("tokens/large.tokens.json", size(20.0)),
            (
                "tokens/app.resolver.json",
                json!({
                    "version": "2025.10",
                    "sets": { "base": { "sources": [{ "$ref": "base.tokens.json" }, { "$ref": "t.tokens.json" }] } },
                    "modifiers": { "size": {
                        "contexts": { "normal": [], "large": [{ "$ref": "large.tokens.json" }] },
                        "default": "normal"
                    } },
                    "resolutionOrder": [{ "$ref": "#/sets/base" }, { "$ref": "#/modifiers/size" }]
                }),
            ),
        ]
        .map(|(path, file)| (path.to_owned(), file));
        let mut t = text("t", "{strings.hi}", json!({ "width": 60 }));
        t["style"]["fontSize"] = json!("{type.t}");
        let d = check_files("en", &files, json!([t]), json!({}));
        d.into_iter()
            .map(|d| (d.modes.get("size").cloned(), d.locale))
            .collect::<Vec<_>>()
    };
    // English breaks in large text only, so German in normal text is news.
    let large = || (Some("large".to_owned()), None);
    assert_eq!(check("Wort"), [large()]);
    assert_eq!(
        check("Longerword"),
        [large(), (None, Some("de".to_owned()))]
    );
}

/// A frame around a text, with 5 points of padding above and below.
fn row(id: &str, height: Value, content: &str) -> Value {
    json!({
        "id": id, "type": "frame", "width": 100, "height": height, "clip": true,
        "layout": { "direction": "row", "wrap": true, "padding": { "top": 5, "bottom": 5 } },
        "children": [text(&format!("{id}-text"), content, json!({}))]
    })
}

#[test]
fn text_cut_off_at_200_percent_is_reported() {
    let children = json!([
        // The line fills what is below the padding. At 200% it needs 25, and its
        // letters, 14 tall, are cut off wherever they are in it.
        row("fixed", json!(15), "abcd"),
        // Two lines at 200%, which the frame grows for.
        row("grows", json!("hug"), "abcdef"),
    ]);
    assert_eq!(
        at_200(children, json!({})),
        [("fixed-text".to_owned(), None, None)]
    );
}

#[test]
fn a_page_that_gets_longer_at_200_percent_is_expected() {
    // Its text ends at 295 of 300, and at 305 when enlarged.
    let last = text("last", "abcd", json!({ "y": 285 }));
    assert_eq!(at_200(json!([last]), json!({})), []);
}

#[test]
fn text_cut_off_as_designed_is_not_reported_again_at_200_percent() {
    let mut cut = row("cut", json!(20), "abcd");
    cut["height"] = json!(8);
    assert_eq!(found(json!([cut])), one("text-clipped", "cut-text"));
    assert_eq!(at_200(json!([cut]), json!({})), []);
}

#[test]
fn text_at_200_percent_is_checked_at_breakpoints_and_in_states() {
    let shorter = json!({ "row": { "height": 15 } });
    let extra = json!({
        "breakpoints": { "md": { "overrides": shorter } },
        "states": { "error": { "announce": "Failed", "overrides": shorter } }
    });
    let found = at_200(json!([row("row", json!("hug"), "abcd")]), extra);
    let some = |s: &str| Some(s.to_owned());
    let node = || "row-text".to_owned();
    assert_eq!(
        found,
        [(node(), some("md"), None), (node(), None, some("error"))]
    );
}
