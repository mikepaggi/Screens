//! A project that uses the design system in another folder.

use screens_core::Project;
use screens_core::design_system::design_system;
use screens_core::edit::{add_token, extract_component_string, promote_to_token};
use screens_core::resolve::resolve_screen;
use screens_core::validate::validate_project;
use serde_json::{Value as Json, json};
use std::path::{Path, PathBuf};

fn write(root: &Path, path: &str, doc: &Json) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, doc.to_string()).unwrap();
}

fn read(root: &Path, path: &str) -> Json {
    serde_json::from_str(&std::fs::read_to_string(root.join(path)).unwrap()).unwrap()
}

fn color(name: &str, value: &str) -> Json {
    json!({ "color": { "$type": "color", name: { "$value": value } } })
}

fn component(id: &str, root: Json) -> Json {
    json!({ "format": "screens/0", "id": id, "name": id, "root": root })
}

/// `app` uses `system` beside it. The library has tokens and a card.
fn folders() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let (app, system) = (dir.path().join("app"), dir.path().join("system"));
    write(
        &app,
        "screens.json",
        &json!({ "format": "screens/0", "name": "App", "libraries": [{ "path": "../system" }] }),
    );
    write(
        &app,
        "screens/home.json",
        &json!({ "format": "screens/0", "id": "home", "name": "Home", "width": 400, "height": 400, "children": [
            { "id": "card", "type": "instance", "component": "card", "x": 0, "y": 0 },
            { "id": "box", "type": "rect", "x": 0, "y": 200, "width": 50, "height": 50, "fill": "#123456" }
        ] }),
    );
    write(
        &system,
        "tokens/base.tokens.json",
        &json!({ "color": { "$type": "color",
            "ink": { "$value": "#111111" },
            "card": { "$value": "{color.ink}" } } }),
    );
    write(
        &system,
        "components/card.json",
        &component(
            "card",
            json!({ "id": "root", "type": "rect", "width": 100, "height": 100, "fill": "{color.card}" }),
        ),
    );
    (dir, app, system)
}

fn errors(p: &Project) -> Vec<String> {
    let all = validate_project(p).into_iter();
    let errors = all.filter(|d| d.severity == screens_core::Severity::Error);
    errors.map(|d| d.to_string()).collect()
}

fn hex(p: &Project, token: &str) -> String {
    p.tokens.color(token).unwrap().to_hex()
}

#[test]
fn screens_and_systems_resolve_the_same_library_without_a_screen() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    let library = dir.path().join("system");
    write(
        &app,
        "screens.json",
        &json!({ "format": "screens/0", "name": "App", "libraries": [{ "path": "../system" }] }),
    );
    let file = "tokens/base.tokens.json";
    write(
        &library,
        file,
        &json!({ "color": { "$type": "color",
            "brand": { "$value": "#14532d" },
            "link": { "$value": "{color.brand}" } } }),
    );
    let mut tokens = systems_core::tokens::TokenSet::default();
    tokens.load_file(&library.join(file)).unwrap();
    let link = tokens.color("color.link").unwrap();
    assert_eq!(link.to_hex(), "#14532d");

    let project = Project::open(&app).unwrap();
    assert_eq!(errors(&project), Vec::<String>::new());
    assert_eq!(project.tokens.color("color.link").unwrap(), link);

    // A consumer override changes the alias in Screens only.
    write(&app, "tokens/own.tokens.json", &color("brand", "#123456"));
    let project = Project::open(&app).unwrap();
    assert_eq!(hex(&project, "color.link"), "#123456");
    assert_eq!(read(&library, file)["color"]["brand"]["$value"], "#14532d");
}

#[test]
fn tokens_and_components_come_from_the_library() {
    let (_dir, app, _) = folders();
    let p = Project::open(&app).unwrap();
    assert_eq!(errors(&p), Vec::<String>::new());
    assert_eq!(hex(&p, "color.card"), "#111111");
    let card = &p.components["card"];
    assert_eq!(card.path, "../system/components/card.json");
    assert!(p.in_library(&card.path));
    assert!(!p.in_library("screens/home.json"));
    assert_eq!(
        serde_json::to_value(design_system(&p)).unwrap(),
        json!({
            "library": { "path": "../system", "overrides": [] },
            "files": [{ "file": "../system/tokens/base.tokens.json", "tokens": 2, "library": true }],
            "tokens": 2
        })
    );
}

