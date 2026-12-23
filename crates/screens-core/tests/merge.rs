//! Merging two versions of a file by layer, token and field.

use screens_core::merge::{Choices, ClashKind, DOCUMENT, Did, FILE, Merged, Side, Versions, merge};
use serde_json::{Value, json};

const HOME: &str = "screens/home.json";

fn screen(children: Value) -> Value {
    json!({ "format": "screens/0", "id": "home", "name": "Home", "width": 400, "height": 800, "children": children })
}

fn text(id: &str, s: &str) -> Value {
    json!({ "id": id, "type": "text", "text": s })
}

fn frame(id: &str, children: Value) -> Value {
    json!({ "id": id, "type": "frame", "layout": { "direction": "column" }, "children": children })
}

fn run(path: &str, [b, m, t]: [&Value; 3], choices: &Choices) -> Merged {
    let bytes = |v: &Value| (!v.is_null()).then(|| v.to_string().into_bytes());
    let (b, m, t) = (bytes(b), bytes(m), bytes(t));
    let versions = Versions {
        base: b.as_deref(),
        mine: m.as_deref(),
        theirs: t.as_deref(),
    };
    merge(path, versions, choices)
}

fn read(merged: &Merged) -> Value {
    serde_json::from_slice(merged.contents.as_ref().expect("not deleted")).unwrap()
}

/// Merges with no clash, whichever side is which.
fn clean(path: &str, b: &Value, m: &Value, t: &Value) -> Value {
    let merged = run(path, [b, m, t], &Choices::new());
    assert_eq!(merged.clashes, []);
    let other = run(path, [b, t, m], &Choices::new());
    assert_eq!(other.clashes, []);
    read(&merged)
}

/// Merges with one clash, and returns it with both outcomes.
fn one_clash(path: &str, sides: [&Value; 3]) -> (screens_core::merge::Clash, Value, Value) {
    let merged = run(path, sides, &Choices::new());
    let [clash] = &merged.clashes[..] else {
        panic!("{:#?}", merged.clashes);
    };
    let pick = |side| {
        let picked = run(path, sides, &Choices::from([(clash.key.clone(), side)]));
        assert_eq!(picked.clashes, merged.clashes);
        read(&picked)
    };
    (clash.clone(), pick(Side::Mine), pick(Side::Theirs))
}

/// `page(intro(a b) c)`.
fn outline(doc: &Value) -> String {
    let list = doc["children"].as_array().cloned().unwrap_or_default();
    let one = |n: &Value| {
        let inside = outline(n);
        let id = n["id"].as_str().unwrap();
        if inside.is_empty() {
            id.to_owned()
        } else {
            format!("{id}({inside})")
        }
    };
    list.iter().map(one).collect::<Vec<_>>().join(" ")
}

#[test]
fn different_layers_and_fields_both_stay() {
    let base = screen(json!([text("a", "A"), text("b", "B")]));
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    mine["children"][0]["text"] = json!("Mine");
    mine["children"][1]["width"] = json!(100);
    theirs["children"][1]["text"] = json!("Theirs");
    theirs["name"] = json!("Start");
    let d = clean(HOME, &base, &mine, &theirs);
    assert_eq!(d["children"][0]["text"], "Mine");
    assert_eq!(d["children"][1]["width"], 100.0);
    assert_eq!(d["children"][1]["text"], "Theirs");
    assert_eq!(d["name"], "Start");
}

#[test]
fn the_result_is_canonical() {
    let base = screen(json!([text("a", "A")]));
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    mine["fill"] = json!("#ffffff");
    theirs["description"] = json!("Hi");
    let merged = run(HOME, [&base, &mine, &theirs], &Choices::new());
    let doc: screens_core::Screen = serde_json::from_value(read(&merged)).unwrap();
    let text = screens_core::project::to_canonical_json(&doc);
    assert_eq!(merged.contents.unwrap(), text.into_bytes());
}

