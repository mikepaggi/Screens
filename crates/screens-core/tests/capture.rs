//! Pages of a running web app as screens. The captures are written by hand, as
//! `page.js` would return them, for the estimate measurer: 0.55em for each
//! character, so 8.8 points at 16 points.

use screens_core::Project;
use screens_core::capture::{self, Capture, CaptureError, Drawn, page_at, path_of};
use screens_core::model::{Node, NodeType, NumValue};
use screens_core::resolve::EstimateMeasurer;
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
