//! Pages of a running web app as screens. The captures are written by hand, as
//! `page.js` would return them, for the estimate measurer: 0.55em for each
//! character, so 8.8 points at 16 points.

use screens_core::Project;
use screens_core::capture::{self, Capture, CaptureError, Drawn, page_at, path_of};
use screens_core::model::{Node, NodeType, NumValue};
use screens_core::resolve::{EstimateMeasurer, View, resolve_view};
use screens_core::setup::{app_screens, find_app_screens};
use screens_core::validate::validate_screen;
use serde_json::{Value, json};

/// Two tokens are white, and one is blue.
fn project() -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let put = |path: &str, value: Value| {
        std::fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
        std::fs::write(root.join(path), value.to_string()).unwrap();
    };
    let color = |hex: &str| json!({ "$type": "color", "$value": hex });
    let size = |n: f64| json!({ "$type": "dimension", "$value": { "value": n, "unit": "px" } });
    put(
        "screens.json",
        json!({ "format": "screens/0", "name": "T" }),
    );
    put(
        "tokens/t.tokens.json",
        json!({
            "color": { "accent": color("#0a5fd6"), "page": color("#ffffff"), "card": color("#ffffff") },
            "space": { "md": size(16.0) },
        }),
    );
    let project = Project::open(root).unwrap();
    (dir, project)
}

fn capture(url: &str, layers: Value) -> Value {
    json!({
        "version": 1, "url": url, "width": 390, "height": 844, "viewHeight": 844,
        "fill": "rgb(250, 250, 250)", "layers": layers,
    })
}

fn boxed(parent: i64, at: [f64; 4], more: Value) -> Value {
    let mut layer = json!({ "kind": "box", "parent": parent, "tag": "div", "at": at });
    let extra = more.as_object().unwrap().clone();
    layer.as_object_mut().unwrap().extend(extra);
    layer
}

/// One line, that the browser made `at[2]` wide.
fn words(parent: i64, at: [f64; 4], text: &str) -> Value {
    json!({
        "kind": "text", "parent": parent, "at": at, "ink": at[2], "lines": 1,
        "lineHeight": at[3], "align": "start",
        "runs": [{ "text": text, "color": "rgb(20, 20, 20)", "family": "system-ui", "size": 16, "weight": 400 }],
    })
}

fn column() -> Value {
    json!({ "display": "flex", "direction": "column", "wrap": false, "justify": "normal", "align": "normal" })
}

fn draw(project: &Project, layers: Value) -> Drawn {
    let read = Capture::read(capture("http://localhost:3000/cart", layers)).unwrap();
    capture::draw(project, &read, None, &EstimateMeasurer).unwrap()
}

fn node<'a>(drawn: &'a Drawn, id: &str) -> &'a Node {
    fn find<'a>(nodes: &'a [Node], id: &str) -> Option<&'a Node> {
        let own = nodes.iter().find(|n| n.id == id);
        own.or_else(|| nodes.iter().find_map(|n| find(&n.children, id)))
    }
    find(&drawn.screen.children, id).unwrap_or_else(|| panic!("no `{id}`: {:#?}", drawn.screen))
}

fn lost(drawn: &Drawn, kind: &str) -> usize {
    let mut all = drawn.report.lost.iter();
    all.find(|l| l.kind == kind).map_or(0, |l| l.count)
}

/// A main with 16 around it and between its two lines and a button.
fn page() -> Value {
    json!([
        boxed(
            -1,
            [0.0, 0.0, 390.0, 152.0],
            json!({ "tag": "main", "role": "main", "flow": column(), "inside": [16, 16, 16, 16] })
        ),
        words(0, [16.0, 16.0, 35.2, 20.0], "Cart"),
        words(0, [16.0, 52.0, 88.0, 20.0], "Two things"),
        boxed(
            0,
            [16.0, 88.0, 358.0, 48.0],
            json!({ "tag": "button", "role": "button", "fill": "rgb(10, 95, 214)", "inside": [14, 16, 14, 16] })
        ),
        words(3, [32.0, 102.0, 61.6, 20.0], "Pay now"),
    ])
}