#[test]
fn a_pick_decides_only_the_fields_that_clash() {
    let base = screen(json!([text("a", "A")]));
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    mine["children"][0]["text"] = json!("Mine");
    mine["children"][0]["width"] = json!(10);
    theirs["children"][0]["text"] = json!("Theirs");
    theirs["children"][0]["height"] = json!(20);
    let (clash, m, t) = one_clash(HOME, [&base, &mine, &theirs]);
    assert_eq!((&*clash.key, clash.kind), ("layer:a", ClashKind::Layer));
    assert_eq!((clash.mine, clash.theirs), (Did::Changed, Did::Changed));
    assert_eq!(clash.fields.len(), 1);
    assert_eq!(clash.fields[0].field, "text");
    assert_eq!(clash.fields[0].theirs.as_deref(), Some("Theirs"));
    assert_eq!(m["children"][0]["text"], "Mine");
    assert_eq!(t["children"][0]["text"], "Theirs");
    for d in [m, t] {
        assert_eq!(d["children"][0]["width"], 10.0);
        assert_eq!(d["children"][0]["height"], 20.0);
    }
}

#[test]
fn layers_moved_into_a_frame_keep_the_other_sides_edits() {
    let base = screen(json!([text("a", "A"), text("b", "B"), text("c", "C")]));
    let mine = screen(json!([
        frame("group", json!([text("a", "A"), text("b", "B")])),
        text("c", "C")
    ]));
    let mut theirs = base.clone();
    theirs["children"][1]["text"] = json!("Theirs");
    let d = clean(HOME, &base, &mine, &theirs);
    assert_eq!(outline(&d), "group(a b) c");
    assert_eq!(d["children"][0]["children"][1]["text"], "Theirs");

    // And back out: the frame goes, its layers stay.
    let mut theirs = mine.clone();
    theirs["children"][0]["children"][0]["text"] = json!("Theirs");
    let d = clean(HOME, &mine, &base, &theirs);
    assert_eq!(outline(&d), "a b c");
    assert_eq!(d["children"][0]["text"], "Theirs");
}

#[test]
fn both_sides_add_layers() {
    let base = screen(json!([text("a", "A"), text("b", "B")]));
    let mine = screen(json!([text("a", "A"), text("b", "B"), text("x", "X")]));
    let theirs = screen(json!([
        text("a", "A"),
        text("y", "Y"),
        text("b", "B"),
        text("z", "Z")
    ]));
    let d = clean(HOME, &base, &mine, &theirs);
    assert_eq!(outline(&d), "a y b x z");
}

#[test]
fn deleting_a_frame_the_other_side_changed_inside() {
    let base = screen(json!([
        frame("card", json!([text("a", "A"), text("b", "B")])),
        text("c", "C")
    ]));
    let mine = screen(json!([text("c", "C")]));
    // Unchanged on the other side, or also partly deleted there: no clash.
    let mut theirs = base.clone();
    theirs["children"][1]["text"] = json!("Theirs");
    assert_eq!(outline(&clean(HOME, &base, &mine, &theirs)), "c");
    let theirs = screen(json!([
        frame("card", json!([text("a", "A")])),
        text("c", "D")
    ]));
    assert_eq!(outline(&clean(HOME, &base, &mine, &theirs)), "c");

    let mut theirs = base.clone();
    theirs["children"][0]["children"][0]["text"] = json!("Theirs");
    let (clash, m, t) = one_clash(HOME, [&base, &mine, &theirs]);
    assert_eq!(clash.node.as_deref(), Some("card"));
    assert_eq!((clash.mine, clash.theirs), (Did::Deleted, Did::Changed));
    assert_eq!(outline(&m), "c");
    assert_eq!(outline(&t), "card(a b) c");

    // A layer added to it counts as a change too.
    let theirs = screen(json!([
        frame(
            "card",
            json!([text("a", "A"), text("b", "B"), text("n", "N")])
        ),
        text("c", "C")
    ]));
    let (_, m, t) = one_clash(HOME, [&base, &mine, &theirs]);
    assert_eq!(outline(&m), "c");
    assert_eq!(outline(&t), "card(a b n) c");
    // Moving an old one in too, which is not lost with the frame.
    let theirs = screen(json!([frame(
        "card",
        json!([text("a", "A"), text("b", "B"), text("c", "C")])
    )]));
    let (_, m, t) = one_clash(HOME, [&base, &mine, &theirs]);
    assert_eq!(outline(&m), "c");
    assert_eq!(outline(&t), "card(a b c)");
}