#[test]
fn the_projects_token_wins_and_the_librarys_aliases_follow_it() {
    let (_dir, app, _) = folders();
    write(&app, "tokens/own.tokens.json", &color("ink", "#ff0000"));
    let p = Project::open(&app).unwrap();
    assert_eq!(hex(&p, "color.card"), "#ff0000");
    let used = p.library.as_ref().unwrap();
    assert_eq!(used.overrides.iter().collect::<Vec<_>>(), ["color.ink"]);
}

#[test]
fn a_library_is_planned_attached_and_detached() {
    use screens_core::library::{plan_library, set_library};
    use screens_core::resolve::EstimateMeasurer;
    let (dir, app, system) = folders();
    let with = std::fs::read_to_string(app.join("screens.json")).unwrap();
    let without = json!({ "format": "screens/0", "name": "App" });
    write(&app, "screens.json", &without);
    write(&app, "tokens/own.tokens.json", &color("ink", "#ff0000"));
    write(&system, "tokens/x.resolver.json", &resolver("System"));
    write(&system, "tokens/dark.tokens.json", &color("ink", "#eeeeee"));
    let mut p = Project::open(&app).unwrap();
    assert_ne!(errors(&p), Vec::<String>::new());

    // A full path becomes one that works on another computer.
    let full = system.to_str().unwrap();
    let plan = plan_library(&p, Some(full), &EstimateMeasurer).unwrap();
    assert_eq!(
        serde_json::to_value(&plan).unwrap(),
        json!({ "path": "../system", "replaces": null, "tokens": 2, "components": ["card"],
            "collections": ["theme"], "overrides": ["color.ink"], "problems": [] })
    );
    assert_eq!(read(&app, "screens.json"), without);
    set_library(&mut p, Some(full)).unwrap();
    assert_eq!(
        read(&app, "screens.json")["libraries"],
        serde_json::from_str::<Json>(&with).unwrap()["libraries"]
    );
    for p in [&p, &Project::open(&app).unwrap()] {
        assert_eq!(errors(p), Vec::<String>::new());
    }

    let plan = plan_library(&p, None, &EstimateMeasurer).unwrap();
    assert_eq!(
        (plan.path, plan.replaces.as_deref()),
        (None, Some("../system"))
    );
    assert_eq!((plan.tokens, plan.components), (2, vec!["card".to_owned()]));
    assert!(plan.problems.iter().any(|d| d.code == "unknown-component"));

    std::fs::create_dir(dir.path().join("empty")).unwrap();
    for (path, says) in [
        (Some("../system/"), "already"),
        (Some("../nowhere"), "no folder"),
        (Some("../empty"), "not a design system"),
        (Some("."), "this project"),
        (Some(""), "needs a `path`"),
    ] {
        let e = plan_library(&p, path, &EstimateMeasurer).unwrap_err();
        assert!(e.to_string().contains(says), "{path:?}: {e}");
    }
    set_library(&mut p, None).unwrap();
    assert_eq!(read(&app, "screens.json").get("libraries"), None);
    assert!(set_library(&mut p, None).is_err());
    assert!(system.join("components/card.json").exists());
}

fn resolver(name: &str) -> Json {
    json!({ "version": "2025.10", "name": name,
        "sets": { "base": { "sources": [{ "$ref": "base.tokens.json" }] } },
        "modifiers": { "theme": { "default": "light", "contexts": {
            "light": [], "dark": [{ "$ref": "dark.tokens.json" }] } } },
        "resolutionOrder": [{ "$ref": "#/sets/base" }, { "$ref": "#/modifiers/theme" }] })
}

fn dark() -> screens_core::Modes {
    [("theme".to_owned(), "dark".to_owned())].into()
}

#[test]
fn the_librarys_modes_apply_and_the_projects_token_wins_in_each() {
    let (_dir, app, system) = folders();
    write(&system, "tokens/x.resolver.json", &resolver("System"));
    write(&system, "tokens/dark.tokens.json", &color("ink", "#eeeeee"));
    let mut p = Project::open(&app).unwrap();
    assert_eq!(p.modes.name.as_deref(), Some("System"));
    let ink = |p: &Project| p.tokens_in(&dark()).color("color.ink").unwrap().to_hex();
    assert_eq!(ink(&p), "#eeeeee");
    let standalone = systems_core::modes::open_library(&system, "breakpoint").unwrap();
    for modes in [dark(), p.modes.defaults()] {
        let shared = standalone.system.tokens(&modes);
        let consumer = p.tokens_in(&modes);
        assert_eq!(
            shared.color("color.card").unwrap(),
            consumer.color("color.card").unwrap()
        );
    }

    // A first token of the project's own goes in its own folder.
    let file = add_token(&mut p, "color.brand", "color", json!("#00ff00")).unwrap();
    assert_eq!(file, app.join("tokens/tokens.tokens.json"));
    let again = Project::open(&app).unwrap();
    for p in [&p, &again] {
        let tokens = p.tokens_in(&dark());
        assert_eq!(tokens.color("color.brand").unwrap().to_hex(), "#00ff00");
    }

    write(&app, "tokens/tokens.tokens.json", &color("ink", "#ff0000"));
    let p = Project::open(&app).unwrap();
    assert_eq!(
        (ink(&p), hex(&p, "color.ink")),
        ("#ff0000".into(), "#ff0000".into())
    );
}