#[test]
fn a_page_gets_auto_layout_and_tokens() {
    let (_dir, project) = project();
    let drawn = draw(&project, page());
    let main = node(&drawn, "main");
    let layout = main.layout.as_ref().unwrap();
    assert_eq!(layout.gap, Some(NumValue::Ref("{space.md}".into())));
    assert_eq!(main.width, Some(NumValue::Ref("fill".into())));
    assert_eq!(main.height, Some(NumValue::Ref("hug".into())));
    let button = node(&drawn, "pay-now-2");
    assert_eq!(button.fill.as_ref().unwrap().0, "{color.accent}");
    assert_eq!(drawn.report.auto_layout, drawn.report.frames);
    assert_eq!(drawn.report.moved, 0);
    assert_eq!(drawn.screen.name, "Cart");
    let code = drawn.screen.code.as_ref().unwrap();
    assert_eq!(code.route.as_deref(), Some("/cart"));
}

#[test]
fn a_value_two_tokens_have_stays_raw_and_is_listed() {
    let (_dir, project) = project();
    let card = |links: Value| {
        json!([
            boxed(
                -1,
                [16.0, 16.0, 200.0, 80.0],
                json!({ "id": "card", "fill": "rgb(255, 255, 255)", "links": links })
            ),
            words(0, [32.0, 32.0, 35.2, 20.0], "Cart"),
        ])
    };
    let drawn = draw(&project, card(json!({})));
    assert_eq!(node(&drawn, "card").fill.as_ref().unwrap().0, "#ffffff");
    let unclear = &drawn.report.unclear;
    assert_eq!(unclear.len(), 1);
    assert_eq!(unclear[0].field, "fill");
    assert_eq!(unclear[0].tokens, ["color.card", "color.page"]);
    assert_eq!(unclear[0].layers, ["card"]);

    // The page's own rule settles it.
    let drawn = draw(&project, card(json!({ "background": ["color-card"] })));
    assert_eq!(
        node(&drawn, "card").fill.as_ref().unwrap().0,
        "{color.card}"
    );
    assert!(drawn.report.unclear.is_empty());
}

#[test]
fn layers_no_layout_explains_keep_their_places() {
    let (_dir, project) = project();
    let drawn = draw(
        &project,
        json!([
            boxed(
                -1,
                [16.0, 16.0, 300.0, 200.0],
                json!({ "id": "map", "fill": "rgb(1, 2, 3)" })
            ),
            boxed(
                0,
                [36.0, 30.0, 40.0, 40.0],
                json!({ "id": "first", "fill": "rgb(1, 2, 3)" })
            ),
            boxed(
                0,
                [60.0, 55.0, 40.0, 40.0],
                json!({ "id": "second", "fill": "rgb(1, 2, 3)" })
            ),
            boxed(
                0,
                [200.0, 20.0, 40.0, 40.0],
                json!({ "id": "third", "fill": "rgb(1, 2, 3)" })
            ),
        ]),
    );
    assert!(node(&drawn, "map").layout.is_none());
    let second = node(&drawn, "second");
    assert_eq!(second.x, Some(NumValue::Num(44.0)));
    assert_eq!(second.y, Some(NumValue::Num(39.0)));
    assert_eq!(drawn.report.moved, 0);
}

#[test]
fn a_line_wider_here_than_in_the_browser_is_not_cut_off() {
    let (_dir, project) = project();
    // 17 characters are 149.6 points here, and were 140 there.
    let drawn = draw(
        &project,
        json!([
            boxed(
                -1,
                [0.0, 0.0, 390.0, 100.0],
                json!({ "tag": "main", "role": "main" })
            ),
            boxed(
                0,
                [125.0, 40.0, 140.0, 20.0],
                json!({ "tag": "a", "id": "wrap", "fill": "rgb(1, 2, 3)" })
            ),
            words(1, [125.0, 40.0, 140.0, 20.0], "Sign in to GitHub"),
        ]),
    );
    let text = node(&drawn, "sign-in-to-github");
    assert_eq!(text.width, None, "it takes the width it needs");
}

