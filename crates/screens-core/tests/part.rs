//! Reading part of a screen: one layer, or only so many levels.

use screens_core::part::Part;
use serde_json::{Value as Json, json};

fn document() -> Json {
    json!({
        "file": "screens/s.json",
        "document": {
            "format": "screens/0", "id": "s", "name": "S", "width": 390.0, "height": 844.0,
            "children": [
                { "id": "top", "type": "frame", "children": [
                    { "id": "list", "type": "frame", "children": [
                        { "id": "row-1", "type": "instance", "component": "row" },
                        { "id": "row-2", "type": "instance", "component": "row" },
                    ]},
                    { "id": "note", "type": "text", "text": "Hi" },
                ]},
                { "id": "bottom", "type": "text", "text": "Bye" },
            ],
            "breakpoints": { "md": { "width": 768.0, "overrides": {
                "list": { "width": 480 }, "row-1": { "width": 100 }, "bottom": { "text": "See you" },
            }}},
            "comments": [
                { "id": "c1", "node": "row-1", "text": "in the list" },
                { "id": "c2", "node": "bottom", "text": "elsewhere" },
                { "id": "c3", "x": 1.0, "y": 1.0, "text": "at a point" },
            ],
        },
        "diagnostics": [
            { "code": "a", "node": "row-1/label" }, { "code": "b", "node": "bottom" }, { "code": "c" },
        ],
    })
}

fn read(node: Option<&str>, depth: Option<usize>) -> Json {
    let mut reply = document();
    let part = Part {
        node: node.map(Into::into),
        depth,
    };
    part.keep(&mut reply).unwrap();
    reply
}

fn ids(list: &Json, key: &str) -> Vec<String> {
    let list = list.as_array().unwrap().iter();
    list.map(|v| v[key].as_str().unwrap().to_owned()).collect()
}

#[test]
fn a_whole_screen_is_left_alone() {
    assert_eq!(read(None, None), document());
}

#[test]
fn a_layer_comes_with_what_is_about_it() {
    let r = read(Some("list"), None);
    let doc = &r["document"];
    assert_eq!(doc["partial"], true);
    assert_eq!(doc["name"], "S");
    assert_eq!(ids(&doc["children"], "id"), ["list"]);
    assert_eq!(
        ids(&doc["children"][0]["children"], "id"),
        ["row-1", "row-2"]
    );
    let md = &doc["breakpoints"]["md"];
    assert_eq!(md["width"], 768.0);
    assert_eq!(
        md["overrides"],
        json!({ "list": { "width": 480 }, "row-1": { "width": 100 } })
    );
    assert_eq!(ids(&doc["comments"], "id"), ["c1"]);
    // Also about a layer inside an instance.
    assert_eq!(ids(&r["diagnostics"], "code"), ["a"]);
}

#[test]
fn depth_counts_the_children_it_leaves_out() {
    let r = read(None, Some(1));
    let doc = &r["document"];
    assert_eq!(doc["partial"], true);
    assert_eq!(
        doc["children"][0],
        json!({ "id": "top", "type": "frame", "childCount": 2 })
    );
    // A layer without children has nothing left out.
    assert_eq!(
        doc["children"][1],
        json!({ "id": "bottom", "type": "text", "text": "Bye" })
    );
    assert_eq!(
        doc["breakpoints"]["md"]["overrides"],
        json!({ "bottom": { "text": "See you" } })
    );
    // The whole screen was asked for, so nothing about it goes missing.
    assert_eq!(ids(&doc["comments"], "id"), ["c1", "c2", "c3"]);
    assert_eq!(ids(&r["diagnostics"], "code"), ["a", "b", "c"]);

    assert_eq!(read(None, Some(0))["document"]["childCount"], 2);
}

#[test]
fn depth_starts_at_the_layer() {
    let r = read(Some("top"), Some(1));
    let top = &r["document"]["children"][0];
    assert_eq!(ids(&top["children"], "id"), ["list", "note"]);
    assert_eq!(top["children"][0]["childCount"], 2);
    // Problems in what was left out still show.
    assert_eq!(ids(&r["diagnostics"], "code"), ["a"]);

    let r = read(Some("top"), Some(0));
    assert_eq!(
        r["document"]["children"][0],
        json!({ "id": "top", "type": "frame", "childCount": 2 })
    );
}

#[test]
fn deep_enough_is_not_partial() {
    assert_eq!(read(None, Some(9)), document());
}

#[test]
fn an_unknown_layer_is_an_error() {
    let part = Part {
        node: Some("nope".into()),
        depth: None,
    };
    let e = part.keep(&mut document()).unwrap_err();
    assert!(e.contains("nope"), "{e}");
}

#[test]
fn requests_are_checked() {
    let part = |v: Json| Part::from_request(&v);
    let some = part(json!({ "node": "a", "depth": 2 })).unwrap();
    assert_eq!((some.node.as_deref(), some.depth), (Some("a"), Some(2)));
    let none = part(json!({ "node": null, "depth": null })).unwrap();
    assert_eq!((none.node, none.depth), (None, None));
    assert!(part(json!({ "depth": -1 })).is_err());
    assert!(part(json!({ "depth": "2" })).is_err());
    assert!(part(json!({ "node": 3 })).is_err());
}
