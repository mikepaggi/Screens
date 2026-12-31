//! Vector paths: SVG path data, anchor edits, and SVG in and out. Combining
//! shapes needs the renderer, so `screens-ffi` tests it.

use screens_core::Project;
use screens_core::display::{DrawOp, display_list};
use screens_core::edit;
use screens_core::model::{FillRule, Node, NodeType};
use screens_core::path::{Anchor, Handle, PathData, PathEdit, Point};
use screens_core::resolve::{
    EstimateMeasurer, Rect, ResolvedScreen, resolve_screen, resolve_screen_locale,
};
use screens_core::svg;
use screens_core::validate::validate_screen;
use serde_json::{Value, json};

fn project_with(children: Value, rules: Value) -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let write = |path: &str, v: Value| {
        std::fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
        std::fs::write(root.join(path), v.to_string()).unwrap();
    };
    write(
        "screens.json",
        json!({ "format": "screens/0", "name": "T", "rules": rules }),
    );
    write(
        "tokens/t.tokens.json",
        json!({
            "color": { "$type": "color", "ink": { "$value": "#112233" }, "red": { "$value": "#ff0000" } },
            "breakpoint": { "$type": "dimension", "md": { "$value": { "value": 700, "unit": "px" } } }
        }),
    );
    write(
        "screens/s.json",
        json!({ "format": "screens/0", "id": "s", "name": "S", "width": 400, "height": 800, "children": children }),
    );
    let project = Project::open(root).unwrap();
    (dir, project)
}

fn resolved(p: &Project) -> ResolvedScreen {
    resolve_screen(p, "s").unwrap().0
}

fn stored(p: &Project, id: &str) -> Value {
    fn find<'a>(nodes: &'a [Node], id: &str) -> Option<&'a Node> {
        nodes
            .iter()
            .find_map(|n| (n.id == id).then_some(n).or_else(|| find(&n.children, id)))
    }
    serde_json::to_value(find(&p.screens["s"].doc.children, id).expect(id)).unwrap()
}

fn rect_of(p: &Project, id: &str) -> Rect {
    let screen = resolved(p);
    screen
        .walk()
        .into_iter()
        .find(|(n, _)| n.id == id)
        .unwrap()
        .0
        .rect
}

fn codes(p: &Project) -> Vec<String> {
    validate_screen(p, "s")
        .into_iter()
        .filter(|d| d.code != "a11y-no-heading")
        .map(|d| d.code.to_string())
        .collect()
}

fn d(s: &str) -> String {
    PathData::parse(s).unwrap().to_d()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.02
}

#[test]
fn reads_every_path_command() {
    assert_eq!(d("M1 2L3 4Z"), "M1 2 L3 4 Z");
    // Relative, shorthand and repeated commands.
    assert_eq!(d("m1,2 3 4 h5v-6l1 1"), "M1 2 L4 6 L9 6 L9 0 L10 1");
    // Numbers can run together.
    assert_eq!(d("M.5.5-1-1e1"), "M0.5 0.5 L-1 -10");
    assert_eq!(
        d("M0 0C0 10 10 10 10 0s10-10 10 0"),
        "M0 0 C0 10 10 10 10 0 C10 -10 20 -10 20 0"
    );
    assert_eq!(d("M0 0Q15 30 30 0"), "M0 0 C10 20 20 20 30 0");
    assert_eq!(
        d("M0 0Q15 30 30 0T60 0"),
        "M0 0 C10 20 20 20 30 0 C40 -20 50 -20 60 0"
    );
    // After `Z`, drawing goes on from the subpath's start.
    assert_eq!(d("M0 0h10v10zl-5 0"), "M0 0 L10 0 L10 10 Z M0 0 L-5 0");
    // A last point on top of the first is the same anchor.
    assert_eq!(d("M0 0L10 0L10 10L0 0Z"), "M0 0 L10 0 L10 10 Z");
}

#[test]
fn arcs_become_curves() {
    let circle = PathData::parse("M0 10A10 10 0 1 1 20 10A10 10 0 1 1 0 10Z").unwrap();
    let b = circle.bounds().unwrap();
    assert!(
        close(b.x, 0.0) && close(b.y, 0.0) && close(b.w, 20.0) && close(b.h, 20.0),
        "{b:?}"
    );
    // Flags without spaces, as minified icons have them.
    let small = PathData::parse("M0 0a5 5 0 0110 0").unwrap();
    let b = small.bounds().unwrap();
    assert!(close(b.y, -5.0) && close(b.h, 5.0), "{b:?}");
    let other = PathData::parse("M0 0a5 5 0 0010 0").unwrap();
    assert!(close(other.bounds().unwrap().y, 0.0));
    // Radii too small to reach grow.
    let b = PathData::parse("M0 0A1 1 0 0 1 10 0").unwrap().bounds();
    assert!(close(b.unwrap().h, 5.0));
}