#[test]
fn the_projects_modes_apply_over_the_library() {
    let (_dir, app, _) = folders();
    write(&app, "tokens/x.resolver.json", &resolver("App"));
    write(&app, "tokens/base.tokens.json", &color("own", "#222222"));
    write(&app, "tokens/dark.tokens.json", &color("ink", "#eeeeee"));
    let mut p = Project::open(&app).unwrap();
    assert_eq!(errors(&p), Vec::<String>::new());
    assert_eq!(hex(&p, "color.card"), "#111111");
    let card = p.tokens_in(&dark()).color("color.card").unwrap();
    assert_eq!(card.to_hex(), "#eeeeee");
    let file = add_token(&mut p, "color.brand", "color", json!("#00ff00")).unwrap();
    assert_eq!(file, app.join("tokens/base.tokens.json"));
}

#[test]
fn only_one_side_can_have_modes() {
    let (_dir, app, system) = folders();
    for root in [&app, &system] {
        write(root, "tokens/x.resolver.json", &resolver("X"));
        write(root, "tokens/dark.tokens.json", &color("ink", "#eeeeee"));
    }
    write(&app, "tokens/base.tokens.json", &color("own", "#222222"));
    let found = errors(&Project::open(&app).unwrap());
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("error[library] tokens/x.resolver.json"),
        "{found:?}"
    );
}

#[test]
fn a_component_in_both_is_an_error_in_the_project() {
    let (_dir, app, _) = folders();
    let root =
        json!({ "id": "root", "type": "rect", "width": 7, "height": 7, "fill": "{color.ink}" });
    write(&app, "components/card.json", &component("card", root));
    let p = Project::open(&app).unwrap();
    let found = errors(&p);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("error[duplicate-id] components/card.json")
            && found[0].contains("../system/components/card.json"),
        "{found:?}"
    );
    assert_eq!(p.components["card"].path, "components/card.json");
}

#[test]
fn a_missing_library_is_one_error() {
    let (_dir, app, system) = folders();
    std::fs::remove_dir_all(&system).unwrap();
    let gone = errors(&Project::open(&app).unwrap());
    // As a git submodule is before it is fetched.
    std::fs::create_dir(&system).unwrap();
    let p = Project::open(&app).unwrap();
    for found in [gone, errors(&p)] {
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].starts_with("error[library-missing] screens.json"),
            "{found:?}"
        );
        assert!(found[0].contains("`../system`"), "{found:?}");
    }
    assert!(design_system(&p).library.unwrap().missing);
}

#[test]
fn a_library_path_must_be_relative_and_another_folder() {
    let (_dir, app, system) = folders();
    for path in [system.to_str().unwrap(), "/x", "C:\\x", "", ".", "../app/"] {
        let mut manifest = read(&app, "screens.json");
        manifest["libraries"] = json!([{ "path": path }]);
        write(&app, "screens.json", &manifest);
        let found = errors(&Project::open(&app).unwrap());
        assert_eq!(found.len(), 1, "{path}: {found:?}");
        assert!(
            found[0].starts_with("error[library] screens.json"),
            "{found:?}"
        );
    }
}

