use screens_core::a11y::accessibility_tree;
use screens_core::model::{Role, Severity};
use screens_core::project::to_canonical_json;
use screens_core::resolve::resolve_screen;
use screens_core::validate::{validate_project, validate_screen};
use screens_core::{Diagnostic, Project};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const STARTER: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../examples/starter.screens"
);

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let dest = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &dest);
        } else {
            std::fs::copy(entry.path(), dest).unwrap();
        }
    }
}

/// A screen shown in light only. Values that aren't tokens are the same in
/// dark mode, where they would fail too.
fn light_only(doc: &mut Value) {
    doc["modes"] = json!({ "color-mode": "light" });
}

/// A copy of the starter project whose home screen is edited by `edit`.
fn starter_with(edit: impl FnOnce(&mut Value)) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("p.screens");
    copy_dir(Path::new(STARTER), &root);
    let home = root.join("screens/home.json");
    let mut doc: Value = serde_json::from_str(&std::fs::read_to_string(&home).unwrap()).unwrap();
    edit(&mut doc);
    std::fs::write(&home, serde_json::to_string_pretty(&doc).unwrap()).unwrap();
    (dir, root)
}

fn codes(diags: &[Diagnostic], severity: Severity) -> Vec<String> {
    diags
        .iter()
        .filter(|d| d.severity == severity)
        .map(|d| d.code.clone())
        .collect()
}

/// Finds a node by id anywhere in a screen document.
fn child<'a>(doc: &'a mut Value, id: &str) -> &'a mut Value {
    fn find<'a>(v: &'a mut Value, id: &str) -> Option<&'a mut Value> {
        for c in v.get_mut("children")?.as_array_mut()? {
            if c["id"] == id {
                return Some(c);
            }
            if let Some(found) = find(c, id) {
                return Some(found);
            }
        }
        None
    }
    find(doc, id).unwrap_or_else(|| panic!("no node {id}"))
}

#[test]
fn starter_project_is_valid() {
    let project = Project::open(STARTER).unwrap();
    let diags = validate_project(&project);
    assert!(codes(&diags, Severity::Error).is_empty(), "{diags:#?}");
}

#[test]
fn every_starter_screen_shows_the_system_breakpoints() {
    let project = Project::open(STARTER).unwrap();
    let (system, _) = screens_core::breakpoints::system_breakpoints(&project);
    let names: Vec<_> = system.iter().map(|b| b.name.as_str()).collect();
    assert!(!names.is_empty());
    for (id, screen) in &project.screens {
        let used: Vec<_> = screen.doc.breakpoints.keys().map(String::as_str).collect();
        let mut want = names.clone();
        want.sort();
        assert_eq!(used, want, "screen {id} should use every breakpoint");
    }
}

#[test]
fn starter_project_has_no_warnings() {
    let project = Project::open(STARTER).unwrap();
    assert!(
        project.screens.len() > 1,
        "the starter shows several screens"
    );
    let diags = validate_project(&project);
    assert!(diags.is_empty(), "{diags:#?}");
}

/// Examples use auto layout throughout, so they show how designs should be
/// built: no `x`/`y` and no `absolute`, in the base design or any breakpoint.
#[test]
fn starter_uses_only_auto_layout() {
    fn check(v: &Value, path: &str, found: &mut Vec<String>) {
        match v {
            Value::Object(map) => {
                for (k, child) in map {
                    if matches!(k.as_str(), "x" | "y" | "absolute") {
                        found.push(format!("{path}.{k}"));
                    }
                    check(child, &format!("{path}.{k}"), found);
                }
            }
            Value::Array(items) => {
                for (i, child) in items.iter().enumerate() {
                    check(child, &format!("{path}[{i}]"), found);
                }
            }
            _ => {}
        }
    }
    let project = Project::open(STARTER).unwrap();
    let mut found = Vec::new();
    let files = project
        .screens
        .values()
        .chain(project.templates.values())
        .map(|s| &s.path)
        .chain(project.components.values().map(|c| &c.path));
    for path in files {
        let doc: Value =
            serde_json::from_str(&std::fs::read_to_string(project.root.join(path)).unwrap())
                .unwrap();
        check(&doc, path, &mut found);
    }
    assert!(
        found.is_empty(),
        "absolute positions in examples: {found:?}"
    );
}