#[test]
fn bad_path_data_says_where() {
    for (data, part) in [
        ("L1 2", "start with `M`"),
        ("M1 2 L3", "ends in the middle"),
        ("M1 2 L3 x", "`x` at character 9"),
        ("M0 0 X", "`X` is not a path command"),
        ("M0 0 L1e999 0", "out of range"),
        ("M1 2", "draws nothing"),
        ("", "draws nothing"),
        ("M0 0 L1 é", "`é`"),
    ] {
        let e = PathData::parse(data).unwrap_err();
        assert!(e.contains(part), "{data:?}: {e}");
    }
}

#[test]
fn bounds_follow_the_curve_not_its_handles() {
    let b = PathData::parse("M0 0C0 40 30 40 30 0")
        .unwrap()
        .bounds()
        .unwrap();
    assert!(close(b.h, 30.0) && close(b.w, 30.0), "{b:?}");
}

#[test]
fn adding_a_point_keeps_the_shape() {
    let mut p = PathData::parse("M0 0C0 40 30 40 30 0").unwrap();
    let before = p.clone();
    let ids = p.apply(&PathEdit::Insert { x: 15.0, y: 32.0 }).unwrap();
    assert_eq!(ids, [(0, 1)]);
    let a = p.anchor((0, 1)).unwrap();
    assert!(close(a.x, 15.0) && close(a.y, 30.0), "{a:?}");
    assert!(a.is_smooth());
    for x in 0..=30 {
        for y in [5.0, 15.0, 29.0] {
            let q = Point::new(x as f64, y);
            assert!((before.distance(q) - p.distance(q)).abs() < 0.1);
        }
    }
    // The last side of a closed path is one too.
    let mut p = PathData::parse("M0 0H10V10H0Z").unwrap();
    assert_eq!(
        p.apply(&PathEdit::Insert { x: -1.0, y: 5.0 }).unwrap(),
        [(0, 4)]
    );
    assert_eq!(p.to_d(), "M0 0 L10 0 L10 10 L0 10 L0 5 Z");
}

#[test]
fn handles_of_smooth_points_turn_together() {
    let mut p = PathData::parse("M0 0L10 10L20 0").unwrap();
    p.apply(&PathEdit::Smooth {
        points: vec![(0, 1)],
    })
    .unwrap();
    let a = *p.anchor((0, 1)).unwrap();
    assert!(a.is_smooth());
    assert!(close(a.before.unwrap().y, 10.0) && close(a.after.unwrap().y, 10.0));
    let drag = |split| PathEdit::Handle {
        point: (0, 1),
        handle: Handle::Out,
        x: 10.0,
        y: 20.0,
        split,
    };
    let mut both = p.clone();
    both.apply(&drag(false)).unwrap();
    let turned = both.anchor((0, 1)).unwrap().before.unwrap();
    assert!(close(turned.x, 10.0) && turned.y < 10.0, "{turned:?}");
    p.apply(&drag(true)).unwrap();
    assert_eq!(p.anchor((0, 1)).unwrap().before, a.before);
    p.apply(&PathEdit::Corner {
        points: vec![(0, 1)],
    })
    .unwrap();
    assert_eq!(p.to_d(), "M0 0 L10 10 L20 0");
}

#[test]
fn points_delete_and_ends_close() {
    let mut p = PathData::parse("M0 0L10 0L10 10L0 10M50 50L60 60").unwrap();
    p.apply(&PathEdit::Delete {
        points: vec![(0, 1), (1, 0), (0, 1)],
    })
    .unwrap();
    assert_eq!(p.to_d(), "M0 0 L10 10 L0 10");
    p.apply(&PathEdit::Close {
        subpath: 0,
        closed: true,
    })
    .unwrap();
    assert_eq!(p.to_d(), "M0 0 L10 10 L0 10 Z");
    assert!(
        p.apply(&PathEdit::Delete {
            points: vec![(0, 9)]
        })
        .is_err()
    );
}

#[test]
fn quick_strokes_do_not_loop_past_their_points() {
    // Few samples, as from a fast pointer.
    let points: Vec<Point> = [
        (0.0, 37.0),
        (93.0, 19.0),
        (187.0, 56.0),
        (280.0, 0.0),
        (373.0, 75.0),
        (467.0, 19.0),
    ]
    .map(|(x, y)| Point::new(x, y))
    .to_vec();
    // Every way the first points can run, including straight on.
    for n in 3..=points.len() {
        for first_y in [37.0, 19.0, 0.0] {
            let mut pts = points[..n].to_vec();
            pts[0].y = first_y;
            let b = PathData::from_freehand(&pts, 2.0, false).bounds().unwrap();
            let end = pts[n - 1].x;
            assert!(b.x > -5.0 && b.x + b.w < end + 5.0, "{n} {first_y}: {b:?}");
            assert!(b.y > -30.0 && b.y + b.h < 105.0, "{n} {first_y}: {b:?}");
        }
    }
}

