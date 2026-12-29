//! Layers placed by hand on a screen linked to its code, though they fit in
//! rows and columns.

use screens_core::project::Project;
use screens_core::validate::validate_screen;
use serde_json::{Value, json};

/// The warnings' layers and messages, for a screen drawn from code or not.
fn check(from_code: bool, children: Value) -> Vec<(Option<String>, String)> {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("screens")).unwrap();
    let write =
        |file: &str, v: Value| std::fs::write(dir.path().join(file), v.to_string()).unwrap();
    write("App.swift", json!(null));
    write(
        "screens.json",
        json!({ "format": "screens/0", "name": "T", "codeRoot": "." }),
    );
    let mut screen = json!({ "format": "screens/0", "id": "s", "name": "S", "width": 400, "height": 300, "children": children });
    if from_code {
        screen["code"] = json!({ "route": "AppView", "source": "App.swift" });
    }
    write("screens/s.json", screen);
    let project = Project::open(dir.path()).unwrap();
    let found = validate_screen(&project, "s").into_iter();
    found
        .filter(|d| d.code == "fixed-layout")
        .map(|d| (d.node, d.message))
        .collect()
}

fn panel(id: &str, x: f64, y: f64, w: f64, h: f64) -> Value {
    json!({ "id": id, "type": "frame", "x": x, "y": y, "width": w, "height": h })
}

/// `children` in one plain frame, and how it says they fit.
fn in_frame(children: Value) -> Option<String> {
    let frame = json!([{ "id": "box", "type": "frame", "width": 400, "height": 300, "children": children }]);
    let mut found = check(true, frame);
    assert!(found.len() < 2, "{found:?}");
    found.pop().map(|(node, message)| {
        assert_eq!(node.as_deref(), Some("box"));
        let fits = message.split("fit in ").nth(1).unwrap();
        fits.split(';').next().unwrap().to_owned()
    })
}

#[test]
fn panels_placed_on_the_screen_are_found() {
    let window = json!([
        panel("sidebar", 0.0, 0.0, 100.0, 300.0),
        panel("toolbar", 100.0, 0.0, 300.0, 50.0),
        panel("canvas", 100.0, 50.0, 200.0, 250.0),
        panel("inspector", 300.0, 50.0, 100.0, 250.0),
    ]);
    let found = check(true, window.clone());
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, None);
    assert!(
        found[0].1.starts_with(
            "the screen places 4 layers by hand that fit in rows and columns; put them in one frame"
        ),
        "{found:?}"
    );
    // Placing layers freely is fine in a sketch.
    assert_eq!(check(false, window), []);
}

#[test]
fn says_how_the_layers_fit() {
    let two = |a: Value, b: Value| in_frame(json!([a, b]));
    let left = panel("a", 0.0, 0.0, 50.0, 50.0);
    assert_eq!(
        two(left.clone(), panel("b", 60.0, 10.0, 50.0, 50.0)).as_deref(),
        Some("a row")
    );
    assert_eq!(
        two(left.clone(), panel("b", 10.0, 60.0, 50.0, 50.0)).as_deref(),
        Some("a column")
    );
    // Less than a point is rounding.
    assert_eq!(
        two(left.clone(), panel("b", 49.5, 0.0, 50.0, 50.0)).as_deref(),
        Some("a row")
    );
    assert_eq!(two(left, panel("b", 30.0, 30.0, 50.0, 50.0)), None);
}

#[test]
fn lines_and_a_background_do_not_hide_a_row() {
    let row = in_frame(json!([
        { "id": "back", "type": "rect", "width": 200, "height": 50, "fill": "#eeeeee" },
        panel("a", 5.0, 5.0, 50.0, 40.0),
        { "id": "line", "type": "rect", "x": 0, "y": 25, "width": 200, "height": 0.5, "fill": "#000000" },
        panel("b", 60.0, 5.0, 50.0, 40.0),
    ]));
    assert_eq!(row.as_deref(), Some("a row"));
}

#[test]
fn what_is_meant_to_be_placed_is_left_alone() {
    let shape = |id: &str, x: f64| json!({ "id": id, "type": "ellipse", "x": x, "width": 10, "height": 10, "fill": "#000000" });
    assert_eq!(in_frame(json!([shape("a", 0.0), shape("b", 20.0)])), None);
    let hidden =
        json!({ "id": "b", "type": "frame", "x": 60, "width": 50, "height": 50, "visible": false });
    assert_eq!(
        in_frame(json!([panel("a", 0.0, 0.0, 50.0, 50.0), hidden])),
        None
    );
    // Something drawn beside the page.
    let page = panel("page", 0.0, 0.0, 200.0, 300.0);
    assert_eq!(
        check(true, json!([page, shape("a", 220.0), shape("b", 240.0)])),
        []
    );
    // A picture, and a frame that has auto layout.
    let kids = json!([
        panel("a", 0.0, 0.0, 50.0, 50.0),
        panel("b", 60.0, 0.0, 50.0, 50.0)
    ]);
    let picture = json!([{ "id": "p", "type": "frame", "width": 200, "height": 100, "a11y": { "role": "image", "label": "A chart" }, "children": kids }]);
    assert_eq!(check(true, picture), []);
    let stack =
        json!([{ "id": "p", "type": "frame", "layout": { "direction": "row" }, "children": kids }]);
    assert_eq!(check(true, stack), []);
}