#[test]
fn the_same_id_added_by_both() {
    let base = screen(json!([text("a", "A")]));
    let card = |child: &str| {
        screen(json!([
            text("a", "A"),
            frame("card", json!([text(child, child)]))
        ]))
    };
    assert_eq!(
        outline(&clean(HOME, &base, &card("x"), &card("x"))),
        "a card(x)"
    );
    let (clash, m, t) = one_clash(HOME, [&base, &card("x"), &card("y")]);
    assert_eq!((clash.mine, clash.theirs), (Did::Added, Did::Added));
    assert_eq!(outline(&m), "a card(x)");
    assert_eq!(outline(&t), "a card(y)");
}

#[test]
fn moves_that_disagree() {
    let build = |inside: &str| {
        let f = |id: &str| {
            let here = if id == inside {
                json!([text("a", "A")])
            } else {
                json!([])
            };
            frame(id, here)
        };
        screen(json!([f("f1"), f("f2"), f("f3")]))
    };
    let (clash, m, t) = one_clash(HOME, [&build("f1"), &build("f2"), &build("f3")]);
    assert_eq!(clash.fields[0].field, "parent");
    assert_eq!(outline(&m), "f1 f2(a) f3");
    assert_eq!(outline(&t), "f1 f2 f3(a)");

    // Each put one of two frames inside the other.
    let base = screen(json!([frame("f1", json!([])), frame("f2", json!([]))]));
    let mine = screen(json!([frame("f1", json!([frame("f2", json!([]))]))]));
    let theirs = screen(json!([frame("f2", json!([frame("f1", json!([]))]))]));
    let (_, m, t) = one_clash(HOME, [&base, &mine, &theirs]);
    assert_eq!(outline(&m), "f1(f2)");
    assert_eq!(outline(&t), "f2(f1)");
}

#[test]
fn layer_order() {
    let build = |ids: &str| {
        screen(Value::Array(
            ids.chars()
                .map(|c| text(&c.to_string(), "T"))
                .collect::<Vec<_>>(),
        ))
    };
    let d = clean(HOME, &build("abc"), &build("cab"), &build("abcd"));
    assert_eq!(outline(&d), "c d a b");
    let (clash, m, t) = one_clash(HOME, [&build("abc"), &build("cab"), &build("bac")]);
    assert_eq!(clash.key, DOCUMENT);
    assert_eq!(clash.fields[0].field, "order");
    assert_eq!(outline(&m), "c a b");
    assert_eq!(outline(&t), "b a c");
}

#[test]
fn overrides_belong_to_their_layer() {
    let with = |children: Value, md: Value| {
        let mut s = screen(children);
        s["breakpoints"] = json!({ "md": md });
        s
    };
    let layers = json!([text("a", "A"), text("b", "B")]);
    let at = |w: u32| json!({ "width": 768, "overrides": { "a": { "width": w } } });
    let base = with(layers.clone(), at(1));
    let (clash, _, t) = one_clash(
        HOME,
        [
            &base,
            &with(layers.clone(), at(2)),
            &with(layers.clone(), at(3)),
        ],
    );
    assert_eq!(clash.key, "layer:a");
    assert_eq!(clash.fields[0].breakpoint.as_deref(), Some("md"));
    assert_eq!(clash.fields[0].field, "width");
    assert_eq!(t["breakpoints"]["md"]["overrides"]["a"]["width"], 3);

    // Deleting the layer against an edit at a breakpoint.
    let mine = with(json!([text("b", "B")]), json!({ "width": 768 }));
    let (clash, m, t) = one_clash(HOME, [&base, &mine, &with(layers.clone(), at(3))]);
    assert_eq!(clash.mine, Did::Deleted);
    assert_eq!(m["breakpoints"]["md"], json!({ "width": 768.0 }));
    assert_eq!(t["breakpoints"]["md"]["overrides"]["a"]["width"], 3);

    // Dropping the breakpoint against an edit there.
    let mine = screen(json!([text("a", "Mine"), text("b", "B")]));
    assert_eq!(
        clean(HOME, &base, &mine, &base).get("breakpoints"),
        None,
        "only one side changed it"
    );
    let (clash, m, t) = one_clash(HOME, [&base, &mine, &with(layers, at(3))]);
    assert_eq!(clash.key, DOCUMENT);
    assert_eq!(m.get("breakpoints"), None);
    assert_eq!(t["breakpoints"]["md"]["overrides"]["a"]["width"], 3);
    assert_eq!(t["children"][0]["text"], "Mine");
}