#[test]
fn starter_files_are_canonical() {
    let project = Project::open(STARTER).unwrap();
    for s in project.screens.values().chain(project.templates.values()) {
        let on_disk = std::fs::read_to_string(project.root.join(&s.path)).unwrap();
        assert_eq!(
            on_disk,
            to_canonical_json(&s.doc),
            "{} is not canonical",
            s.path
        );
    }
    for c in project.components.values() {
        let on_disk = std::fs::read_to_string(project.root.join(&c.path)).unwrap();
        assert_eq!(
            on_disk,
            to_canonical_json(&c.doc),
            "{} is not canonical",
            c.path
        );
    }
}

#[test]
fn instances_expand_with_props_and_variants() {
    let project = Project::open(STARTER).unwrap();
    let (screen, diags) = resolve_screen(&project, "home").unwrap();
    assert!(diags.is_empty(), "{diags:#?}");
    let secondary = screen
        .walk()
        .into_iter()
        .map(|(n, _)| n)
        .find(|n| n.id == "create-account")
        .unwrap();
    assert_eq!(secondary.component.as_deref(), Some("button"));
    assert_eq!(secondary.fill.unwrap().to_hex(), "#ffffff");
    // Placed by the actions stack: below the 48pt primary button and an 8pt gap, full width.
    assert_eq!(
        (
            secondary.rect.x,
            secondary.rect.y,
            secondary.rect.w,
            secondary.rect.h
        ),
        (24.0, 764.0, 342.0, 48.0)
    );
    let label = &secondary.children[0];
    assert_eq!(label.id, "create-account/label");
    assert_eq!(label.text.as_ref().unwrap().content, "Create account");
    assert_eq!(label.text.as_ref().unwrap().color.to_hex(), "#2457f5");
    // Centered by the button's row layout: (48 - 16 * 1.25) / 2 = 14.
    assert_eq!(label.rect.y, 764.0 + 14.0);
}

#[test]
fn accessibility_tree_reads_in_order() {
    let project = Project::open(STARTER).unwrap();
    let (screen, _) = resolve_screen(&project, "home").unwrap();
    let tree = accessibility_tree(&screen);
    assert_eq!(tree[0].role, Role::Heading);
    assert_eq!(tree[0].name, "Welcome back");
    assert!(
        tree.iter().all(|e| e.node != "logo"),
        "decorative logo must be hidden"
    );
    let buttons: Vec<_> = tree
        .iter()
        .filter(|e| e.role == Role::Button)
        .map(|e| e.name.as_str())
        .collect();
    assert_eq!(buttons, ["Sign in", "Create account"]);
}

#[test]
fn low_contrast_text_is_an_error() {
    let (_d, root) = starter_with(|doc| {
        child(doc, "subtitle")["style"]["color"] = json!("{color.neutral.200}");
    });
    let diags = validate_screen(&Project::open(&root).unwrap(), "home");
    assert!(
        codes(&diags, Severity::Error).contains(&"a11y-contrast".into()),
        "{diags:#?}"
    );
}

#[test]
fn contrast_accounts_for_the_shape_behind_text() {
    // Light text is fine on the accent-colored button but fails on the white page.
    let (_d, root) = starter_with(|doc| {
        light_only(doc);
        child(doc, "title")["style"]["color"] = json!("{color.text.onAccent}");
    });
    let diags = validate_screen(&Project::open(&root).unwrap(), "home");
    let contrast: Vec<_> = diags.iter().filter(|d| d.code == "a11y-contrast").collect();
    assert_eq!(contrast.len(), 1, "{diags:#?}");
    assert_eq!(contrast[0].node.as_deref(), Some("title"));
}

/// What the contrast checks say about pale gray text just under a banner whose
/// contents, `inside`, reach down behind it. The banner is 100 high.
fn contrast_under_a_banner(clip: bool, inside: Value) -> Vec<String> {
    let (_d, root) = starter_with(|doc| {
        light_only(doc);
        doc["children"] = json!([
            { "id": "banner", "type": "frame", "width": 390, "height": 100, "clip": clip,
              "children": [inside] },
            { "id": "below", "type": "text", "x": 16, "y": 120, "text": "Below",
              "style": { "color": "#aaaaaa" } }
        ]);
    });
    validate_screen(&Project::open(&root).unwrap(), "home")
        .into_iter()
        .filter(|d| d.code.starts_with("a11y-contrast") && d.node.as_deref() == Some("below"))
        .map(|d| d.code.to_string())
        .collect()
}