#[test]
fn freehand_strokes_get_few_anchors() {
    // Half a circle, drawn with a slightly shaky hand.
    let points: Vec<Point> = (0..=200)
        .map(|i| {
            let t = i as f64 / 200.0 * std::f64::consts::PI;
            let r = 100.0 + if i % 2 == 0 { 0.3 } else { -0.3 };
            Point::new(r * t.cos(), r * t.sin())
        })
        .collect();
    let p = PathData::from_freehand(&points, 2.0, false);
    let anchors = &p.subpaths[0].anchors;
    assert!((2..=6).contains(&anchors.len()), "{}", anchors.len());
    let far = points.iter().map(|q| p.distance(*q)).fold(0.0, f64::max);
    assert!(far <= 2.5, "{far}");
    // Joined ends are one anchor.
    let mut round = points.clone();
    round.extend(points.iter().map(|q| Point::new(-q.x, -q.y)));
    let p = PathData::from_freehand(&round, 2.0, true);
    assert!(p.subpaths[0].closed);
    assert!(p.contains(Point::new(0.0, 0.0), FillRule::Nonzero));
    // Odd input doesn't loop or panic.
    for odd in [
        vec![],
        vec![Point::new(1.0, 1.0)],
        vec![Point::new(1.0, 1.0); 5],
        vec![
            Point::new(0.0, 0.0),
            Point::new(9.0, 0.0),
            Point::new(0.0, 0.0),
        ],
    ] {
        PathData::from_freehand(&odd, 2.0, true);
        PathData::from_freehand(&odd, 2.0, false);
    }
}

#[test]
fn shapes_become_paths_of_the_same_size() {
    let r = Rect {
        x: 10.0,
        y: 20.0,
        w: 100.0,
        h: 40.0,
    };
    let count = |radius, ellipse| {
        let p = PathData::from_shape(r, radius, ellipse);
        let b = p.bounds().unwrap();
        assert!(close(b.x, r.x) && close(b.y, r.y) && close(b.w, r.w) && close(b.h, r.h));
        assert_eq!(PathData::parse(&p.to_d()).unwrap().to_d(), p.to_d());
        p.subpaths[0].anchors.len()
    };
    assert_eq!(count(0.0, false), 4);
    assert_eq!(count(8.0, false), 8);
    // Fully round ends share an anchor on each side.
    assert_eq!(count(99.0, false), 6);
    assert_eq!(count(0.0, true), 4);
}

#[test]
fn a_path_takes_its_size_from_its_data_or_its_box() {
    let (_t, p) = project_with(
        json!([
            { "id": "natural", "type": "path", "x": 5, "y": 6, "d": "M0 0L30 0L30 20Z", "fill": "#000000" },
            { "id": "stretched", "type": "path", "x": 5, "y": 6, "width": 60, "height": 60, "d": "M0 0L30 0L30 20Z", "fill": "#000000" },
            { "id": "row", "type": "frame", "width": 200, "layout": { "direction": "column" }, "children": [
                { "id": "line", "type": "path", "width": "fill", "d": "M0 0H10", "stroke": "#000000" }
            ]}
        ]),
        json!({}),
    );
    assert_eq!(codes(&p), Vec::<String>::new());
    let r = rect_of(&p, "natural");
    assert_eq!((r.x, r.y, r.w, r.h), (5.0, 6.0, 30.0, 20.0));
    let screen = resolved(&p);
    let shown = |id: &str| {
        let (n, _) = screen.walk().into_iter().find(|(n, _)| n.id == id).unwrap();
        n.path.clone().unwrap().data.to_d()
    };
    assert_eq!(shown("stretched"), "M5 6 L65 6 L65 66 Z");
    assert_eq!(shown("line"), "M0 0 L200 0");
}

#[test]
fn clicks_and_contrast_follow_the_shape() {
    let (_t, p) = project_with(
        json!([
            { "id": "under", "type": "rect", "width": 100, "height": 100, "fill": "#ffffff" },
            { "id": "corner", "type": "path", "d": "M0 0L100 0L0 100Z", "fill": "#000000" },
            // Its center is in the box of the dark triangle, but not over it.
            { "id": "t", "type": "text", "x": 70, "y": 80, "text": "Hi", "style": { "color": "#000000" } }
        ]),
        json!({}),
    );
    let screen = resolved(&p);
    assert_eq!(
        edit::hit_test(&screen, 20.0, 20.0, edit::PATH_SLACK).as_deref(),
        Some("corner")
    );
    assert_eq!(
        edit::hit_test(&screen, 60.0, 70.0, edit::PATH_SLACK).as_deref(),
        Some("under")
    );
    assert!(!codes(&p).contains(&"a11y-contrast".to_owned()));
}