#[test]
fn images_are_found_in_the_library() {
    let (_dir, app, system) = folders();
    let image = |id: &str, src: &str| json!({ "id": id, "type": "image", "width": 9, "height": 9, "src": src, "a11y": { "label": "x" } });
    let mut icon = component("icon", image("root", "{props.file}"));
    icon["props"] = json!({ "file": { "type": "string", "default": "assets/default.png" } });
    write(&system, "components/icon.json", &icon);
    let nested = json!({ "id": "passed", "type": "instance", "component": "icon", "props": { "file": "assets/passed.png" } });
    let children = json!([image("plain", "assets/logo.png"), image("token", "{image.logo}"), nested,
        { "id": "default", "type": "instance", "component": "icon" },
        { "id": "varied", "type": "instance", "component": "icon" }]);
    let mut card = component(
        "card",
        json!({ "id": "root", "type": "frame", "width": 100, "height": 100, "children": children }),
    );
    card["props"] = json!({ "kind": { "type": "enum", "options": ["a", "b"], "default": "b" } });
    card["variants"] = json!({ "kind": { "b": { "plain": { "src": "assets/b.png" }, "varied": { "props": { "file": "assets/varied.png" } } } } });
    write(&system, "components/card.json", &card);
    write(
        &system,
        "tokens/images.tokens.json",
        &json!({ "image": { "$type": "file", "logo": { "$value": "assets/token.png" } } }),
    );
    let mut home = read(&app, "screens/home.json");
    home["children"][1] = json!({ "id": "mine", "type": "instance", "component": "icon", "x": 0, "y": 0, "props": { "file": "assets/mine.png" } });
    write(&app, "screens/home.json", &home);

    let p = Project::open(&app).unwrap();
    let (screen, _) = resolve_screen(&p, "home").unwrap();
    let mut found: Vec<&str> = screen
        .walk()
        .iter()
        .filter_map(|(n, _)| n.src.as_deref())
        .collect();
    found.sort();
    assert_eq!(
        found,
        [
            "../system/assets/b.png",
            "../system/assets/default.png",
            "../system/assets/passed.png",
            "../system/assets/token.png",
            "../system/assets/varied.png",
            "assets/mine.png",
        ]
    );
}

#[test]
fn edits_never_write_to_the_library() {
    let (_dir, app, system) = folders();
    let before = read(&system, "tokens/base.tokens.json");
    let mut p = Project::open(&app).unwrap();
    // `color` is a group of the library's, but the token goes in the project.
    let file = promote_to_token(&mut p, "home", "box", "fill", "color.box", None).unwrap();
    assert_eq!(file, app.join("tokens/tokens.tokens.json"));
    assert_eq!(read(&system, "tokens/base.tokens.json"), before);
    assert_eq!(hex(&Project::open(&app).unwrap(), "color.box"), "#123456");

    let at = screens_core::edit::ComponentText::Prop("label");
    let e = extract_component_string(&mut p, "card", at, "x").unwrap_err();
    assert!(e.to_string().contains("read-only"), "{e}");
    let look = json!({ "overrides": { "label": { "opacity": 0.5 } } });
    let look = look.as_object().unwrap();
    let e = screens_core::edit::set_component_state(&mut p, "card", "hover", look).unwrap_err();
    assert!(e.to_string().contains("read-only"), "{e}");
    let theirs = system.join("tokens/base.tokens.json");
    assert!(p.save_token_file(&theirs, &json!({})).is_err());
    assert_eq!(read(&system, "tokens/base.tokens.json"), before);
}

#[test]
fn token_files_listed_outside_the_project_are_read_only() {
    let (_dir, app, system) = folders();
    let listed = |tokens: Json| {
        let doc = json!({ "format": "screens/0", "name": "App", "tokens": tokens });
        write(&app, "screens.json", &doc);
        Project::open(&app).unwrap()
    };
    let before = read(&system, "tokens/base.tokens.json");
    let add = |p: &mut Project| add_token(p, "color.new", "color", json!("#00ff00"));

    let e = add(&mut listed(json!(["../system/tokens/base.tokens.json"]))).unwrap_err();
    assert!(e.to_string().contains("read-only"), "{e}");
    assert!(!app.join("tokens").exists());

    write(&app, "tokens/own.tokens.json", &json!({}));
    let mut p = listed(json!([
        "../system/tokens/base.tokens.json",
        "tokens/own.tokens.json"
    ]));
    assert_eq!(add(&mut p).unwrap(), app.join("tokens/own.tokens.json"));

    write(&system, "tokens/x.resolver.json", &resolver("X"));
    write(&system, "tokens/dark.tokens.json", &color("ink", "#eeeeee"));
    let e = add(&mut listed(json!(["../system/tokens/x.resolver.json"]))).unwrap_err();
    assert!(e.to_string().contains("project's own"), "{e}");
    assert_eq!(read(&system, "tokens/base.tokens.json"), before);
}