#[test]
fn contrast_leaves_out_what_a_frame_crops() {
    let photo = json!({ "id": "photo", "type": "image", "src": "assets/logo.png",
        "width": 390, "height": 300, "a11y": { "hidden": true } });
    let dark = json!({ "id": "dark", "type": "rect", "width": 390, "height": 300,
        "fill": "#000000" });
    // The outer frame is what crops here, not the one the image is in.
    let nested = json!({ "id": "inner", "type": "frame", "width": 390, "height": 300,
        "children": [photo.clone()] });

    // Only the white page is behind the text, so its low contrast is an error.
    for inside in [&photo, &dark, &nested] {
        assert_eq!(
            contrast_under_a_banner(true, inside.clone()),
            ["a11y-contrast"],
            "{inside}"
        );
    }
    // Without cropping, they really are behind it.
    for inside in [&photo, &nested] {
        assert_eq!(
            contrast_under_a_banner(false, inside.clone()),
            ["a11y-contrast-unknown"],
            "{inside}"
        );
    }
    assert!(contrast_under_a_banner(false, dark).is_empty());
}

#[test]
fn contrast_checks_raw_colors_in_modern_formats() {
    // Near-white OKLCH text fails on the white page; near-black P3 text passes.
    for (color, fails) in [
        ("oklch(0.95 0.02 250)", true),
        ("color(display-p3 0.1 0.1 0.15)", false),
        ("hsl(0 0% 20%)", false),
    ] {
        let (_d, root) = starter_with(|doc| {
            light_only(doc);
            child(doc, "title")["style"]["color"] = json!(color);
        });
        let diags = validate_screen(&Project::open(&root).unwrap(), "home");
        let errors = codes(&diags, Severity::Error);
        assert!(!errors.contains(&"bad-value".into()), "{color}: {diags:#?}");
        assert_eq!(
            errors.contains(&"a11y-contrast".into()),
            fails,
            "{color}: {diags:#?}"
        );
    }
}

#[test]
fn images_need_a_label_or_hidden() {
    let (_d, root) = starter_with(|doc| {
        doc["children"].as_array_mut().unwrap().push(json!({
            "id": "hero", "type": "image", "x": 0, "y": 400, "width": 390, "height": 200, "src": "assets/hero.png"
        }));
    });
    let diags = validate_screen(&Project::open(&root).unwrap(), "home");
    assert!(
        codes(&diags, Severity::Error).contains(&"a11y-image-label".into()),
        "{diags:#?}"
    );
}

#[test]
fn small_targets_are_flagged() {
    let (_d, root) = starter_with(|doc| {
        child(doc, "sign-in")["height"] = json!(20);
    });
    let diags = validate_screen(&Project::open(&root).unwrap(), "home");
    assert!(
        codes(&diags, Severity::Error).contains(&"a11y-target-size".into()),
        "{diags:#?}"
    );

    let (_d, root) = starter_with(|doc| {
        child(doc, "sign-in")["height"] = json!(36);
    });
    let diags = validate_screen(&Project::open(&root).unwrap(), "home");
    assert!(
        codes(&diags, Severity::Warning).contains(&"a11y-target-size".into()),
        "{diags:#?}"
    );
}

#[test]
fn strict_tokens_reject_raw_values() {
    let (_d, root) = starter_with(|doc| {
        child(doc, "card")["fill"] = json!("#f5f6f8");
    });
    let diags = validate_screen(&Project::open(&root).unwrap(), "home");
    assert!(
        codes(&diags, Severity::Error).contains(&"raw-value".into()),
        "{diags:#?}"
    );
}

#[test]
fn bad_references_are_reported() {
    let (_d, root) = starter_with(|doc| {
        child(doc, "card")["fill"] = json!("{color.nope}");
        child(doc, "sign-in")["props"] = json!({ "label": "Go", "variant": "huge", "size": 3 });
    });
    let errors = codes(
        &validate_screen(&Project::open(&root).unwrap(), "home"),
        Severity::Error,
    );
    for code in ["token", "bad-prop", "unknown-prop"] {
        assert!(
            errors.contains(&code.to_string()),
            "missing {code} in {errors:?}"
        );
    }
}

#[test]
fn duplicate_ids_are_reported() {
    let (_d, root) = starter_with(|doc| {
        child(doc, "subtitle")["id"] = json!("title");
    });
    let errors = codes(
        &validate_screen(&Project::open(&root).unwrap(), "home"),
        Severity::Error,
    );
    assert!(errors.contains(&"duplicate-id".into()), "{errors:?}");
}