#[test]
fn paths_show_past_the_edges_of_the_screen() {
    let line = |id: &str| json!({ "id": id, "type": "path", "x": 380, "y": 10, "d": "M0 0L100 0", "stroke": "#000000" });
    let (_t, p) = project_with(
        json!([
            line("loose"),
            { "id": "page", "type": "frame", "width": 400, "height": 800, "children": [
                { "id": "in-page", "type": "path", "x": 380, "y": 50, "d": "M0 0L100 0", "stroke": "#000000" },
                { "id": "box", "type": "rect", "x": 380, "y": 100, "width": 100, "height": 20, "fill": "#000000" },
                { "id": "card", "type": "frame", "x": 300, "y": 200, "width": 100, "height": 100, "children": [
                    { "id": "in-card", "type": "path", "x": 80, "y": 50, "d": "M0 0L100 0", "stroke": "#000000" }
                ] }
            ] }
        ]),
        json!({}),
    );
    let screen = resolved(&p);
    let list = display_list(&screen);
    let shown: Vec<_> = list
        .beyond_edges()
        .map(|op| match op {
            DrawOp::Path { node, .. } => node.as_str(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(shown, ["loose", "in-page"]);

    // A click picks what shows, and nothing that does not.
    let hit = |y: f64| edit::hit_test(&screen, 450.0, y, edit::PATH_SLACK);
    assert_eq!(hit(10.0).as_deref(), Some("loose"));
    assert_eq!(hit(50.0).as_deref(), Some("in-page"));
    assert_eq!(hit(110.0), None);
    assert_eq!(hit(250.0), None);
}

#[test]
fn an_outline_is_easy_to_pick_over_a_frame() {
    let (_t, p) = project_with(
        json!([
            { "id": "page", "type": "frame", "width": 400, "height": 800, "fill": "#ffffff", "children": [
                { "id": "label", "type": "text", "x": 40, "y": 40, "text": "Hi", "style": { "color": "#000000" } }
            ] },
            { "id": "loop", "type": "path", "x": 10, "y": 10, "d": "M0 0L200 0L200 200L0 200Z", "stroke": "#000000" },
            { "id": "over", "type": "frame", "x": 150, "y": 150, "width": 100, "height": 100, "fill": "#ffffff" }
        ]),
        json!({}),
    );
    let screen = resolved(&p);
    let hit = |x, y, slack| edit::hit_test(&screen, x, y, slack).unwrap();
    // Inside the outline, though it has no fill.
    assert_eq!(hit(120.0, 120.0, 3.0), "loop");
    // A layer inside it, and a frame over it, are still there to pick.
    assert_eq!(hit(45.0, 45.0, 3.0), "label");
    assert_eq!(hit(190.0, 190.0, 3.0), "over");
    // A frame with no fill hides nothing, so a path behind it can be picked,
    // but the frame still wins over other layers there.
    let (_t, p) = project_with(
        json!([
            { "id": "box", "type": "rect", "width": 400, "height": 100, "fill": "#eeeeee" },
            { "id": "behind", "type": "path", "x": 10, "y": 10, "d": "M0 0L200 0L200 200L0 200Z", "stroke": "#000000" },
            { "id": "clear", "type": "frame", "width": 400, "height": 800, "children": [
                { "id": "inner", "type": "frame", "x": 0, "y": 0, "width": 400, "height": 400 },
                { "id": "card", "type": "frame", "x": 150, "y": 150, "width": 100, "height": 100, "fill": "#ffffff" }
            ] }
        ]),
        json!({}),
    );
    let see_through = resolved(&p);
    let through = |x, y| edit::hit_test(&see_through, x, y, 3.0).unwrap();
    assert_eq!(through(100.0, 120.0), "behind");
    assert_eq!(through(190.0, 190.0), "card");
    assert_eq!(through(300.0, 50.0), "inner");
    assert_eq!(through(300.0, 600.0), "clear");
    // Zoomed out, a click near the line is close enough.
    assert_eq!(hit(100.0, 2.0, 3.0), "page");
    assert_eq!(hit(100.0, 2.0, 20.0), "loop");
}

#[test]
fn path_fields_are_checked() {
    let (_t, p) = project_with(
        json!([
            { "id": "a", "type": "path" },
            { "id": "b", "type": "path", "d": "M0 0 Lx" },
            { "id": "c", "type": "rect", "width": 1, "height": 1, "strokeCap": "round" },
            { "id": "d", "type": "path", "d": "M0 0L9 9", "stroke": "{color.ink}", "strokeWidth": 2,
              "a11y": { "role": "image" } }
        ]),
        json!({ "strictTokens": true }),
    );
    let mut found = codes(&p);
    found.sort();
    // The raw stroke width is part of the drawing, so strict tokens allow it.
    assert_eq!(
        found,
        [
            "a11y-image-label",
            "bad-field",
            "bad-value",
            "missing-field"
        ]
    );
}

#[test]
fn drawing_and_editing_a_path() {
    let (_t, mut p) = project_with(
        json!([{ "id": "box", "type": "frame", "x": 100, "y": 100, "width": 200, "height": 200, "children": [] }]),
        json!({}),
    );
    let mut node = Node::new("pen", NodeType::Path);
    node.stroke = Some(screens_core::model::ColorValue("#000000".into()));
    let data = PathData::parse("M120 130L160 130L160 170").unwrap();
    let screen = resolved(&p);
    edit::add_path(&mut p, "s", &screen, Some("box"), None, node, &data, None).unwrap();
    let pen = stored(&p, "pen");
    assert_eq!(
        (&pen["x"], &pen["y"], &pen["d"]),
        (&json!(20.0), &json!(30.0), &json!("M0 0 L40 0 L40 40"))
    );

    // Dragging the first point left moves the corner; the rest stays put.
    let screen = resolved(&p);
    let drag = [PathEdit::Move {
        points: vec![(0, 0)],
        dx: -10.0,
        dy: 0.0,
    }];
    edit::edit_path_at(&mut p, "s", &screen, "pen", &drag, None).unwrap();
    let pen = stored(&p, "pen");
    assert_eq!(
        (&pen["x"], &pen["d"]),
        (&json!(10.0), &json!("M0 0 L50 0 L50 40"))
    );
    assert_eq!(rect_of(&p, "pen").x, 110.0);

    // An edit bakes in a size that stretched the path.
    edit::set_field(&mut p, "s", "pen", "width", json!(100)).unwrap();
    let screen = resolved(&p);
    edit::edit_path_at(&mut p, "s", &screen, "pen", &drag, None).unwrap();
    let pen = stored(&p, "pen");
    assert_eq!(pen["d"], "M0 0 L110 0 L110 40");
    assert!(pen["width"].is_null());

    // Nothing left is refused, and so is a layer that isn't a path.
    let screen = resolved(&p);
    let all = [PathEdit::Delete {
        points: vec![(0, 0), (0, 1)],
    }];
    assert!(edit::edit_path_at(&mut p, "s", &screen, "pen", &all, None).is_err());
    assert!(edit::edit_path_at(&mut p, "s", &screen, "box", &drag, None).is_err());
}

#[test]
fn converting_a_shape_keeps_how_it_looks() {
    let (_t, mut p) = project_with(
        json!([{ "id": "r", "type": "rect", "x": 10, "y": 10, "width": 100, "height": 50, "radius": 8,
                 "fill": "#ff0000", "stroke": "#000000", "strokeWidth": 4 }]),
        json!({}),
    );
    let screen = resolved(&p);
    edit::convert_to_path(&mut p, "s", &screen, "r").unwrap();
    let r = stored(&p, "r");
    assert_eq!(r["type"], "path");
    assert!(r["radius"].is_null() && r["width"].is_null());
    // The stroke's outer edge is where the box was.
    let b = rect_of(&p, "r");
    assert_eq!((b.x, b.y, b.w, b.h), (12.0, 12.0, 96.0, 46.0));
    assert!(
        edit::convert_to_path(&mut p, "s", &screen, "r").is_ok(),
        "again is fine"
    );
}

fn import(p: &Project, source: &str, ink: Option<&str>) -> Result<svg::Imported, String> {
    svg::import(
        source,
        &svg::ImportOptions {
            id: "icon".into(),
            name: Some("Icon".into()),
            label: None,
            ink: ink.map(str::to_owned),
            tokens: &p.tokens,
            taken: &|id| id == "icon-path",
        },
    )
}

#[test]
fn imports_an_svg_as_path_layers() {
    let (_t, p) = project_with(json!([]), json!({}));
    let icon = r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 12 12"
        fill="none" stroke="currentColor" stroke-width="1" stroke-linecap="round">
        <path d="M1 6h10"/>
        <g transform="translate(2 2)" opacity="0.5"><rect id="box" width="4" height="4" fill="#f00" stroke="none"/></g>
        <circle cx="6" cy="6" r="2" fill="#0000ff" fill-opacity="0.5" stroke="#00ff00"/>
        <text x="0" y="5">Hi</text>
    </svg>"##;
    let out = import(&p, icon, Some("{color.ink}")).unwrap();
    assert_eq!(out.warnings, ["text left out: only shapes are imported"]);
    let n = serde_json::to_value(&out.node).unwrap();
    assert_eq!((&n["width"], &n["type"]), (&json!(24.0), &json!("frame")));
    // The viewBox scales shapes and strokes; ids avoid those on the screen.
    let line = &n["children"][0];
    assert_eq!(line["id"], "icon-path-2");
    assert_eq!(
        (&line["x"], &line["y"], &line["d"]),
        (&json!(2.0), &json!(12.0), &json!("M0 0 L20 0"))
    );
    assert_eq!(
        (&line["stroke"], &line["strokeWidth"], &line["strokeCap"]),
        (&json!("{color.ink}"), &json!(2.0), &json!("round"))
    );
    assert!(line["fill"].is_null());
    // An exact token match is used.
    let rect = &n["children"][1];
    assert_eq!(
        (&rect["id"], &rect["fill"], &rect["opacity"], &rect["x"]),
        (
            &json!("icon-box"),
            &json!("{color.red}"),
            &json!(0.5),
            &json!(4.0)
        )
    );
    let circle = &n["children"][2];
    assert_eq!(
        (&circle["fill"], &circle["stroke"]),
        (&json!("#0000ff80"), &json!("#00ff00"))
    );

    assert!(import(&p, "<p>no</p>", None).is_err());
    assert!(import(&p, "<svg xmlns='http://www.w3.org/2000/svg'/>", None).is_err());
}

#[test]
fn exports_what_is_drawn_and_reads_it_back() {
    let (_t, p) = project_with(
        json!([{ "id": "g", "type": "frame", "name": "A & B", "x": 50, "y": 60, "width": 40, "height": 40, "children": [
            { "id": "hole", "type": "path", "x": 5, "y": 5, "fill": "#ff0000", "fillRule": "evenodd",
              "d": "M0 0H30V30H0Z M10 10H20V20H10Z" },
            { "id": "t", "type": "text", "text": "a < b", "style": { "fontStyle": "italic" } }
        ]}]),
        json!({}),
    );
    let screen = resolved(&p);
    let whole = svg::export_screen(&screen, &EstimateMeasurer, p.root.as_path());
    assert!(
        whole.contains("viewBox=\"0 0 400 800\"") && whole.contains("a &lt; b"),
        "{whole}"
    );
    assert!(whole.contains("font-style=\"italic\""), "{whole}");
    let layer = svg::export_layer(&screen.children[0], &EstimateMeasurer, p.root.as_path());
    assert!(layer.contains("viewBox=\"0 0 40 40\"") && layer.contains("<title>A &amp; B</title>"));
    let back = import(&p, &layer, None).unwrap().node;
    let hole = serde_json::to_value(&back.children[0]).unwrap();
    assert_eq!(
        (&hole["x"], &hole["fillRule"], &hole["d"]),
        (
            &json!(5.0),
            &json!("evenodd"),
            &json!("M0 0 L30 0 L30 30 L0 30 Z M10 10 L20 10 L20 20 L10 20 Z")
        )
    );
}

#[test]
fn a_corner_radius_past_half_the_height_is_exported_as_a_pill() {
    let (_t, p) = project_with(
        json!([
            { "id": "wide", "type": "frame", "x": 10, "y": 20, "width": 280, "height": 48, "radius": 999,
              "fill": "#ff0000", "stroke": "#112233", "strokeWidth": 2, "children": [
                { "id": "in", "type": "rect", "width": 280, "height": 48, "fill": "#112233" }
            ]},
            { "id": "tall", "type": "rect", "x": 10, "y": 100, "width": 30, "height": 200, "radius": 999, "fill": "#ff0000" },
            { "id": "card", "type": "rect", "x": 60, "y": 100, "width": 100, "height": 100, "radius": 8, "fill": "#ff0000" }
        ]),
        json!({}),
    );
    let svg = svg::export_screen(&resolved(&p), &EstimateMeasurer, p.root.as_path());
    // SVG viewers limit `rx` and `ry` apart, which would make these ovals.
    for shape in [
        r##"<rect x="10" y="20" width="280" height="48" rx="24" fill="#ff0000"/>"##,
        r##"<rect x="11" y="21" width="278" height="46" rx="23" stroke="#112233""##,
        r##"<clipPath id="clip1"><rect x="10" y="20" width="280" height="48" rx="24"/>"##,
        r##"<rect x="10" y="100" width="30" height="200" rx="15""##,
        r##"<rect x="60" y="100" width="100" height="100" rx="8""##,
    ] {
        assert!(svg.contains(shape), "no {shape} in {svg}");
    }
}

#[test]
fn anchors_read_and_write_as_json() {
    let a: Anchor =
        serde_json::from_value(json!({ "x": 1, "y": 2, "out": { "x": 3, "y": 4 } })).unwrap();
    assert_eq!(a.after, Some(Point::new(3.0, 4.0)));
    let e: PathEdit = serde_json::from_value(json!({ "op": "close", "subpath": 0 })).unwrap();
    assert_eq!(
        e,
        PathEdit::Close {
            subpath: 0,
            closed: true
        }
    );
}

#[test]
fn right_to_left_text_is_exported_from_its_right_edge() {
    let (_dir, p) = project_with(
        json!([
            { "id": "t", "type": "text", "text": "Hi", "x": 10, "y": 0, "width": 200 }
        ]),
        json!({}),
    );
    let (screen, _) = screens_core::resolve::resolve_screen_locale(
        &p,
        "s",
        None,
        &Default::default(),
        Some("ar-XB"),
        &EstimateMeasurer,
    )
    .unwrap();
    let svg = svg::export_screen(&screen, &EstimateMeasurer, p.root.as_path());
    assert!(
        svg.contains(r#"text-anchor="start" direction="rtl""#),
        "{svg}"
    );
    assert!(svg.contains(r#"<tspan x="210""#), "{svg}");
}

/// The screen laid out right to left.
fn turned(p: &Project) -> ResolvedScreen {
    let modes = screens_core::model::Modes::new();
    resolve_screen_locale(p, "s", None, &modes, Some("ar-XB"), &EstimateMeasurer)
        .unwrap()
        .0
}

/// A layer's box, and its path as drawn.
fn drawn(screen: &ResolvedScreen, id: &str) -> (Rect, String) {
    let all = screen.walk();
    let (n, _) = all.iter().find(|(n, _)| n.id == id).expect(id);
    let d = n.path.as_ref().map(|p| p.data.to_d()).unwrap_or_default();
    (n.rect, d)
}

/// An icon of two paths that are not in its middle, and a logo and text in it.
fn icon(mirror: Value) -> Value {
    json!([{
        "id": "icon", "type": "frame", "mirror": mirror, "x": 100, "y": 0, "width": 40, "height": 20,
        "children": [
            { "id": "head", "type": "path", "x": 4, "y": 5, "d": "M10 0 L0 5 L10 8", "stroke": "#000000" },
            { "id": "line", "type": "path", "x": 4, "y": 10, "d": "M0 0 L30 0", "stroke": "#000000" },
            { "id": "logo", "type": "path", "mirror": false, "x": 0, "y": 0, "d": "M0 0 L6 0 L0 3 Z", "fill": "#000000" },
            { "id": "word", "type": "text", "text": "Hi", "x": 2, "y": 14 }
        ]
    }])
}

#[test]
fn a_mirrored_icon_turns_around_right_to_left() {
    let (_t, p) = project_with(icon(json!(true)), json!({}));
    assert!(!codes(&p).contains(&"bad-field".to_string()));
    let (ltr, rtl) = (resolved(&p), turned(&p));
    assert_eq!(drawn(&ltr, "head").1, "M114 5 L104 10 L114 13");

    // The icon stays where it is, and its parts turn around its middle.
    assert_eq!(drawn(&rtl, "icon").0, drawn(&ltr, "icon").0);
    assert_eq!(drawn(&rtl, "head").1, "M126 5 L136 10 L126 13");
    assert_eq!(drawn(&rtl, "line").1, "M136 10 L106 10");
    // `false` keeps a drawing as it is, on the other side with the rest.
    assert_eq!(drawn(&rtl, "logo").1, "M134 0 L140 0 L134 3 Z");
    let word = drawn(&rtl, "word").0;
    assert_eq!(word.x + word.w, 138.0);

    // Clicks find it where it is drawn.
    assert_eq!(
        edit::hit_test(&rtl, 131.0, 7.5, 0.5).as_deref(),
        Some("head")
    );

    // Without it, drawings stay as they are.
    for off in [json!(null), json!(false)] {
        let (_t, p) = project_with(icon(off), json!({}));
        assert_eq!(drawn(&turned(&p), "head"), drawn(&resolved(&p), "head"));
    }
}

#[test]
fn auto_layout_is_not_turned_around_twice() {
    let button = |mirror: bool| {
        json!([{
            "id": "b", "type": "frame", "mirror": mirror, "width": 100, "height": 20, "layout": { "direction": "row" },
            "children": [
                { "id": "arrow", "type": "path", "d": "M10 0 L0 5 L10 8", "stroke": "#000000" },
                { "id": "box", "type": "rect", "width": 30, "height": 20 }
            ]
        }])
    };
    let (_a, plain) = project_with(button(false), json!({}));
    let (_b, mirrored) = project_with(button(true), json!({}));
    let (plain, mirrored) = (turned(&plain), turned(&mirrored));
    assert_eq!(drawn(&plain, "arrow").0, drawn(&mirrored, "arrow").0);
    assert_eq!(drawn(&plain, "box").0, drawn(&mirrored, "box").0);
    assert_eq!(drawn(&plain, "arrow").1, "M100 0 L90 5 L100 8");
    assert_eq!(drawn(&mirrored, "arrow").1, "M90 0 L100 5 L90 8");
}

#[test]
fn mirror_is_for_drawings() {
    let layer = |kind: &str| json!({ "id": kind, "type": kind, "mirror": true, "text": "a", "width": 9, "height": 9 });
    for kind in ["text", "rect", "ellipse"] {
        let mut node = layer(kind);
        if kind != "text" {
            node.as_object_mut().unwrap().remove("text");
        }
        let (_t, p) = project_with(json!([node]), json!({}));
        assert!(codes(&p).contains(&"bad-field".to_string()), "{kind}");
    }
}

#[test]
fn editing_a_mirrored_icon_where_it_is_drawn() {
    let (_t, mut p) = project_with(icon(json!(true)), json!({}));
    // The tip is at the right. Dragging it further right keeps the rest.
    let screen = turned(&p);
    let drag = [PathEdit::Move {
        points: vec![(0, 1)],
        dx: 3.0,
        dy: 0.0,
    }];
    edit::edit_path_at(&mut p, "s", &screen, "head", &drag, None).unwrap();
    assert_eq!(drawn(&turned(&p), "head").1, "M126 5 L139 10 L126 13");
    let head = stored(&p, "head");
    assert_eq!(
        (&head["x"], &head["d"]),
        (&json!(1.0), &json!("M13 0 L0 5 L13 8"))
    );

    // So does moving a part, and drawing another.
    let dx = edit::stored_dx(&turned(&p), "head", -2.0);
    edit::move_node(&mut p, "s", "head", dx, 0.0).unwrap();
    assert_eq!(drawn(&turned(&p), "head").0.x, 124.0);
    assert_eq!(edit::stored_dx(&turned(&p), "icon", -2.0), -2.0);
    let pen: Node =
        serde_json::from_value(json!({ "id": "pen", "type": "path", "stroke": "#000000" }))
            .unwrap();
    let line = PathData::parse("M110 2 L120 8").unwrap();
    let screen = turned(&p);
    edit::add_path(&mut p, "s", &screen, Some("icon"), None, pen, &line, None).unwrap();
    assert_eq!(drawn(&turned(&p), "pen").1, "M110 2 L120 8");
}

#[test]
fn grouping_keeps_places_in_a_mirrored_frame() {
    // In a design written right to left, which is turned around in its source.
    let (t, _) = project_with(icon(json!(true)), json!({}));
    let manifest = json!({ "format": "screens/0", "name": "T", "sourceLocale": "ar" });
    std::fs::write(t.path().join("screens.json"), manifest.to_string()).unwrap();
    let mut p = Project::open(t.path()).unwrap();
    let before = resolved(&p);
    assert!(before.right_to_left);
    let ids = ["head".to_string(), "line".to_string()];
    edit::group_nodes(&mut p, "s", &before, &ids, "g", None).unwrap();
    let grouped = resolved(&p);
    for id in &ids {
        assert_eq!(drawn(&grouped, id), drawn(&before, id));
    }
    edit::ungroup_node(&mut p, "s", &grouped, "g").unwrap();
    let after = resolved(&p);
    for id in &ids {
        assert_eq!(drawn(&after, id), drawn(&before, id));
    }
    // Out of the icon, a part keeps its place.
    edit::move_into(&mut p, "s", &after, "head", None, None, None, None).unwrap();
    assert_eq!(drawn(&resolved(&p), "head").0, drawn(&before, "head").0);
}

#[test]
fn a_mirrored_image_is_exported_turned_around() {
    let image = json!([{ "id": "i", "type": "image", "mirror": true, "src": "a.png", "x": 10, "y": 0,
                         "width": 40, "height": 20, "a11y": { "label": "Back" } }]);
    let (t, p) = project_with(image, json!({}));
    std::fs::write(t.path().join("a.png"), "not read").unwrap();
    let svg = |s: &ResolvedScreen| svg::export_screen(s, &EstimateMeasurer, t.path());
    assert!(svg(&turned(&p)).contains("transform=\"matrix(-1 0 0 1 60 0)\""));
    assert!(!svg(&resolved(&p)).contains("transform"));
}

#[test]
fn an_instance_decides_for_its_component() {
    let (t, _) = project_with(json!([]), json!({}));
    let write = |path: &str, v: Value| {
        let path = t.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, v.to_string()).unwrap();
    };
    let mut root = icon(json!(true))[0].clone();
    root["id"] = json!("root");
    write(
        "components/back.json",
        json!({ "format": "screens/0", "id": "back", "name": "Back", "root": root }),
    );
    write(
        "screens/s.json",
        json!({ "format": "screens/0", "id": "s", "name": "S", "width": 400, "height": 800, "children": [
            { "id": "a", "type": "instance", "component": "back", "x": 100, "y": 0 },
            { "id": "b", "type": "instance", "component": "back", "x": 100, "y": 0, "mirror": false }
        ] }),
    );
    let p = Project::open(t.path()).unwrap();
    let screen = turned(&p);
    assert_eq!(drawn(&screen, "a/head").1, "M126 5 L136 10 L126 13");
    assert_eq!(drawn(&screen, "b/head").1, "M114 5 L104 10 L114 13");
}