#[test]
fn what_a_screen_cannot_show_is_listed() {
    let (_dir, project) = project();
    let mut layers = page();
    layers[3]["lost"] = json!(["shadow"]);
    let drawn = draw(&project, layers);
    assert_eq!(lost(&drawn, "shadow"), 1);
    let shadow = drawn.report.lost.iter().find(|l| l.kind == "shadow");
    assert_eq!(shadow.unwrap().layers, ["pay-now-2"]);
}

#[test]
fn roles_labels_and_levels_come_from_the_page() {
    let (_dir, project) = project();
    let mut layers = page();
    let heading = boxed(
        0,
        [16.0, 16.0, 35.2, 20.0],
        json!({ "tag": "h2", "role": "heading", "level": 2 }),
    );
    let all = layers.as_array_mut().unwrap();
    all[1] = heading;
    all.insert(2, words(1, [16.0, 16.0, 35.2, 20.0], "Cart"));
    all[4]["label"] = json!("Pay for two things");
    all[5]["parent"] = json!(4);
    let drawn = draw(&project, layers);
    let heading = node(&drawn, "cart");
    assert_eq!(heading.kind, NodeType::Text);
    let a11y = serde_json::to_value(&heading.a11y).unwrap();
    assert_eq!(a11y, json!({ "role": "heading", "level": 2 }));
    let button = node(&drawn, "pay-for-two-things");
    let a11y = serde_json::to_value(&button.a11y).unwrap();
    assert_eq!(a11y["label"], "Pay for two things");
}

#[test]
fn a_screen_is_added_in_a_section_and_never_replaced() {
    let (_dir, mut project) = project();
    let drawn = draw(&project, page());
    let written = capture::add(&mut project, &drawn).unwrap();
    assert!(written.iter().all(|f| f.exists()), "{written:?}");
    let section = project.sections.values().next().unwrap();
    assert_eq!(section.doc.name, "Imported");
    assert!(section.doc.screens.iter().eq(["cart"]));
    let problems = validate_screen(&project, "cart");
    let mistakes: Vec<_> = problems
        .iter()
        .filter(|d| !capture::is_the_apps(d))
        .collect();
    assert!(mistakes.is_empty(), "{mistakes:#?}");

    let again = Capture::read(capture("http://localhost:3000/cart?id=2", page())).unwrap();
    let refused = capture::draw(&project, &again, None, &EstimateMeasurer);
    assert!(matches!(refused, Err(CaptureError::Drawn { screen, .. }) if screen == "cart"));

    // Another page of that name gets an id of its own, in the same section.
    let other = Capture::read(capture("http://localhost:3000/Cart", page())).unwrap();
    let other = capture::draw(&project, &other, None, &EstimateMeasurer).unwrap();
    assert_eq!(other.screen.id, "cart-2");
    capture::add(&mut project, &other).unwrap();
    assert_eq!(project.sections.len(), 1);
}

#[test]
fn pictures_are_files_with_their_words() {
    let (_dir, mut project) = project();
    // The start of a PNG is all that is looked at.
    let png = "iVBORw0KGgo=";
    let picture = |key: &str, y: f64| {
        json!({ "kind": "picture", "parent": -1, "tag": "img", "at": [16, y, 40, 40],
            "role": "image", "label": "An oak chair", "image": key })
    };
    let mut read = capture(
        "http://localhost:3000/cart",
        json!([
            picture("a", 16.0),
            picture("a", 72.0),
            picture("b", 128.0),
            picture("../c", 184.0)
        ]),
    );
    read["images"] = json!({ "a": png, "b": "UklGRgAAAABXRUJQ" });
    let read = Capture::read(read).unwrap();
    let drawn = capture::draw(&project, &read, None, &EstimateMeasurer).unwrap();
    let files: Vec<_> = drawn.files.keys().map(String::as_str).collect();
    assert_eq!(
        files,
        ["assets/imported/cart-1.png"],
        "once, and by our name"
    );
    assert_eq!(lost(&drawn, "imageKind"), 1);
    assert_eq!(lost(&drawn, "image"), 1);
    capture::add(&mut project, &drawn).unwrap();
    assert!(project.root.join("assets/imported/cart-1.png").exists());
}