#[test]
fn code_sources_are_checked_against_code_root() {
    let (_d, root) = starter_with(|_| {});
    let manifest = root.join("screens.json");
    let mut m: Value = serde_json::from_str(&std::fs::read_to_string(&manifest).unwrap()).unwrap();
    m["codeRoot"] = json!("app-code");
    std::fs::write(&manifest, m.to_string()).unwrap();
    std::fs::create_dir_all(root.join("app-code/app")).unwrap();
    std::fs::write(
        root.join("app-code/app/page.tsx"),
        "export default function Page() {}",
    )
    .unwrap();
    let diags = validate_project(&Project::open(&root).unwrap());
    let missing: Vec<_> = diags
        .iter()
        .filter(|d| d.code == "code-source")
        .filter_map(|d| d.file.as_deref())
        .collect();
    // Home's page.tsx exists; the other screens and the component sources do not.
    assert_eq!(
        missing,
        [
            "components/button.json",
            "components/list-group.json",
            "components/list-row.json",
            "components/nav-bar.json",
            "screens/settings.json",
            "screens/whats-new.json",
        ],
        "{diags:#?}"
    );
}

#[test]
fn code_sources_are_not_checked_without_code_root() {
    let diags = validate_project(&Project::open(STARTER).unwrap());
    assert!(diags.iter().all(|d| d.code != "code-source"), "{diags:#?}");
}

#[test]
fn canvas_background_round_trips_and_is_checked() {
    let (_dir, root) = starter_with(|_| {});
    let before = std::fs::read_to_string(root.join("screens.json")).unwrap();
    let mut project = Project::open(&root).unwrap();
    assert_eq!(project.manifest.canvas.background, None);
    // Saving an untouched manifest changes nothing, and no `canvas` key appears.
    project.save_manifest().unwrap();
    assert_eq!(
        std::fs::read_to_string(root.join("screens.json")).unwrap(),
        before
    );

    project.manifest.canvas.background = Some("oklch(0.95 0.01 280)".into());
    project.save_manifest().unwrap();
    let reopened = Project::open(&root).unwrap();
    assert_eq!(
        reopened.manifest.canvas.background.as_deref(),
        Some("oklch(0.95 0.01 280)")
    );
    assert!(
        validate_project(&reopened)
            .iter()
            .all(|d| d.code != "bad-value")
    );

    // Dark falls back to light until it has its own color.
    assert_eq!(
        reopened.manifest.canvas.background_for(true),
        Some("oklch(0.95 0.01 280)")
    );
    project.manifest.canvas.background_dark = Some("#1c1c1e".into());
    assert_eq!(
        project.manifest.canvas.background_for(true),
        Some("#1c1c1e")
    );

    project.manifest.canvas.background_dark = Some("not a color".into());
    project.save_manifest().unwrap();
    let bad = validate_project(&Project::open(&root).unwrap());
    let d = bad.iter().find(|d| d.code == "bad-value").expect("flagged");
    assert!(d.message.contains("backgroundDark"), "{}", d.message);
    assert_eq!(d.severity, Severity::Error);
    assert_eq!(d.file.as_deref(), Some("screens.json"));
}

