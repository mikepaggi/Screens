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
/// breakpoint `md` at 600, after merging `extra` into it.
fn check(children: Value, extra: Value) -> Vec<Diagnostic> {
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
        &json!({ "format": "screens/0", "name": "Fit" }),
    );
    write_json(
        "tokens/t.tokens.json",
        &json!({ "breakpoint": { "$type": "dimension", "md": { "$value": { "value": 600, "unit": "px" } } } }),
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

    let project = Project::open(dir.path()).unwrap();
    let fonts = SkiaRasterRenderer::for_project(dir.path());
    let mut found = validate_project_with(&project, &fonts);
    let errors: Vec<_> = found
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
    found.retain(|d| d.code.starts_with("text-"));
    found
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
    assert_eq!(
        at(0.0, 400.0),
        ["the text is outside the screen, which cuts it off"]
    );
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