#[test]
fn a_reply_that_is_no_capture_is_refused() {
    let read = |change: fn(&mut Value)| {
        let mut value = capture("http://localhost/", page());
        change(&mut value);
        Capture::read(value)
    };
    assert!(read(|_| ()).is_ok());
    assert!(read(|v| v["version"] = json!(9)).is_err());
    assert!(read(|v| v["width"] = json!(0)).is_err());
    assert!(read(|v| v["layers"][1]["parent"] = json!(4)).is_err());
    assert!(read(|v| v["layers"][1]["parent"] = json!(-2)).is_err());
    assert!(Capture::read(json!("page")).is_err());

    let (_dir, project) = project();
    let empty = Capture::read(capture("http://localhost/", json!([]))).unwrap();
    let refused = capture::draw(&project, &empty, None, &EstimateMeasurer);
    assert!(matches!(refused, Err(CaptureError::Empty)));
}

#[test]
fn addresses_keep_only_their_path() {
    assert_eq!(path_of("http://localhost:3000"), "/");
    assert_eq!(path_of("http://localhost:3000/?token=1"), "/");
    assert_eq!(path_of("https://shop.test/orders/12/?a=/b#c"), "/orders/12");
}

#[test]
fn an_address_finds_the_page_of_the_app() {
    let dir = tempfile::tempdir().unwrap();
    let package = json!({ "dependencies": { "next": "1" } }).to_string();
    std::fs::write(dir.path().join("package.json"), package).unwrap();
    for page in [
        "",
        "orders/",
        "orders/[id]/",
        "orders/new/",
        "docs/[...path]/",
        "help/[[...path]]/",
    ] {
        let folder = dir.path().join("app").join(page);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("page.tsx"), "").unwrap();
    }
    let found = find_app_screens(dir.path()).unwrap();
    assert!(found.apps[0].web);
    let at = |path| page_at(&found, path).map(|s| s.route.as_str());
    assert_eq!(at("/"), Some("/"));
    assert_eq!(at("/orders/12"), Some("/orders/[id]"));
    assert_eq!(at("/orders/new"), Some("/orders/new"));
    assert_eq!(at("/docs/a/b"), Some("/docs/[...path]"));
    assert_eq!(at("/help"), Some("/help/[[...path]]"));
    assert_eq!(at("/orders/12/items"), None);

    let (_dir, project) = project();
    assert!(app_screens(&project).is_err(), "it has no app");
}

// MARK: Several widths, and dark

/// Where a layer's element is on the page, as `page.js` says it.
fn at(mut layer: Value, dom: &str, nodes: u32) -> Value {
    layer["dom"] = json!(dom);
    layer["nodes"] = json!(nodes);
    layer
}

fn read_at(width: f64, dark: bool, layers: Value) -> Capture {
    let mut value = capture("http://localhost:3000/cart", layers);
    value["width"] = json!(width);
    value["dark"] = json!(dark);
    Capture::read(value).unwrap()
}

/// A header with one of two menus, over two cards: in a column on a phone, and
/// in a row on a desktop.
fn shop(width: f64) -> Value {
    let wide = width > 700.0;
    let row = json!({ "display": "flex", "direction": "row", "wrap": false, "justify": "normal", "align": "normal" });
    let card = (width - if wide { 48.0 } else { 32.0 }) / if wide { 2.0 } else { 1.0 };
    let second = if wide {
        [32.0 + card, 60.0]
    } else {
        [16.0, 136.0]
    };
    let blue = |id| json!({ "id": id, "fill": "rgb(10, 95, 214)" });
    let (menu, says, long) = if wide {
        ("1", "All the chairs", 123.2)
    } else {
        ("0", "Menu", 35.2)
    };
    let height = if wide { 136.0 } else { 212.0 };
    json!([
        at(
            boxed(
                -1,
                [0.0, 0.0, width, height],
                json!({ "tag": "main", "role": "main" })
            ),
            "0",
            2
        ),
        at(
            boxed(
                0,
                [16.0, 16.0, long, 20.0],
                json!({ "tag": "nav", "role": "navigation" })
            ),
            &format!("0.{menu}"),
            1
        ),
        at(words(1, [16.0, 16.0, long, 20.0], says), "0", 0),
        at(
            boxed(
                0,
                [0.0, 60.0, width, height - 60.0],
                json!({ "id": "cards", "fill": "rgb(1, 2, 3)", "flow": if wide { row } else { column() }, "inside": [0, 16, 16, 16] })
            ),
            "1",
            2
        ),
        at(
            boxed(3, [16.0, 60.0, card, 60.0], blue("first-card")),
            "0",
            1
        ),
        at(words(4, [16.0, 60.0, 70.4, 20.0], "Armchair"), "0", 0),
        at(
            boxed(3, [second[0], second[1], card, 60.0], blue("second-card")),
            "1",
            1
        ),
        at(
            words(6, [second[0], second[1], 44.0, 20.0], "Stool"),
            "0",
            0
        ),
    ])
}