#[test]
fn create_component_moves_a_layer_into_a_component() {
    use screens_core::edit::create_component;
    let (_dir, root) = starter_with(|_| {});
    let mut project = Project::open(&root).unwrap();

    // Layers inside `page` change at breakpoints, so it can't move yet.
    let err = create_component(&mut project, "home", "page", "page-shell", "Page shell")
        .unwrap_err()
        .to_string();
    assert!(err.contains("breakpoint"), "{err}");
    // Instances and taken ids are refused.
    assert!(create_component(&mut project, "home", "sign-in", "x", "X").is_err());
    assert!(create_component(&mut project, "home", "card", "button", "X").is_err());

    create_component(&mut project, "home", "card", "news-card", "News card").unwrap();
    let reopened = Project::open(&root).unwrap();
    let c = &reopened.components["news-card"].doc;
    assert_eq!(c.root.id, "news-card");
    // `card-title` and `card-body` became props, named in camel case.
    let mut props: Vec<&String> = c.props.keys().collect();
    props.sort();
    assert_eq!(props, ["cardBody", "cardTitle"]);
    let errors: Vec<_> = validate_project(&reopened)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn a_new_components_props_can_be_named() {
    use screens_core::edit::{create_component_with_props, insert_node};
    let (_dir, root) = starter_with(|_| {});
    let mut project = Project::open(&root).unwrap();
    let text = |id: &str, text: &str| {
        json!({ "id": id, "type": "text", "text": text,
            "style": { "typography": "{typography.body}", "color": "{color.text.primary}" } })
    };
    let node = json!({ "id": "forgot", "type": "frame", "width": "fill", "height": 48,
        "layout": { "direction": "row" }, "a11y": { "role": "group", "label": "Forgot it?" },
        "children": [text("forgot-label", "Forgot it?"), text("label", "Later"),
            { "id": "dot", "type": "rect", "width": 8, "height": 8, "fill": "{color.text.primary}",
              "a11y": { "role": "image", "label": "New" } }] });
    let node = serde_json::from_value(node).unwrap();
    insert_node(&mut project, "home", Some("content"), None, node).unwrap();
    let before = std::fs::read(root.join("screens/home.json")).unwrap();
    let make = |project: &mut Project, props: Value| {
        let props = serde_json::from_value(props).unwrap();
        create_component_with_props(project, "home", "forgot", "text-link", "Text link", &props)
            .map_err(|e| e.to_string())
    };
    for (props, why) in [
        (json!({ "a": { "node": "gone" } }), "no layer `gone`"),
        (json!({ "a": { "node": "title" } }), "no layer `title`"),
        (json!({ "a": { "node": "dot" } }), "`dot` has no `text`"),
        (
            json!({ "a": { "node": "dot", "field": "fill" } }),
            "not `fill`",
        ),
        (json!({ "a-b": { "node": "label" } }), "not a name"),
        (
            json!({ "a": { "node": "label" }, "b": { "node": "label" } }),
            "a prop already",
        ),
    ] {
        let e = make(&mut project, props).unwrap_err();
        assert!(e.contains(why), "{why}: {e}");
    }
    assert_eq!(
        std::fs::read(root.join("screens/home.json")).unwrap(),
        before
    );
    assert!(!root.join("components/text-link.json").exists());

    let props = json!({ "label": { "node": "forgot-label" }, "badge": { "node": "dot", "field": "a11y.label" } });
    make(&mut project, props).unwrap();
    let reopened = Project::open(&root).unwrap();
    let c = &reopened.components["text-link"].doc;
    let default = |prop: &str| c.props[prop].default.clone().unwrap();
    // The layer `label` was not named, and gives way to the one that was.
    let names: Vec<&String> = c.props.keys().collect();
    assert_eq!(names, ["badge", "label", "label2"]);
    assert_eq!(default("label"), "Forgot it?");
    assert_eq!(default("label2"), "Later");
    assert_eq!(default("badge"), "New");
    // The component's own name repeats a text, so it follows that one.
    let of = |node: &screens_core::model::Node| node.a11y.clone().unwrap().label.unwrap();
    assert_eq!(of(&c.root), "{props.label}");
    assert_eq!(of(&c.root.children[2]), "{props.badge}");
    let found = validate_project(&reopened);
    assert!(
        found.iter().all(|d| d.severity != Severity::Error),
        "{found:?}"
    );
}

#[test]
fn comments_live_in_the_screen_and_never_change_it() {
    use screens_core::edit::{add_comment, remove_comment, resolve_comment};
    use screens_core::model::Comment;
    let (_dir, root) = starter_with(|_| {});
    let mut project = Project::open(&root).unwrap();
    let before = validate_screen(&project, "home");
    let comment = |node: Option<&str>, text: &str| Comment {
        id: String::new(),
        node: node.map(str::to_owned),
        x: None,
        y: None,
        w: None,
        h: None,
        text: text.into(),
        author: Some("Mike".into()),
        created: None,
        resolved: false,
        replies: Vec::new(),
    };
    let a = add_comment(
        &mut project,
        "home",
        comment(Some("title"), "Shorter title?"),
    )
    .unwrap();
    let b = add_comment(&mut project, "home", comment(None, "Try a darker card")).unwrap();
    assert_eq!((a.as_str(), b.as_str()), ("c1", "c2"));
    assert!(add_comment(&mut project, "home", comment(Some("nope"), "x")).is_err());
    assert!(add_comment(&mut project, "home", comment(None, "  ")).is_err());
    // An area needs a point and both sizes.
    let area = |w: Option<f64>, h: Option<f64>| Comment {
        x: Some(16.0),
        y: Some(560.0),
        w,
        h,
        ..comment(None, "More room here")
    };
    assert!(add_comment(&mut project, "home", area(Some(100.0), None)).is_err());
    assert!(add_comment(&mut project, "home", area(Some(-1.0), Some(5.0))).is_err());
    let c = add_comment(&mut project, "home", area(Some(343.0), Some(120.0))).unwrap();
    remove_comment(&mut project, "home", &c).unwrap();
    // Replies go on the comment's thread, in order.
    let reply = |text: &str| screens_core::model::Reply {
        text: text.into(),
        author: Some("Agent".into()),
        created: None,
    };
    screens_core::edit::reply_comment(&mut project, "home", "c1", reply("Shortened it")).unwrap();
    assert!(screens_core::edit::reply_comment(&mut project, "home", "c1", reply(" ")).is_err());
    assert!(screens_core::edit::reply_comment(&mut project, "home", "c9", reply("x")).is_err());
    resolve_comment(&mut project, "home", "c1", true).unwrap();
    remove_comment(&mut project, "home", "c2").unwrap();

    let reopened = Project::open(&root).unwrap();
    let comments = &reopened.screens["home"].doc.comments;
    assert_eq!(comments.len(), 1);
    assert!(comments[0].resolved);
    assert_eq!(comments[0].replies.len(), 1);
    assert_eq!(comments[0].replies[0].text, "Shortened it");
    // Comments add no diagnostics while their layer exists.
    assert_eq!(validate_screen(&reopened, "home"), before);
}

#[test]
fn new_screens_start_from_templates() {
    use screens_core::edit::{screen_from_template, templates, write_screen};
    let (_dir, root) = starter_with(|_| {});
    let mut project = Project::open(&root).unwrap();
    let ids: Vec<String> = templates(&project).into_iter().map(|t| t.id).collect();
    assert_eq!(ids, ["blank", "form", "list"]);

    // Every template makes a screen with no errors, at another size too.
    for (i, id) in ids.iter().enumerate() {
        let new_id = format!("new-{id}");
        let screen = screen_from_template(
            &project,
            Some(id),
            &new_id,
            "New",
            Some(820.0),
            Some(1180.0),
        )
        .unwrap();
        assert_eq!((screen.width, screen.height), (820.0, 1180.0));
        if id == "blank" {
            assert_eq!(screen.fill.as_ref().unwrap().0, "{color.surface.default}");
        }
        // The page frame follows the new size.
        let page = &screen.children[0];
        assert_eq!(
            serde_json::to_value(&page.width).unwrap(),
            json!(820.0),
            "{id}"
        );
        write_screen(&mut project, screen).unwrap();
        let errors: Vec<_> = validate_screen(&project, &new_id)
            .into_iter()
            .filter(|d| d.severity == Severity::Error)
            .collect();
        assert!(errors.is_empty(), "template {id}: {errors:?}");
        assert!(root.join(format!("screens/new-{id}.json")).is_file(), "{i}");
    }

    // An existing id or unknown template is refused.
    assert!(screen_from_template(&project, None, "home", "Home", None, None).is_err());
    assert!(screen_from_template(&project, Some("nope"), "x", "X", None, None).is_err());
}

#[test]
fn screens_follow_the_manifest_order_then_file_names() {
    use screens_core::edit::reorder_screen;
    let (_dir, root) = starter_with(|_| {});
    let mut project = Project::open(&root).unwrap();
    // Unlisted screens go by file name.
    assert_eq!(project.screen_order(), ["home", "settings", "whats-new"]);

    reorder_screen(&mut project, "whats-new", 0).unwrap();
    assert_eq!(project.screen_order(), ["whats-new", "home", "settings"]);
    reorder_screen(&mut project, "whats-new", 99).unwrap();
    assert_eq!(project.screen_order(), ["home", "settings", "whats-new"]);
    assert!(reorder_screen(&mut project, "nope", 0).is_err());

    // Saved in screens.json, not in file names.
    reorder_screen(&mut project, "settings", 0).unwrap();
    let reopened = Project::open(&root).unwrap();
    assert_eq!(reopened.manifest.screens, ["settings", "home", "whats-new"]);
    assert!(root.join("screens/settings.json").is_file());
    assert!(
        validate_project(&reopened)
            .iter()
            .all(|d| d.code != "screen-order")
    );

    // A stale or repeated id is a warning and is skipped.
    let (_dir, root) = starter_with(|_| {});
    let manifest = root.join("screens.json");
    let mut m: Value = serde_json::from_str(&std::fs::read_to_string(&manifest).unwrap()).unwrap();
    m["screens"] = json!(["gone", "settings", "settings"]);
    std::fs::write(&manifest, m.to_string()).unwrap();
    let project = Project::open(&root).unwrap();
    assert_eq!(project.screen_order(), ["settings", "home", "whats-new"]);
    let codes: Vec<String> = validate_project(&project)
        .into_iter()
        .filter(|d| d.code == "screen-order")
        .map(|d| d.message)
        .collect();
    assert_eq!(codes.len(), 2, "{codes:?}");
}

#[test]
fn a_screen_listed_twice_apart_keeps_its_first_place() {
    use screens_core::edit::reorder_screen;
    // Git can merge two moves of one screen cleanly and leave it listed twice.
    let (_dir, root) = starter_with(|_| {});
    let manifest = root.join("screens.json");
    let mut m: Value = serde_json::from_str(&std::fs::read_to_string(&manifest).unwrap()).unwrap();
    m["screens"] = json!(["home", "settings", "home"]);
    std::fs::write(&manifest, m.to_string()).unwrap();
    let mut project = Project::open(&root).unwrap();
    let warnings = |project: &Project| -> Vec<String> {
        validate_project(project)
            .into_iter()
            .filter(|d| d.code == "screen-order")
            .map(|d| d.message)
            .collect()
    };

    assert_eq!(project.screen_order(), ["home", "settings", "whats-new"]);
    assert_eq!(warnings(&project), ["`screens` lists `home` twice"]);

    // Moving another screen saves the list without the repeat.
    reorder_screen(&mut project, "whats-new", 0).unwrap();
    let reopened = Project::open(&root).unwrap();
    assert_eq!(reopened.manifest.screens, ["whats-new", "home", "settings"]);
    assert!(warnings(&reopened).is_empty());
}

#[test]
fn promote_to_token_turns_a_raw_value_into_a_token() {
    use screens_core::edit::promote_to_token;
    let (_dir, root) = starter_with(|doc| {
        light_only(doc);
        let card = child(doc, "card");
        card["fill"] = json!("oklch(0.97 0.01 250)");
        card["radius"] = json!(12);
    });
    let mut project = Project::open(&root).unwrap();

    // Taken names, groups and token references are refused.
    for (field, path) in [
        ("fill", "color.surface.subtle"),
        ("fill", "color.surface"),
        ("fill", "color..x"),
        ("fill", "color.{x}"),
        ("layout.gap", "space.new"),
    ] {
        assert!(
            promote_to_token(&mut project, "home", "card", field, path, None).is_err(),
            "{field} → {path}"
        );
    }

    let file = promote_to_token(
        &mut project,
        "home",
        "card",
        "fill",
        "color.surface.card",
        None,
    )
    .unwrap();
    promote_to_token(&mut project, "home", "card", "radius", "radius.card", None).unwrap();

    let reopened = Project::open(&root).unwrap();
    // The token joins the file and group of its neighbors, typed by the group.
    let token = reopened.tokens.get("color.surface.card").expect("saved");
    assert_eq!(token.file, file);
    assert_eq!(token.kind.as_deref(), Some("color"));
    assert_eq!(token.value["colorSpace"], "oklch");
    assert_eq!(token.value["components"], json!([0.97, 0.01, 250.0]));
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(
        !text.contains("\"$type\": \"color\",\n          \"$value\""),
        "{text}"
    );
    let radius = reopened.tokens.get("radius.card").expect("saved");
    assert_eq!(radius.value, json!({ "value": 12, "unit": "px" }));
    assert_eq!(reopened.tokens.dimension("radius.card").unwrap(), 12.0);

    // The layer now uses the tokens, and the file stays canonical.
    let doc = serde_json::to_value(&reopened.screens["home"].doc).unwrap();
    let card = find_node(&doc, "card");
    assert_eq!(card["fill"], "{color.surface.card}");
    assert_eq!(card["radius"], "{radius.card}");
    assert_eq!(
        text,
        to_canonical_json(&serde_json::from_str::<Value>(&text).unwrap())
    );
    let errors = codes(&validate_project(&reopened), Severity::Error);
    assert!(errors.is_empty(), "{errors:?}");

    // At a breakpoint, a value it overrides becomes the token there and the
    // base design is left alone.
    let mut project = reopened;
    screens_core::edit::set_field_at(
        &mut project,
        "home",
        "card",
        "radius",
        json!(20),
        Some("md"),
    )
    .unwrap();
    promote_to_token(
        &mut project,
        "home",
        "card",
        "radius",
        "radius.wide",
        Some("md"),
    )
    .unwrap();
    let doc = &project.screens["home"].doc;
    assert_eq!(
        doc.breakpoints["md"].overrides["card"]["radius"],
        "{radius.wide}"
    );
    let base = serde_json::to_value(doc).unwrap();
    assert_eq!(find_node(&base, "card")["radius"], "{radius.card}");
}

fn find_node<'a>(node: &'a Value, id: &str) -> &'a Value {
    if node["id"] == id {
        return node;
    }
    node["children"]
        .as_array()
        .into_iter()
        .flatten()
        .find_map(|c| {
            let found = find_node(c, id);
            (found["id"] == id).then_some(found)
        })
        .unwrap_or(&Value::Null)
}