#[test]
fn comments_are_never_lost() {
    let with = |comments: Value| {
        let mut s = screen(json!([text("a", "A")]));
        s["comments"] = comments;
        s
    };
    let c = |id: &str, text: &str, replies: Value| json!({ "id": id, "text": text, "replies": replies });
    let reply = |text: &str, at: &str| json!({ "text": text, "created": format!("2026-01-0{at}T00:00:00Z") });
    let d = clean(
        HOME,
        &with(json!([c("c1", "Old", json!([]))])),
        &with(json!([
            c("c1", "Old", json!([reply("Second", "2")])),
            c("c2", "Mine", json!([]))
        ])),
        &with(json!([
            c("c1", "Old", json!([reply("First", "1")])),
            c("c2", "Theirs", json!([]))
        ])),
    );
    let all = d["comments"].as_array().unwrap();
    let texts: Vec<_> = all.iter().map(|c| (&c["id"], &c["text"])).collect();
    assert_eq!(
        json!(texts),
        json!([["c1", "Old"], ["c2", "Mine"], ["c3", "Theirs"]])
    );
    assert_eq!(all[0]["replies"][0]["text"], "First");
    assert_eq!(all[0]["replies"][1]["text"], "Second");
}

#[test]
fn components_tokens_and_the_manifest() {
    let component = |text_: &str, name: &str| json!({ "format": "screens/0", "id": "b", "name": name, "root": frame("root", json!([text("label", text_)])) });
    let (clash, _, t) = one_clash(
        "components/b.json",
        [
            &component("A", "B"),
            &component("Mine", "B"),
            &component("Theirs", "Button"),
        ],
    );
    assert_eq!(clash.node.as_deref(), Some("label"));
    assert_eq!(t["root"]["children"][0]["text"], "Theirs");
    assert_eq!(t["name"], "Button");

    let color = |v: &str| json!({ "$type": "color", "$value": v });
    let tokens = |a: &str, b: &str| json!({ "color": { "a": color(a), "b": color(b) } });
    let path = "tokens/base.tokens.json";
    let d = clean(
        path,
        &tokens("#000", "#000"),
        &tokens("#111", "#000"),
        &tokens("#000", "#222"),
    );
    assert_eq!(d, tokens("#111", "#222"));
    let (clash, m, t) = one_clash(
        path,
        [
            &tokens("#000", "#000"),
            &tokens("#111", "#000"),
            &tokens("#222", "#000"),
        ],
    );
    assert_eq!(
        (clash.kind, &*clash.title, &*clash.key),
        (ClashKind::Token, "color.a", "token:color.a")
    );
    assert_eq!(m, tokens("#111", "#000"));
    assert_eq!(t, tokens("#222", "#000"));
    assert_eq!(clash.fields[0].field, "$value");

    // A color in parts is still one value, even where the parts don't clash.
    let color = |c: Value, alpha: f64| json!({ "a": { "$type": "color", "$value": { "colorSpace": "srgb", "components": c, "alpha": alpha } } });
    let (clash, m, t) = one_clash(
        path,
        [
            &color(json!([0, 0, 0]), 1.0),
            &color(json!([1, 0, 0]), 1.0),
            &color(json!([0, 0, 0]), 0.5),
        ],
    );
    assert_eq!(clash.fields.len(), 1);
    assert_eq!(m, color(json!([1, 0, 0]), 1.0));
    assert_eq!(t, color(json!([0, 0, 0]), 0.5));

    let manifest =
        |screens: Value| json!({ "format": "screens/0", "name": "T", "screens": screens });
    let d = clean(
        "screens.json",
        &manifest(json!(["a", "b"])),
        &manifest(json!(["a", "b", "mine"])),
        &manifest(json!(["b", "theirs"])),
    );
    assert_eq!(d["screens"], json!(["b", "mine", "theirs"]));
}