/// Where a layer is, in the screen as it is shown at a breakpoint.
fn shown(project: &Project, breakpoint: Option<&str>) -> Vec<(String, [f64; 4])> {
    let view = View {
        breakpoint,
        ..View::default()
    };
    let (screen, _) = resolve_view(project, "cart", &view, &EstimateMeasurer).unwrap();
    let all = screen.walk().into_iter();
    all.map(|(n, _)| (n.id.clone(), [n.rect.x, n.rect.y, n.rect.w, n.rect.h]))
        .collect()
}

#[test]
fn two_widths_are_one_screen_that_matches_both() {
    let (_dir, mut project) = project();
    // Given in any order.
    let both = vec![
        read_at(1024.0, false, shop(1024.0)),
        read_at(390.0, false, shop(390.0)),
    ];
    let page = capture::draw_all(&project, both, None, &EstimateMeasurer).unwrap();
    assert_eq!(page.screens.len(), 1);
    assert!(page.dark.is_none());
    let drawn = &page.screens[0];
    let report = &drawn.report;
    assert_eq!(report.moved, 0, "{report:#?}");
    let widths: Vec<_> = report
        .widths
        .iter()
        .map(|w| (w.width, w.breakpoint.as_deref()))
        .collect();
    assert_eq!(widths, [(390.0, None), (1024.0, Some("lg"))]);
    let changes = serde_json::to_value(&drawn.screen.breakpoints["lg"]).unwrap();
    assert_eq!(
        changes["overrides"]["cards"]["layout"]["direction"], "row",
        "{changes:#}"
    );
    // The start of the breakpoint is its width, which needs no saying.
    assert_eq!(changes["width"], Value::Null);

    capture::add(&mut project, drawn).unwrap();
    let place = |breakpoint, id: &str| {
        let all = shown(&project, breakpoint);
        all.into_iter().find(|(i, _)| i == id).map(|(_, r)| r)
    };
    assert_eq!(place(None, "second-card").unwrap()[..2], [16.0, 136.0]);
    assert_eq!(
        place(Some("lg"), "second-card").unwrap(),
        [520.0, 60.0, 488.0, 60.0]
    );
    // Each menu is only where the page had it.
    assert!(place(None, "menu").is_some() && place(None, "all-the-chairs").is_none());
    assert!(place(Some("lg"), "menu").is_none() && place(Some("lg"), "all-the-chairs").is_some());
    let problems = validate_screen(&project, "cart");
    let mistakes: Vec<_> = problems
        .iter()
        .filter(|d| !capture::is_the_apps(d))
        .collect();
    assert!(mistakes.is_empty(), "{mistakes:#?}");
}

#[test]
fn a_width_with_an_order_of_its_own_is_read_in_that_order() {
    let (_dir, mut project) = project();
    // The page itself puts the button first when it is wide.
    let mut wide = shop(1024.0);
    let all = wide.as_array_mut().unwrap();
    for layer in all.iter_mut() {
        layer.as_object_mut().unwrap().remove("dom");
        layer.as_object_mut().unwrap().remove("nodes");
    }
    let (narrow, both) = (
        read_at(390.0, false, shop(390.0)),
        read_at(1024.0, false, wide),
    );
    let page = capture::draw_all(&project, vec![narrow, both], None, &EstimateMeasurer).unwrap();
    capture::add(&mut project, &page.screens[0]).unwrap();
    let ids: Vec<_> = shown(&project, Some("lg"))
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    let index = |id: &str| ids.iter().position(|i| i == id).unwrap();
    assert!(index("armchair") < index("stool"), "{ids:?}");
    assert_eq!(page.screens[0].report.moved, 0);
}