#[test]
fn a11y_annotations_number_every_announced_element_inside_the_screen() {
    use screens_core::color::{Color, contrast_ratio};
    use screens_core::display::{ANNOTATION_BADGE, ANNOTATION_COLOR, DrawOp, a11y_annotations};
    let project = Project::open(STARTER).unwrap();
    let (screen, _) = resolve_screen(&project, "home").unwrap();
    let order = accessibility_tree(&screen);
    let ops = a11y_annotations(&screen, &order);
    let labels: Vec<String> = ops
        .iter()
        .filter_map(|op| match op {
            DrawOp::Text { text, .. } => Some(text.content.clone()),
            _ => None,
        })
        .collect();
    let want: Vec<String> = (1..=order.len()).map(|i| i.to_string()).collect();
    assert_eq!(labels, want);
    let badges: Vec<_> = ops
        .iter()
        .filter_map(|op| match op {
            DrawOp::Shape {
                rect,
                ellipse: true,
                ..
            } => Some(*rect),
            _ => None,
        })
        .collect();
    assert_eq!(badges.len(), order.len());
    for (i, a) in badges.iter().enumerate() {
        assert!(
            a.x >= 0.0 && a.y >= 0.0 && a.x + a.w <= screen.width && a.y + a.h <= screen.height
        );
        assert_eq!(a.w, ANNOTATION_BADGE);
        for b in &badges[i + 1..] {
            let apart =
                a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
            assert!(apart, "badges overlap: {a:?} {b:?}");
        }
    }
    // White badge numbers meet WCAG AA for small text.
    assert!(contrast_ratio(Color::WHITE, ANNOTATION_COLOR) >= 4.5);
}