#[test]
fn files_that_can_only_be_picked_whole() {
    let base = screen(json!([text("a", "A")]));
    let mut theirs = base.clone();
    theirs["name"] = json!("Theirs");
    let pick = |sides: [&Value; 3], side| {
        let merged = run(HOME, sides, &Choices::from([(FILE.into(), side)]));
        assert_eq!(merged.clashes.len(), 1);
        assert_eq!(merged.clashes[0].kind, ClashKind::File);
        merged.contents
    };
    // Deleted on one side.
    assert_eq!(pick([&base, &Value::Null, &theirs], Side::Mine), None);
    let kept = pick([&base, &Value::Null, &theirs], Side::Theirs);
    assert_eq!(kept, Some(theirs.to_string().into_bytes()));
    // Added by both.
    let kept = pick([&Value::Null, &base, &theirs], Side::Theirs);
    assert_eq!(kept, Some(theirs.to_string().into_bytes()));
    // Two layers with one id can't be told apart.
    let twice = screen(json!([text("a", "A"), text("a", "B")]));
    pick([&base, &twice, &theirs], Side::Mine);
    // Not a screen at all.
    pick([&base, &json!({ "a": 1 }), &theirs], Side::Mine);
}

#[test]
fn strings_merge_by_id() {
    let path = "strings/en.arb";
    let base = json!({ "@@locale": "en", "a": "A", "b": "B" });
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    mine["a"] = json!("Mine");
    mine["d"] = json!("D");
    theirs["b"] = json!("Theirs");
    theirs["c"] = json!("C");
    theirs["@c"] = json!({ "description": "New" });
    let merged = clean(path, &base, &mine, &theirs);
    let keys: Vec<&String> = merged.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["@@locale", "a", "b", "c", "@c", "d"]);
    assert_eq!(
        (&merged["a"], &merged["b"]),
        (&json!("Mine"), &json!("Theirs"))
    );

    theirs["a"] = json!("Other");
    let (clash, m, t) = one_clash(path, [&base, &mine, &theirs]);
    assert_eq!((&*clash.title, clash.kind), ("a", ClashKind::Value));
    assert_eq!((&m["a"], &t["a"]), (&json!("Mine"), &json!("Other")));
}

#[test]
fn sections_keep_what_both_added() {
    let file = "sections/onboarding.json";
    let section = |screens: Value, notes: Value| json!({ "format": "screens/0", "id": "onboarding", "name": "Onboarding", "screens": screens, "notes": notes });
    let base = section(json!(["verify", "welcome"]), json!({}));
    let mine = section(json!(["sign-up", "verify", "welcome"]), json!({}));
    let theirs = section(json!(["terms", "welcome"]), json!({}));
    // Both add at one spot, and one removes. The order means nothing.
    let merged = clean(file, &base, &mine, &theirs);
    assert_eq!(merged["screens"], json!(["sign-up", "terms", "welcome"]));
    let shuffled = section(json!(["welcome", "verify", "sign-up"]), json!({}));
    let merged = clean(file, &base, &shuffled, &theirs);
    assert_eq!(merged["screens"], json!(["sign-up", "terms", "welcome"]));

    // Notes with the same id are two notes, also when one side has the last
    // of the old ones deleted.
    let note = |text: &str| json!({ "text": text });
    let ids = json!(["welcome"]);
    let base = section(ids.clone(), json!({ "old": note("Old") }));
    let mine = section(ids.clone(), json!({ "goal": note("Mine") }));
    let theirs = section(
        ids.clone(),
        json!({ "old": note("Old"), "goal": note("Theirs") }),
    );
    let merged = clean(file, &base, &mine, &theirs);
    assert_eq!(
        merged["notes"],
        json!({ "goal": note("Mine"), "goal-2": note("Theirs") })
    );
    let none = section(ids.clone(), json!({}));
    let more = section(
        ids.clone(),
        json!({ "old": note("Old"), "new": note("New") }),
    );
    let merged = clean(file, &base, &none, &more);
    assert_eq!(merged["notes"], json!({ "new": note("New") }));

    // The same words changed by both is for a person to settle.
    let (mine, theirs) = (json!({ "old": note("A") }), json!({ "old": note("B") }));
    let sides = [&base, &section(ids.clone(), mine), &section(ids, theirs)];
    let (clash, picked_mine, picked_theirs) = one_clash(file, sides);
    assert_eq!(clash.title, "notes.old.text");
    assert_eq!(picked_mine["notes"]["old"]["text"], "A");
    assert_eq!(picked_theirs["notes"]["old"]["text"], "B");
}