#[test]
fn auto_layout_at_one_width_and_positions_at_another_are_both_kept() {
    let (_dir, project) = project();
    let mut wide = shop(1024.0);
    // One card is over the other, which no layout explains.
    wide[6]["at"] = json!([200, 80, 488, 40]);
    wide[7]["at"] = json!([200, 80, 44, 20]);
    let both = vec![
        read_at(390.0, false, shop(390.0)),
        read_at(1024.0, false, wide),
    ];
    let page = capture::draw_all(&project, both, None, &EstimateMeasurer).unwrap();
    let drawn = &page.screens[0];
    assert!(node(drawn, "cards").layout.is_some());
    let changes = &drawn.screen.breakpoints["lg"].overrides["cards"];
    assert_eq!(changes["layout"], Value::Null, "{changes:?}");
    assert!(changes.contains_key("layout"));
    assert_eq!(drawn.report.moved, 0);
}

#[test]
fn a_width_with_little_in_common_gets_a_screen_of_its_own() {
    let (_dir, mut project) = project();
    let other = json!([
        at(
            boxed(
                -1,
                [0.0, 0.0, 1024.0, 400.0],
                json!({ "tag": "main", "role": "main" })
            ),
            "0",
            5
        ),
        at(
            boxed(
                0,
                [0.0, 0.0, 1024.0, 100.0],
                json!({ "tag": "table", "fill": "rgb(1, 2, 3)" })
            ),
            "3",
            9
        ),
        at(words(1, [0.0, 0.0, 44.0, 20.0], "Chair"), "8", 0),
        at(words(1, [0.0, 40.0, 44.0, 20.0], "Price"), "7", 0),
    ]);
    let both = vec![
        read_at(390.0, false, shop(390.0)),
        read_at(1024.0, false, other),
    ];
    let page = capture::draw_all(&project, both, None, &EstimateMeasurer).unwrap();
    let names: Vec<_> = page
        .screens
        .iter()
        .map(|s| s.screen.name.as_str())
        .collect();
    assert_eq!(names, ["Cart", "Cart, 1024 wide"]);
    assert_eq!(page.screens[1].report.widths[0].width, 1024.0);
    for drawn in &page.screens {
        assert!(drawn.screen.breakpoints.is_empty());
        capture::add(&mut project, drawn).unwrap();
    }
    assert_eq!(project.screens.len(), 2);
}

#[test]
fn captures_that_are_not_one_page_at_several_widths_are_refused() {
    let (_dir, project) = project();
    let refused = |all: Vec<Capture>| {
        let error = capture::draw_all(&project, all, None, &EstimateMeasurer).unwrap_err();
        assert!(matches!(error, CaptureError::Apart(_)), "{error}");
        error.to_string()
    };
    let light = |width| read_at(width, false, shop(width));
    assert!(refused(vec![light(390.0), light(390.0)]).contains("two have the width 390"));
    assert!(refused(vec![light(390.0), light(500.0)]).contains("no breakpoint starts between"));
    assert!(
        refused(vec![light(390.0), light(1024.0), light(1100.0)])
            .contains("both for the breakpoint `lg`")
    );
    let dark = read_at(1024.0, true, shop(1024.0));
    assert!(refused(vec![light(390.0), dark]).contains("none in light"));
    let mut other = capture("http://localhost:3000/orders", shop(1024.0));
    other["width"] = json!(1024);
    assert!(refused(vec![light(390.0), Capture::read(other).unwrap()]).contains("/orders"));
    // An app that is always dark is just what it looks like.
    let only = vec![read_at(390.0, true, shop(390.0))];
    let page = capture::draw_all(&project, only, None, &EstimateMeasurer).unwrap();
    assert!(page.dark.is_none());
}

/// The page with other colors for its button and the words on it.
fn in_dark(button: &str) -> Value {
    let mut layers = page();
    layers[3]["fill"] = json!(button);
    layers[1]["runs"][0]["color"] = json!("rgb(240, 240, 240)");
    layers
}