#[test]
fn tokens_are_created_beside_their_neighbors() {
    use screens_core::edit::create_tokens;
    let dir = tempfile::tempdir().unwrap();
    copy_dir(Path::new(STARTER), dir.path());
    let root = dir.path();
    let mut project = Project::open(root).unwrap();
    let make = |project: &mut Project, tokens: Value| {
        let tokens = serde_json::from_value(tokens).unwrap();
        create_tokens(project, &tokens).map_err(|e| e.to_string())
    };
    // An alias can come before the token it is of, and has its type.
    let new = json!({
        "color.a.alias": "{color.surface.success}",
        "color.surface.success": "#dcf5e4",
        "space.page": 20,
        "opacity.scrim": { "$type": "number", "$value": 0.6, "$description": "Behind a dialog" },
    });
    let files = make(&mut project, new).unwrap();
    assert_eq!(files, [root.join("tokens/base.tokens.json")]);
    for project in [&project, &Project::open(root).unwrap()] {
        let tokens = &project.tokens;
        let color = tokens.color("color.a.alias").unwrap();
        assert_eq!(
            color.to_hex(),
            tokens.color("color.surface.success").unwrap().to_hex()
        );
        let alias = tokens.get("color.a.alias").unwrap();
        assert_eq!(alias.value, "{color.surface.success}");
        assert_eq!(
            tokens.kind_of("color.a.alias").unwrap().as_deref(),
            Some("color")
        );
        assert_eq!(tokens.dimension("space.page").unwrap(), 20.0);
        let scrim = tokens.get("opacity.scrim").unwrap();
        assert_eq!(scrim.description.as_deref(), Some("Behind a dialog"));
        assert_eq!(scrim.kind.as_deref(), Some("number"));
        assert!(validate_project(project).is_empty());
    }
    for (path, value, why) in [
        ("space.md", json!(4), "already exists"),
        ("color.surface", json!("#fff"), "already a group"),
        ("color.x", json!("greenish"), "not a CSS color"),
        ("color.x", json!("{color.gone}"), "no token `color.gone`"),
        ("color.x", json!("{color.x}"), "loop"),
        ("color.x", json!(true), "give a CSS color"),
        (
            "color.x",
            json!({ "value": "#fff" }),
            "unknown field `value`",
        ),
        (
            "color.x",
            json!({ "$type": "colour", "$value": "#fff" }),
            "no type `colour`",
        ),
        ("color.x", json!({ "$type": "color" }), "missing `$value`"),
        (
            "color.x",
            json!({ "$type": "color", "$value": 4 }),
            "a CSS color or",
        ),
        (
            "color.x",
            json!({ "$type": "dimension", "$value": "{color.text.primary}" }),
            "is a color",
        ),
    ] {
        let e = make(&mut project, json!({ path: value })).unwrap_err();
        assert!(e.contains(why) && e.contains(path), "{why}: {e}");
    }
}