/// A submodule in the project folder, and a design system with its own
/// example project inside.
#[test]
fn a_library_can_be_inside_the_project_or_around_it() {
    let (dir, app, system) = folders();
    std::fs::create_dir_all(app.join("vendor")).unwrap();
    std::fs::rename(&system, app.join("vendor/system")).unwrap();
    let mut manifest = read(&app, "screens.json");
    manifest["libraries"] = json!([{ "path": "vendor/system/" }]);
    write(&app, "screens.json", &manifest);
    let p = Project::open(&app).unwrap();
    assert_eq!(errors(&p), Vec::<String>::new());
    assert!(!p.is_own(&app.join("vendor/system/tokens/base.tokens.json")));
    assert!(p.is_own(&app.join("tokens/a.tokens.json")));

    for sub in ["tokens", "components"] {
        std::fs::rename(app.join("vendor/system").join(sub), dir.path().join(sub)).unwrap();
    }
    manifest["libraries"] = json!([{ "path": ".." }]);
    write(&app, "screens.json", &manifest);
    let p = Project::open(&app).unwrap();
    assert_eq!(errors(&p), Vec::<String>::new());
    assert!(p.is_own(&app.join("tokens/a.tokens.json")));
    assert!(!p.is_own(&dir.path().join("tokens/base.tokens.json")));
}

#[test]
fn standalone_card_contract_matches_two_consumers() {
    let temp = tempfile::tempdir().unwrap();
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/shared-library/cards");
    let system = temp.path().join("system");
    for name in [
        "components/card.json",
        "components/icon.json",
        "tokens/base.tokens.json",
        "assets/mark.svg",
    ] {
        let to = system.join(name);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(sample.join(name), to).unwrap();
    }
    let definitions = systems_core::components::read(&system).unwrap();
    let card = &definitions["card"].component;
    let bad = json!({"size":"giant"});
    let issues = card.check_props(bad.as_object());
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].code, "bad-prop");
    for local in [false, true] {
        let app = temp.path().join(if local { "custom" } else { "default" });
        write(
            &app,
            "screens.json",
            &json!({"format":"screens/0","name":"Consumer","libraries":[{"path":"../system"}]}),
        );
        let mut instance = json!({"id":"demo","type":"instance","component":"card","x":0,"y":0});
        if local {
            write(&app, "tokens/brand.tokens.json", &color("brand", "#123456"));
            std::fs::create_dir_all(app.join("assets")).unwrap();
            std::fs::write(app.join("assets/mark.svg"),r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24"><circle cx="12" cy="12" r="8"/></svg>"#).unwrap();
            instance["props"] = json!({"size":"compact","icon":"assets/mark.svg"});
            instance["states"] = json!(["hover"]);
        }
        assert!(card.check_props(instance["props"].as_object()).is_empty());
        let mut home = json!({"format":"screens/0","id":"home","name":"Home","width":400,"height":400,"children":[instance]});
        write(&app, "screens/home.json", &home);
        let project = Project::open(&app).unwrap();
        assert_eq!(errors(&project), Vec::<String>::new());
        let (screen, _) = resolve_screen(&project, "home").unwrap();
        let nodes = screen.walk();
        let surface = nodes.iter().find(|(n, _)| n.fill.is_some()).unwrap().0;
        assert_eq!(
            surface.fill.unwrap().to_hex(),
            if local { "#123456" } else { "#14532d" }
        );
        assert_eq!(surface.rect.h, if local { 48.0 } else { 80.0 });
        assert_eq!(surface.radius, if local { 12.0 } else { 0.0 });
        let src = nodes.iter().find_map(|(n, _)| n.src.as_deref()).unwrap();
        assert_eq!(
            src,
            if local {
                "assets/mark.svg"
            } else {
                "../system/assets/mark.svg"
            }
        );
        assert!(app.join(src).is_file());

        home["children"][0]["props"] = bad.clone();
        write(&app, "screens/home.json", &home);
        let (_, diagnostics) = resolve_screen(&Project::open(&app).unwrap(), "home").unwrap();
        assert!(
            diagnostics
                .iter()
                .any(|d| d.code == issues[0].code && d.message == issues[0].message)
        );
    }
    // The reader doesn't follow image paths. Screens checks the rendered use.
    std::fs::remove_file(system.join("assets/mark.svg")).unwrap();
    assert_eq!(
        systems_core::components::read(&system).unwrap()["card"].component,
        *card
    );
    let app = temp.path().join("default");
    let mut home = read(&app, "screens/home.json");
    home["children"][0]["props"] = json!({});
    write(&app, "screens/home.json", &home);
    assert!(
        validate_project(&Project::open(&app).unwrap())
            .iter()
            .any(|d| d.code == "image-missing")
    );
}