#[test]
fn dark_gives_tokens_their_values_and_leaves_the_screen_alone() {
    let (dir, mut project) = project();
    let light = draw(&project, page());
    let both = |button| {
        vec![
            read_at(390.0, false, page()),
            read_at(390.0, true, in_dark(button)),
        ]
    };
    let found = capture::draw_all(
        &project,
        both("rgb(100, 160, 255)"),
        None,
        &EstimateMeasurer,
    )
    .unwrap();
    let drawn = &found.screens[0];
    assert_eq!(drawn.screen, light.screen);
    // The words have no token to change.
    assert_eq!(lost(drawn, "darkRaw"), 1);
    let dark = found.dark.unwrap();
    assert_eq!(
        dark.set,
        [("color.accent".to_owned(), "#64a0ff".to_owned())].into()
    );
    assert!(dark.left.is_empty());

    let place = capture::set_dark(&mut project, &dark.set).unwrap().unwrap();
    assert_eq!(
        (place.collection.as_str(), place.mode.as_str()),
        ("color-mode", "dark")
    );
    let modes = [(place.collection, place.mode)].into();
    let hex = |p: &Project| p.tokens_in(&modes).color("color.accent").unwrap().to_hex();
    assert_eq!(hex(&project), "#64a0ff");
    assert_eq!(
        project.tokens.color("color.accent").unwrap().to_hex(),
        "#0a5fd6"
    );

    // It has a value now, which another page never replaces.
    let found = capture::draw_all(&project, both("rgb(1, 1, 1)"), None, &EstimateMeasurer).unwrap();
    let dark = found.dark.unwrap();
    assert!(dark.set.is_empty());
    assert_eq!(
        (dark.left[0].token.as_str(), dark.left[0].why),
        ("color.accent", "different")
    );

    // What a page adds stays when the next one adds more.
    let more = [("color.page".to_owned(), "#000000".to_owned())].into();
    capture::set_dark(&mut project, &more).unwrap().unwrap();
    assert_eq!(hex(&project), "#64a0ff");
    assert!(
        dir.path()
            .join("tokens/color-mode/captured-dark.tokens.json")
            .exists()
    );
}

#[test]
fn a_color_that_dark_takes_from_another_token_changes_no_token() {
    let (_dir, project) = project();
    let (mut light, mut dark) = (page(), in_dark("rgb(0, 0, 0)"));
    light[3]["links"] = json!({ "background": ["color-accent"] });
    dark[3]["links"] = json!({ "background": ["color-accent", "color-night"] });
    let both = vec![read_at(390.0, false, light), read_at(390.0, true, dark)];
    let found = capture::draw_all(&project, both, None, &EstimateMeasurer).unwrap();
    assert!(found.dark.unwrap().set.is_empty());
    assert_eq!(lost(&found.screens[0], "darkSwapped"), 1);
}

#[test]
fn a_token_with_several_colors_in_dark_is_left_and_listed() {
    let (_dir, project) = project();
    let two = |second: &str| {
        let mut layers = page();
        let all = layers.as_array_mut().unwrap();
        all.push(boxed(
            0,
            [16.0, 140.0, 358.0, 10.0],
            json!({ "fill": second }),
        ));
        layers
    };
    let light = two("rgb(10, 95, 214)");
    let mut dark = two("rgb(9, 9, 9)");
    dark[3]["fill"] = json!("rgb(8, 8, 8)");
    let both = vec![read_at(390.0, false, light), read_at(390.0, true, dark)];
    let found = capture::draw_all(&project, both, None, &EstimateMeasurer).unwrap();
    let dark = found.dark.unwrap();
    assert!(dark.set.is_empty());
    assert_eq!(dark.left[0].why, "several");
    assert_eq!(dark.left[0].values, ["#080808", "#090909"]);
}

#[test]
fn pages_are_shown_at_each_breakpoint() {
    let (_dir, project) = project();
    let sizes = capture::page_sizes(&project);
    let names: Vec<_> = sizes
        .iter()
        .map(|s| (s.breakpoint.as_deref(), s.size.width))
        .collect();
    assert_eq!(
        names,
        [
            (None, 390.0),
            (Some("sm"), 640.0),
            (Some("md"), 768.0),
            (Some("lg"), 1024.0),
            (Some("xl"), 1280.0)
        ]
    );
}
