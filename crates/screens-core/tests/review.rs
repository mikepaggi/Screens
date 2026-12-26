//! Comparing screens layer by layer, and with the last commit.

use screens_core::Project;
use screens_core::diff::{LayerChange, LayerState, ScreenDiff, compare};
use screens_core::git::{Change, ChangeState, FileKind, Repo};
use screens_core::resolve::{EstimateMeasurer, resolve_screen};
use screens_core::review::{
    Committed, Comparison, Glance, LayoutState, Place, Review, ReviewError, ScreenChange,
    ScreenState, Which,
};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;

// MARK: Layers

fn write(root: &Path, path: &str, text: impl ToString) {
    let file = root.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, text.to_string()).unwrap();
}

fn screen(id: &str, children: Value) -> Value {
    json!({ "format": "screens/0", "id": id, "name": id, "width": 400, "height": 800, "children": children })
}

fn rect(id: &str, y: f64) -> Value {
    json!({ "id": id, "type": "rect", "x": 0, "y": y, "width": 10, "height": 10, "fill": "#ff0000" })
}

fn text(id: &str, s: &str) -> Value {
    json!({ "id": id, "type": "text", "text": s })
}

fn column(id: &str, children: Value) -> Value {
    json!({ "id": id, "type": "frame", "x": 0, "y": 0, "layout": { "direction": "column" }, "children": children })
}

fn diff(before: Value, after: Value) -> ScreenDiff {
    let resolved = |children: Value| {
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            "screens.json",
            json!({ "format": "screens/0", "name": "T" }),
        );
        write(dir.path(), "screens/s.json", screen("s", children));
        let project = Project::open(dir.path()).unwrap();
        resolve_screen(&project, "s").unwrap().0
    };
    compare(&resolved(before), &resolved(after))
}

fn ids(layers: &[LayerChange]) -> Vec<(&str, LayerState)> {
    layers.iter().map(|l| (l.id.as_str(), l.state)).collect()
}

fn fields(layer: &LayerChange) -> Vec<(&str, &str, &str)> {
    let s = |v: &'_ Option<String>| v.clone().unwrap_or_default().leak() as &str;
    layer
        .fields
        .iter()
        .map(|f| (f.field.as_str(), s(&f.before), s(&f.after)))
        .collect()
}

#[test]
fn the_same_screen_has_no_changes() {
    let layers = json!([rect("a", 0.0), column("c", json!([text("t", "Hi")]))]);
    assert!(diff(layers.clone(), layers).is_empty());
}

#[test]
fn added_changed_and_removed_layers() {
    let mut b = rect("b", 20.0);
    b["fill"] = json!("#00ff00");
    b["name"] = json!("Bar");
    let d = diff(
        json!([rect("a", 0.0), rect("b", 20.0)]),
        json!([b, rect("c", 40.0)]),
    );
    assert_eq!(
        ids(&d.layers),
        [
            ("b", LayerState::Changed),
            ("c", LayerState::Added),
            ("a", LayerState::Removed)
        ]
    );
    assert_eq!(
        fields(&d.layers[0]),
        [("name", "", "Bar"), ("fill", "#ff0000", "#00ff00")]
    );
    assert_eq!(d.layers[0].title, "Bar");
    assert!(d.layers[1].before.is_none() && d.layers[2].after.is_none());
}

/// A layer that comes or goes stands for everything in it.
#[test]
fn a_group_is_one_change() {
    let d = diff(
        json!([]),
        json!([column(
            "c",
            json!([text("x", "X"), column("d", json!([text("y", "Y")]))])
        )]),
    );
    assert_eq!(ids(&d.layers), [("c", LayerState::Added)]);
    assert_eq!(d.layers[0].contains, 3);

    // Wrapping an existing layer keeps it a match.
    let d = diff(
        json!([rect("a", 5.0)]),
        json!([column("c", json!([rect("a", 5.0)]))]),
    );
    assert_eq!(
        ids(&d.layers),
        [("c", LayerState::Added), ("a", LayerState::Changed)]
    );
    assert_eq!(d.layers[0].contains, 0);
    assert_eq!(d.layers[1].fields[0].field, "parent");
}

/// Moving a parent is one change, and what auto layout pushes along is
/// marked as such.
#[test]
fn layout_changes_are_told_apart() {
    let col = |y: f64, children: Value| {
        let mut c = column("c", children);
        c["y"] = json!(y);
        c
    };
    let d = diff(
        json!([col(0.0, json!([text("t", "Hi")]))]),
        json!([col(30.0, json!([text("t", "Hi")]))]),
    );
    assert_eq!(ids(&d.layers), [("c", LayerState::Changed)]);
    assert_eq!(fields(&d.layers[0]), [("position", "0, 0", "0, 30")]);
    assert!(d.layers[0].layout_only);

    let d = diff(
        json!([col(0.0, json!([text("t", "Hi")]))]),
        json!([col(0.0, json!([text("new", "Hi"), text("t", "Yo")]))]),
    );
    let t = d.layers.iter().find(|l| l.id == "t").unwrap();
    assert!(!t.layout_only);
    assert_eq!(
        fields(t),
        [("text", "Hi", "Yo"), ("position", "0, 0", "0, 20")]
    );
    let c = d.layers.iter().find(|l| l.id == "c").unwrap();
    assert!(c.layout_only, "{c:?}");
}

#[test]
fn reordering_is_one_move() {
    let d = diff(
        json!([
            rect("a", 0.0),
            rect("b", 0.0),
            rect("c", 0.0),
            rect("d", 0.0)
        ]),
        json!([
            rect("b", 0.0),
            rect("c", 0.0),
            rect("d", 0.0),
            rect("a", 0.0)
        ]),
    );
    assert_eq!(ids(&d.layers), [("a", LayerState::Changed)]);
    assert_eq!(fields(&d.layers[0]), [("order", "1", "4")]);
    // Taking one out does not reorder the rest.
    let d = diff(
        json!([rect("a", 0.0), rect("b", 0.0), rect("c", 0.0)]),
        json!([rect("b", 0.0), rect("c", 0.0)]),
    );
    assert_eq!(ids(&d.layers), [("a", LayerState::Removed)]);
}

#[test]
fn fading_a_group_is_one_change() {
    let group = |opacity: f64| {
        let mut c = column("c", json!([text("t", "Hi")]));
        c["opacity"] = json!(opacity);
        json!([c])
    };
    let d = diff(group(1.0), group(0.5));
    assert_eq!(ids(&d.layers), [("c", LayerState::Changed)]);
    assert_eq!(fields(&d.layers[0]), [("opacity", "100%", "50%")]);
}

#[test]
fn mirroring_is_a_change_on_the_layer_that_says_it() {
    let icon = |mirror: Value| {
        let mut c = column("c", json!([column("inside", json!([]))]));
        c["mirror"] = mirror;
        json!([c])
    };
    let d = diff(icon(json!(null)), icon(json!(true)));
    assert_eq!(ids(&d.layers), [("c", LayerState::Changed)]);
    assert_eq!(fields(&d.layers[0]), [("mirror", "", "yes")]);
}

#[test]
fn accessibility_changes_count() {
    let mut named = rect("a", 0.0);
    named["a11y"] = json!({ "role": "button", "label": "Close" });
    let d = diff(json!([rect("a", 0.0)]), json!([named]));
    assert_eq!(
        fields(&d.layers[0]),
        [("a11y.role", "", "button"), ("a11y.label", "", "Close")]
    );
}

// MARK: Against the last commit

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn tokens(accent: &str) -> Value {
    json!({
        "color": { "$type": "color", "accent": { "$value": accent }, "same": { "$value": accent } },
        "breakpoint": { "$type": "dimension", "md": { "$value": { "value": 768, "unit": "px" } } }
    })
}

fn button(radius: u32) -> Value {
    json!({
        "format": "screens/0", "id": "button", "name": "Button",
        "root": { "id": "button", "type": "frame", "width": 100, "height": 40, "fill": "#eeeeee", "radius": radius }
    })
}

/// A project in `design/`, inside a bigger repo. `home` uses the accent
/// token, `about` the button, and `plain` neither.
fn files(root: &Path) {
    write(
        root,
        "screens.json",
        json!({ "format": "screens/0", "name": "T" }),
    );
    write(root, "tokens/base.tokens.json", tokens("#0000ff"));
    write(root, "components/button.json", button(4));
    let mut dot = rect("dot", 0.0);
    dot["fill"] = json!("{color.accent}");
    let mut home = screen("home", json!([dot, text("title", "Hello")]));
    home["breakpoints"] = json!({ "md": { "overrides": { "title": { "x": 50 } } } });
    write(root, "screens/home.json", format!("{home:#}\n"));
    let cta = json!({ "id": "cta", "type": "instance", "component": "button" });
    write(root, "screens/about.json", screen("about", json!([cta])));
    write(
        root,
        "screens/plain.json",
        screen("plain", json!([rect("r", 0.0)])),
    );
}

fn repo() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("design");
    files(&root);
    write(dir.path(), "README.md", "hi\n");
    git(dir.path(), &["init", "--quiet", "--initial-branch=main"]);
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "--quiet", "-m", "start"]);
    (dir, root)
}

fn edit(root: &Path, path: &str, f: impl FnOnce(&mut Value)) {
    let text = std::fs::read_to_string(root.join(path)).unwrap();
    let mut doc: Value = serde_json::from_str(&text).unwrap();
    f(&mut doc);
    // Git tells how alike files are by their lines.
    write(root, path, format!("{doc:#}\n"));
}

fn review<T>(root: &Path, f: impl FnOnce(&Review) -> T) -> T {
    let repo = Repo::open(root).unwrap();
    let committed = Committed::load(&repo).unwrap();
    let project = Project::open(root).unwrap();
    let status = repo.status().unwrap();
    f(&Review::new(&repo, &committed, &project, &status, &EstimateMeasurer).unwrap())
}

fn screens(root: &Path) -> Vec<ScreenChange> {
    review(root, |r| r.screens())
}

fn compared(root: &Path, path: &str, bp: Option<&str>) -> Comparison {
    review(root, |r| r.compare(path, bp).unwrap())
}

#[test]
fn an_edited_screen() {
    let (_dir, root) = repo();
    assert_eq!(screens(&root), []);
    edit(&root, "screens/home.json", |s| {
        s["children"][1]["text"] = json!("Hi there");
    });
    let list = screens(&root);
    assert_eq!(list.len(), 1);
    assert_eq!(
        (list[0].path.as_str(), list[0].state, list[0].layers.changed),
        ("screens/home.json", ScreenState::Modified, 1)
    );
    let c = compared(&root, "screens/home.json", Some("md"));
    assert_eq!(c.after.unwrap().width, 768.0);
    assert_eq!(c.layers[0].before.unwrap().x, 50.0);
    assert_eq!(fields(&c.layers[0])[0], ("text", "Hello", "Hi there"));
}

/// The before side uses the tokens and components of its own commit, and the
/// screens they change are listed although their files did not change.
#[test]
fn a_token_or_component_change_lists_the_screens_it_affects() {
    let (_dir, root) = repo();
    write(&root, "tokens/base.tokens.json", tokens("#ff00ff"));
    let list = screens(&root);
    assert_eq!(list.len(), 1, "{list:#?}");
    assert_eq!(list[0].path, "screens/home.json");
    assert_eq!(list[0].state, ScreenState::Affected);
    assert_eq!(list[0].causes, ["tokens/base.tokens.json"]);
    let c = compared(&root, "screens/home.json", None);
    assert_eq!(fields(&c.layers[0]), [("fill", "#0000ff", "#ff00ff")]);

    write(&root, "components/button.json", button(20));
    let list = screens(&root);
    let got: Vec<_> = list.iter().map(|s| s.path.as_str()).collect();
    assert_eq!(got, ["screens/about.json", "screens/home.json"]);
    assert_eq!(
        list[0].causes,
        ["components/button.json", "tokens/base.tokens.json"]
    );
    assert_eq!(list[1].causes, ["tokens/base.tokens.json"]);
}

#[test]
fn a_change_that_does_not_show() {
    let (_dir, root) = repo();
    edit(&root, "screens/home.json", |s| {
        s["children"][0]["fill"] = json!("{color.same}");
        s["comments"] = json!([{ "id": "c1", "text": "Nice" }]);
    });
    let list = screens(&root);
    assert_eq!(list.len(), 1);
    assert!(!list[0].different);
    assert!(compared(&root, "screens/home.json", None).layers.is_empty());
}

#[test]
fn new_and_deleted_screens() {
    let (_dir, root) = repo();
    write(
        &root,
        "screens/new.json",
        screen("new", json!([text("only-here", "New")])),
    );
    std::fs::remove_file(root.join("screens/plain.json")).unwrap();
    let list = screens(&root);
    let got: Vec<_> = list.iter().map(|s| (s.path.as_str(), s.state)).collect();
    assert_eq!(
        got,
        [
            ("screens/new.json", ScreenState::Added),
            ("screens/plain.json", ScreenState::Deleted)
        ]
    );
    let c = compared(&root, "screens/new.json", None);
    assert!(c.before.is_none());
    assert_eq!(ids(&c.layers), [("only-here", LayerState::Added)]);
    let c = compared(&root, "screens/plain.json", None);
    assert!(c.after.is_none());
    assert_eq!(c.before.unwrap().width, 400.0);
    assert_eq!(ids(&c.layers), [("r", LayerState::Removed)]);
    let gone = review(&root, |r| r.compare("screens/never.json", None));
    assert_eq!(
        gone,
        Err(ReviewError::NoScreen("screens/never.json".into()))
    );
}

#[test]
fn renamed_screens_are_compared_with_themselves() {
    let rename = |root: &Path, id: &str| {
        std::fs::rename(
            root.join("screens/home.json"),
            root.join("screens/start.json"),
        )
        .unwrap();
        edit(root, "screens/start.json", |s| {
            s["id"] = json!(id);
            s["children"][1]["text"] = json!("Hi");
        });
    };
    let check = |root: &Path| {
        let list = screens(root);
        assert_eq!(list.len(), 1, "{list:#?}");
        assert_eq!(list[0].state, ScreenState::Renamed);
        assert_eq!(list[0].path, "screens/start.json");
        assert_eq!(list[0].old_path.as_deref(), Some("screens/home.json"));
        assert_eq!(list[0].layers.changed, 1);
        // Either path finds it.
        compared(root, "screens/home.json", None);
    };
    // Same id; another id, which git has to find; and staged.
    let (_dir, root) = repo();
    rename(&root, "home");
    check(&root);
    let (_dir, root) = repo();
    rename(&root, "start");
    check(&root);
    git(&root, &["add", "--all"]);
    check(&root);
}

#[test]
fn before_the_first_commit_every_screen_is_new() {
    let dir = tempfile::tempdir().unwrap();
    files(dir.path());
    git(dir.path(), &["init", "--quiet"]);
    let list = screens(dir.path());
    assert_eq!(list.len(), 3);
    assert!(list.iter().all(|s| s.state == ScreenState::Added));
    assert!(
        compared(dir.path(), "screens/home.json", None)
            .before
            .is_none()
    );

    // The same in a repo whose commits don't have the project yet.
    write(dir.path(), "README.md", "hi");
    git(dir.path(), &["add", "README.md"]);
    git(dir.path(), &["commit", "--quiet", "-m", "start"]);
    let list = screens(dir.path());
    assert!(list.len() == 3 && list.iter().all(|s| s.state == ScreenState::Added));
}

#[test]
fn an_old_version_that_does_not_parse() {
    let (_dir, root) = repo();
    let good = std::fs::read_to_string(root.join("screens/home.json")).unwrap();
    write(&root, "screens/home.json", "{ \"format\": ");
    git(&root, &["commit", "--quiet", "-am", "break home"]);
    write(&root, "screens/home.json", good);
    let list = screens(&root);
    assert_eq!(list.len(), 1);
    assert!(list[0].different);
    let c = compared(&root, "screens/home.json", None);
    assert!(c.before.unwrap().error.is_some());
    assert!(c.after.unwrap().error.is_none());
    // Not every layer as added: nobody knows.
    assert!(c.layers.is_empty());
    let drawn = review(&root, |r| {
        r.version("screens/home.json", None, Which::Before)
            .map(|_| ())
    });
    assert!(matches!(drawn, Err(ReviewError::Unreadable(_))));

    // And the other way around.
    git(&root, &["commit", "--quiet", "-am", "fix home"]);
    write(&root, "screens/home.json", "nope");
    let c = compared(&root, "screens/home.json", None);
    assert!(c.before.unwrap().error.is_none());
    assert!(c.after.unwrap().error.is_some());
}

#[test]
fn an_old_manifest_or_component_that_does_not_parse() {
    let (_dir, root) = repo();
    let manifest = std::fs::read_to_string(root.join("screens.json")).unwrap();
    write(&root, "screens.json", "{");
    git(&root, &["commit", "--quiet", "-am", "break manifest"]);
    write(&root, "screens.json", &manifest);
    edit(&root, "screens/home.json", |s| s["name"] = json!("Home"));
    let c = compared(&root, "screens/home.json", None);
    assert_eq!(c.screen.state, ScreenState::Modified);
    assert!(c.before.unwrap().error.unwrap().contains("screens.json"));

    write(&root, "components/button.json", "{");
    git(&root, &["commit", "--quiet", "-am", "break button"]);
    write(&root, "components/button.json", button(4));
    let c = compared(&root, "screens/about.json", None);
    assert_eq!(c.before.unwrap().unreadable, ["components/button.json"]);
    assert_eq!(c.screen.causes, ["components/button.json"]);
}

#[test]
fn breakpoints_that_come_and_go() {
    let (_dir, root) = repo();
    edit(&root, "screens/home.json", |s| {
        s["breakpoints"] = json!({ "lg": {} });
    });
    edit(&root, "tokens/base.tokens.json", |t| {
        t["breakpoint"]["lg"] = json!({ "$value": { "value": 1024, "unit": "px" } });
    });
    let c = compared(&root, "screens/home.json", Some("md"));
    let got: Vec<_> = c
        .layouts
        .iter()
        .map(|l| (l.breakpoint.as_deref(), l.state))
        .collect();
    assert_eq!(
        got,
        [
            (None, LayoutState::Same),
            (Some("md"), LayoutState::Removed),
            (Some("lg"), LayoutState::Added)
        ]
    );
    assert!(c.before.is_some() && c.after.is_none());
    let none = review(&root, |r| r.compare("screens/home.json", Some("xl")));
    assert!(matches!(none, Err(ReviewError::NoVersion(_))));
}

/// Hiding a layer at a breakpoint takes it out of the picture, not the file.
#[test]
fn hidden_layers_are_not_called_gone() {
    let (_dir, root) = repo();
    edit(&root, "screens/home.json", |s| {
        s["breakpoints"]["md"]["overrides"]["title"] = json!({ "visible": false });
    });
    let c = compared(&root, "screens/home.json", Some("md"));
    assert_eq!(ids(&c.layers), [("title", LayerState::Removed)]);
    assert!(c.layers[0].hidden);
    assert!(compared(&root, "screens/home.json", None).layers.is_empty());
}

#[test]
fn images_are_the_commits_own() {
    let (_dir, root) = repo();
    let image = |src: &str| json!({ "id": src, "type": "image", "src": src, "x": 0, "y": 0, "width": 9, "height": 9 });
    write(&root, "assets/photo.png", "old");
    write(&root, "assets/ignored.png", "local");
    write(&root, ".gitignore", "assets/ignored.png\n");
    write(
        &root,
        "screens/plain.json",
        screen(
            "plain",
            json!([image("assets/photo.png"), image("assets/ignored.png")]),
        ),
    );
    git(&root, &["add", "."]);
    git(&root, &["commit", "--quiet", "-m", "images"]);
    write(&root, "assets/photo.png", "new");
    let list = screens(&root);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].state, ScreenState::Affected);
    assert_eq!(list[0].causes, ["assets/photo.png"]);
    review(&root, |r| {
        let c = r.compare("screens/plain.json", None).unwrap();
        assert_eq!(c.layers[0].fields[0].field, "image");
        let (_, old) = r
            .version("screens/plain.json", None, Which::Before)
            .unwrap();
        let read = |p: &str| std::fs::read_to_string(old.join(p)).unwrap();
        assert_eq!(read("assets/photo.png"), "old");
        // Git has no older version of this one.
        assert_eq!(read("assets/ignored.png"), "local");
    });
}

/// An image that only one mode shows, through a token.
#[test]
fn a_changed_image_in_one_mode_affects_the_screens_that_show_it() {
    let (_dir, root) = repo();
    let file = |f: &str| json!({ "image": { "$type": "file", "logo": { "$value": f } } });
    let mut base = tokens("#ff0000");
    base["image"] = file("assets/a.png")["image"].clone();
    write(&root, "tokens/base.tokens.json", base);
    write(&root, "tokens/brand/b.tokens.json", file("assets/b.png"));
    write(
        &root,
        "tokens/t.resolver.json",
        json!({ "version": "2025.10",
            "sets": { "base": { "sources": [{ "$ref": "base.tokens.json" }] } },
            "modifiers": { "brand": { "default": "a", "contexts": {
                "a": [], "b": [{ "$ref": "brand/b.tokens.json" }] } } },
            "resolutionOrder": [{ "$ref": "#/sets/base" }, { "$ref": "#/modifiers/brand" }] }),
    );
    write(&root, "assets/a.png", "a");
    write(&root, "assets/b.png", "old");
    let logo = json!({ "id": "logo", "type": "image", "src": "{image.logo}", "x": 0, "y": 0, "width": 9, "height": 9 });
    write(&root, "screens/plain.json", screen("plain", json!([logo])));
    git(&root, &["add", "."]);
    git(&root, &["commit", "--quiet", "-m", "logos"]);
    write(&root, "assets/b.png", "new");
    let list = screens(&root);
    assert_eq!(list.len(), 1, "{list:#?}");
    assert_eq!(list[0].state, ScreenState::Affected);
    assert_eq!(list[0].causes, ["assets/b.png"]);
}

/// A token file the manifest takes from elsewhere in the repo.
#[test]
fn tokens_outside_the_project_folder() {
    let (dir, root) = repo();
    write(dir.path(), "shared/t.tokens.json", tokens("#0000ff"));
    let manifest = |files: Value| json!({ "format": "screens/0", "name": "T", "tokens": files });
    write(
        &root,
        "screens.json",
        manifest(json!(["../shared/t.tokens.json"])),
    );
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "--quiet", "-m", "share tokens"]);
    write(dir.path(), "shared/t.tokens.json", tokens("#00ff00"));
    let list = screens(&root);
    assert_eq!(list.len(), 1, "{list:#?}");
    let c = compared(&root, "screens/home.json", None);
    assert_eq!(fields(&c.layers[0]), [("fill", "#0000ff", "#00ff00")]);
}

/// Looking leaves the index, the files and the repo's folder as they were.
#[test]
fn reviewing_changes_nothing() {
    let (dir, root) = repo();
    // Settings that would have git write more than asked.
    git(dir.path(), &["config", "core.splitIndex", "true"]);
    let ran = dir.path().join("hook-ran");
    write(
        dir.path(),
        ".git/hooks/post-index-change",
        format!("#!/bin/sh\ntouch '{}'\n", ran.display()),
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let hook = dir.path().join(".git/hooks/post-index-change");
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    edit(&root, "screens/home.json", |s| s["name"] = json!("Staged"));
    git(dir.path(), &["add", "."]);
    let _ = std::fs::remove_file(&ran);
    edit(&root, "screens/home.json", |s| {
        s["name"] = json!("Not staged")
    });
    write(&root, "screens/new.json", screen("new", json!([])));

    fn snapshot(dir: &Path, out: &mut Vec<(PathBuf, Vec<u8>, std::time::SystemTime)>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let path = e.path();
            if path.is_dir() {
                out.push((path.clone(), Vec::new(), std::time::UNIX_EPOCH));
                snapshot(&path, out);
            } else {
                let mut at = e.metadata().unwrap().modified().unwrap();
                // Any `git status` marks a shared index as still in use.
                if e.file_name().to_string_lossy().starts_with("sharedindex") {
                    at = std::time::UNIX_EPOCH;
                }
                out.push((path.clone(), std::fs::read(&path).unwrap(), at));
            }
        }
        out.sort();
    }
    let (mut before, mut after) = (Vec::new(), Vec::new());
    snapshot(dir.path(), &mut before);
    review(&root, |r| {
        assert_eq!(r.screens().len(), 2);
        r.compare("screens/home.json", Some("md")).unwrap();
        r.version("screens/home.json", None, Which::Before).unwrap();
    });
    snapshot(dir.path(), &mut after);
    let names = |s: &[(PathBuf, Vec<u8>, std::time::SystemTime)]| {
        s.iter().map(|f| f.0.clone()).collect::<Vec<_>>()
    };
    assert_eq!(names(&before), names(&after));
    for (b, a) in before.iter().zip(&after) {
        assert!(b == a, "{} changed", b.0.display());
    }
}

/// Reordering at a breakpoint is one move there, and nothing anywhere else.
#[test]
fn breakpoint_order_and_wrap_changes() {
    let (_dir, root) = repo();
    edit(&root, "screens/home.json", |s| {
        let box_ = |id: &str| json!({ "id": id, "type": "rect", "width": 60, "height": 20, "fill": "#ff0000" });
        s["children"].as_array_mut().unwrap().push(json!({
            "id": "chips", "type": "frame", "y": 300, "width": 150, "layout": { "direction": "row" },
            "children": [box_("x"), box_("y"), box_("z")]
        }));
    });
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-qm", "chips"]);

    edit(&root, "screens/home.json", |s| {
        s["breakpoints"]["md"]["overrides"]["chips"] = json!({ "childOrder": ["z", "x", "y"] });
    });
    let c = compared(&root, "screens/home.json", Some("md"));
    let states: Vec<_> = c.layouts.iter().map(|l| l.state).collect();
    assert_eq!(states, [LayoutState::Same, LayoutState::Changed]);
    let z = c.layers.iter().find(|l| l.id == "z").unwrap();
    assert_eq!(fields(z)[0], ("order", "3", "1"));
    assert!(!z.layout_only);
    assert!(
        c.layers
            .iter()
            .filter(|l| l.id != "z")
            .all(|l| l.layout_only)
    );

    edit(&root, "screens/home.json", |s| {
        s["breakpoints"]["md"]["overrides"]["chips"] = json!({ "layout": { "wrap": true } });
    });
    let c = compared(&root, "screens/home.json", Some("md"));
    let chips = c.layers.iter().find(|l| l.id == "chips").unwrap();
    assert_eq!(fields(chips)[0], ("layout.wrap", "no", "yes"));
    assert!(!chips.layout_only);
    assert!(
        c.layers
            .iter()
            .filter(|l| l.id != "chips")
            .all(|l| l.layout_only)
    );
}

// MARK: Token modes

/// The project with a light and dark color mode, its dark colors in a file
/// outside `tokens`.
fn with_dark() -> (tempfile::TempDir, PathBuf) {
    let (dir, root) = repo();
    write(
        &root,
        "tokens/app.resolver.json",
        json!({
            "version": "2025.10",
            "sets": { "base": { "sources": [{ "$ref": "base.tokens.json" }] } },
            "modifiers": { "color-mode": {
                "contexts": { "light": [], "dark": [{ "$ref": "../shared/dark.json" }] },
                "default": "light"
            } },
            "resolutionOrder": [{ "$ref": "#/sets/base" }, { "$ref": "#/modifiers/color-mode" }]
        }),
    );
    write(&root, "shared/dark.json", dark("#8888ff"));
    (dir, root)
}

fn dark(accent: &str) -> Value {
    json!({ "color": { "accent": { "$type": "color", "$value": accent } } })
}

#[test]
fn adding_a_mode_does_not_change_the_screens() {
    let (_dir, root) = with_dark();
    assert_eq!(screens(&root), []);
}

#[test]
fn a_change_that_only_shows_in_another_mode() {
    let (dir, root) = with_dark();
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "--quiet", "-m", "dark"]);
    assert_eq!(screens(&root), []);
    write(&root, "shared/dark.json", dark("#ff88ff"));
    let list = screens(&root);
    assert_eq!(list.len(), 1, "{list:#?}");
    assert_eq!(list[0].path, "screens/home.json");
    assert_eq!(list[0].state, ScreenState::Affected);
    assert_eq!(list[0].causes, ["shared/dark.json"]);
    assert_eq!(list[0].modes["color-mode"], ["dark"]);
    assert_eq!(list[0].layers.changed, 1);

    // As it is set nothing is different; previewing dark shows what is.
    let c = compared(&root, "screens/home.json", None);
    assert!(c.layers.is_empty() && c.layouts[0].state == LayoutState::Changed);
    assert_eq!(c.modes["color-mode"], "light");
    let preview = [("color-mode".to_owned(), "dark".to_owned())].into();
    let c = review(&root, |r| r.compare("screens/home.json", None).unwrap());
    assert!(c.layers.is_empty());
    let repo = Repo::open(&root).unwrap();
    let committed = Committed::load(&repo).unwrap();
    let project = Project::open(&root).unwrap();
    let status = repo.status().unwrap();
    let r = Review::new(&repo, &committed, &project, &status, &EstimateMeasurer).unwrap();
    let c = r
        .in_modes(&preview)
        .compare("screens/home.json", None)
        .unwrap();
    assert_eq!(c.modes["color-mode"], "dark");
    assert_eq!(fields(&c.layers[0]), [("fill", "#8888ff", "#ff88ff")]);

    // A change to the default tokens shows in light too, so no mode is named.
    write(&root, "shared/dark.json", dark("#8888ff"));
    write(&root, "tokens/base.tokens.json", tokens("#00ff00"));
    assert!(screens(&root)[0].modes.is_empty());
}

#[test]
fn setting_a_mode_is_one_change_with_what_it_recolors() {
    let (dir, root) = with_dark();
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "--quiet", "-m", "dark"]);
    edit(&root, "screens/home.json", |s| {
        s["modes"] = json!({ "color-mode": "dark" });
    });
    let c = compared(&root, "screens/home.json", None);
    assert_eq!(c.fields.len(), 1);
    let f = &c.fields[0];
    assert_eq!(f.field, "modes.color-mode");
    assert_eq!(
        (f.before.as_deref(), f.after.as_deref()),
        (None, Some("dark"))
    );
    assert_eq!(fields(&c.layers[0]), [("fill", "#0000ff", "#8888ff")]);
    assert!(c.screen.modes.is_empty(), "never shown in light now");

    edit(&root, "screens/home.json", |s| {
        s["modes"] = Value::Null;
        s.as_object_mut().unwrap().remove("modes");
        let mut group = column("group", json!([s["children"][0]]));
        group["modes"] = json!({ "color-mode": "dark" });
        s["children"][0] = group;
    });
    let c = compared(&root, "screens/home.json", None);
    let group = c.layers.iter().find(|l| l.id == "dot").unwrap();
    assert!(fields(group).contains(&("fill", "#0000ff", "#8888ff")));
}

// MARK: A short account of a change, without git

/// A project with a button component, dark mode, and breakpoints.
fn kept(children: Value) -> Files {
    let mut s = screen("s", children);
    s["breakpoints"] = json!({ "md": { "width": 768, "height": 900 } });
    Files(
        [
            (
                "screens.json",
                json!({ "format": "screens/0", "name": "T" }),
            ),
            (
                "tokens/a.tokens.json",
                json!({
                    "ink": { "$type": "color", "$value": "#111111" },
                    "gap": { "$type": "dimension", "$value": { "value": 8, "unit": "px" } },
                    "breakpoint": { "$type": "dimension", "md": { "$value": { "value": 768, "unit": "px" } } }
                }),
            ),
            (
                "tokens/dark.tokens.json",
                json!({ "ink": { "$type": "color", "$value": "#eeeeee" } }),
            ),
            (
                "tokens/t.resolver.json",
                json!({
                    "version": "2025.10",
                    "modifiers": { "color": { "default": "light", "contexts": {
                        "light": [], "dark": [{ "$ref": "dark.tokens.json" }]
                    } } },
                    "sets": { "base": { "sources": [{ "$ref": "a.tokens.json" }] } },
                    "resolutionOrder": [{ "$ref": "#/sets/base" }, { "$ref": "#/modifiers/color" }]
                }),
            ),
            (
                "components/button.json",
                json!({ "format": "screens/0", "id": "button", "name": "Button",
                        "root": column("root", json!([text("label", "Go")])) }),
            ),
            ("screens/s.json", s),
        ]
        .map(|(p, v)| (p.to_owned(), v))
        .into(),
    )
}

#[derive(Clone)]
struct Files(std::collections::BTreeMap<String, Value>);

impl Files {
    fn set(&self, file: &str, pointer: &str, value: Value) -> Files {
        let mut out = self.clone();
        let doc = out.0.get_mut(file).unwrap();
        *doc.pointer_mut(pointer)
            .unwrap_or_else(|| panic!("{pointer}")) = value;
        out
    }
    fn open(&self) -> (tempfile::TempDir, Project) {
        let dir = tempfile::tempdir().unwrap();
        for (path, value) in &self.0 {
            write(dir.path(), path, value);
        }
        let project = Project::open(dir.path()).unwrap();
        assert!(
            project.load_diagnostics.iter().all(|d| d.code == "parse"),
            "{:?}",
            project.load_diagnostics
        );
        (dir, project)
    }
}

fn glances(before: &Files, after: &Files) -> Vec<Glance> {
    let ((_b, old), (_a, new)) = (before.open(), after.open());
    let paths = before.0.keys().chain(after.0.keys());
    let paths: std::collections::BTreeSet<&String> = paths
        .filter(|p| before.0.get(*p) != after.0.get(*p))
        .collect();
    let changes: Vec<Change> = paths
        .into_iter()
        .map(|p| Change {
            path: p.clone(),
            old_path: None,
            state: ChangeState::Modified,
            kind: FileKind::of(p),
            staged: false,
            added: 0,
            removed: 0,
        })
        .collect();
    let review = Review::between(&old, &new, &changes, &EstimateMeasurer);
    let paths = review.candidate_paths();
    paths.iter().filter_map(|p| review.glance(p)).collect()
}

fn marked(glance: &Glance, breakpoint: Option<&str>, modes: &[(&str, &str)]) -> Vec<String> {
    let modes = modes.iter().map(|(c, m)| (c.to_string(), m.to_string()));
    let marks = glance.marks(breakpoint, &modes.collect());
    marks
        .iter()
        .map(|m| format!("{} {:?}", m.id, m.state).to_lowercase())
        .collect()
}

#[test]
fn a_glance_tells_edits_from_layers_that_made_room() {
    let list = |children: Value| {
        let mut list = column("list", children);
        list["layout"]["gap"] = json!("{gap}");
        json!([list, rect("dot", 500.0)])
    };
    let old = kept(list(json!([
        text("a", "A"),
        text("b", "B"),
        text("c", "C")
    ])));
    let new = list(json!([text("a", "A"), text("new", "N"), text("c", "C!")]));
    let new = old.set("screens/s.json", "/children", new);
    let g = &glances(&old, &new)[0];
    assert_eq!(g.id.as_deref(), Some("s"));
    assert_eq!(
        marked(g, None, &[]),
        ["new added", "c changed", "b removed"]
    );
    let counts = g.layers;
    assert_eq!((counts.added, counts.changed, counts.removed), (1, 1, 1));
    // Where the removed layer was: below the first one.
    let gone = g.marks(None, &Default::default()).pop().unwrap();
    assert!(gone.rect.y > 0.0 && gone.rect.h > 0.0, "{gone:?}");
    let names: Vec<&str> = g.named.iter().map(|n| n.title.as_str()).collect();
    assert_eq!(names, ["N", "C!", "B"]);

    // Moving a layer by hand is an edit, though only its position differs.
    let moved = old.set("screens/s.json", "/children/1/y", json!(600));
    let g = &glances(&old, &moved)[0];
    assert_eq!(marked(g, None, &[]), ["dot changed"]);
    assert_eq!((g.layers.changed, g.layers.moved), (1, 0));

    // A taller layer pushes the rest down: one change.
    let taller = old.set(
        "screens/s.json",
        "/children/0/children/0/text",
        json!("A\nA\nA"),
    );
    let g = &glances(&old, &taller)[0];
    assert_eq!(marked(g, None, &[]), ["a changed"]);
    assert!(g.layers.changed == 1 && g.layers.moved > 1, "{g:?}");

    // With only the gap changed, what it moved is all there is to see.
    let gap = old.set("tokens/a.tokens.json", "/gap/$value/value", json!(20));
    let g = &glances(&old, &gap)[0];
    assert_eq!(g.state, ScreenState::Affected);
    assert_eq!(g.causes, ["tokens/a.tokens.json"]);
    assert_eq!(g.layers.changed, 0);
    assert_eq!(
        marked(g, None, &[]),
        ["list changed", "b changed", "c changed"]
    );
}

#[test]
fn a_glance_counts_an_instance_once_and_only_where_it_shows() {
    let button = json!({ "id": "go", "type": "instance", "name": "Go", "component": "button", "x": 0, "y": 40 });
    let mut inked = rect("inked", 200.0);
    inked["fill"] = json!("{ink}");
    let old = kept(json!([button, inked, rect("wide", 300.0)]));

    let component = old.set(
        "components/button.json",
        "/root/children/0/text",
        json!("Start"),
    );
    let g = &glances(&old, &component)[0];
    assert_eq!(marked(g, None, &[]), ["go changed"]);
    assert_eq!((g.layers.changed, g.layers.moved), (1, 0));
    assert_eq!(g.named[0].title, "Go");

    // Only in dark mode.
    let dark = old.set("tokens/dark.tokens.json", "/ink/$value", json!("#ffffff"));
    let g = &glances(&old, &dark)[0];
    assert_eq!(g.layers.changed, 1);
    assert_eq!(g.modes["color"], ["dark"]);
    assert!(g.only_in_modes);
    assert!(marked(g, None, &[]).is_empty());
    assert_eq!(marked(g, None, &[("color", "dark")]), ["inked changed"]);

    // Only at a breakpoint.
    let md = json!({ "width": 768, "height": 900, "overrides": { "wide": { "width": 99 } } });
    let md = old.set("screens/s.json", "/breakpoints/md", md);
    let g = &glances(&old, &md)[0];
    assert!(marked(g, None, &[]).is_empty() && !g.only_in_modes);
    assert_eq!(marked(g, Some("md"), &[]), ["wide changed"]);
    let states: Vec<LayoutState> = g.layouts.iter().map(|l| l.state).collect();
    assert_eq!(states, [LayoutState::Same, LayoutState::Changed]);
}

#[test]
fn a_glance_at_screens_that_come_go_or_break() {
    let old = kept(json!([rect("a", 0.0)]));
    let mut new = old.clone();
    new.0.remove("screens/s.json");
    let added = screen("t", json!([rect("a", 0.0), rect("b", 20.0)]));
    new.0.insert("screens/t.json".into(), added);
    let g = glances(&old, &new);
    let states: Vec<_> = g.iter().map(|g| (g.id.as_deref(), g.state)).collect();
    assert_eq!(
        states,
        [
            (Some("t"), ScreenState::Added),
            (None, ScreenState::Deleted)
        ]
    );
    // One new screen, not a lot of new layers.
    assert_eq!(g[0].layers, Default::default());
    assert!(marked(&g[0], None, &[]).is_empty());

    let mut broken = old.clone();
    broken.0.insert("screens/s.json".into(), json!("oops"));
    let g = glances(&old, &broken);
    assert!(
        g.len() == 1 && g[0].unreadable && g[0].id.is_none(),
        "{g:?}"
    );

    // A description is in the file, but not in the design.
    let mut noted = old.clone();
    noted.0.get_mut("screens/s.json").unwrap()["description"] = json!("Hi");
    let g = glances(&old, &noted);
    assert!(g.len() == 1 && !g[0].different);
}

/// Both sides show their own commit's text, and a changed string lists the
/// screens it changes.
#[test]
fn a_changed_string_lists_the_screens_that_show_it() {
    let (dir, root) = repo();
    edit(&root, "screens/home.json", |s| {
        s["children"][1]["text"] = json!("{strings.hello}");
    });
    write(&root, "strings/en.arb", json!({ "hello": "Hello" }));
    write(&root, "strings/de.arb", json!({ "hello": "Hallo" }));
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "--quiet", "-m", "strings"]);
    assert_eq!(screens(&root), []);

    write(&root, "strings/en.arb", json!({ "hello": "Hi there" }));
    write(&root, "strings/de.arb", json!({ "hello": "Servus" }));
    let list = screens(&root);
    assert_eq!(list.len(), 1, "{list:#?}");
    assert_eq!(list[0].path, "screens/home.json");
    assert_eq!(list[0].causes, ["strings/en.arb"]);
    let c = compared(&root, "screens/home.json", None);
    assert_eq!(fields(&c.layers[0])[0], ("text", "Hello", "Hi there"));
}

/// Moves the tokens and components of the test project to a library at
/// `library`, relative to it, and commits what is in the repo.
fn use_library(top: &Path, root: &Path, library: &str) -> PathBuf {
    let folder = root.join(library);
    std::fs::create_dir_all(&folder).unwrap();
    for sub in ["tokens", "components"] {
        std::fs::rename(root.join(sub), folder.join(sub)).unwrap();
    }
    edit(root, "screens.json", |m| {
        m["libraries"] = json!([{ "path": library }]);
    });
    git(top, &["add", "--all", "."]);
    git(top, &["commit", "--quiet", "-m", "library"]);
    folder
}

#[test]
fn a_library_in_the_same_repo_is_compared_with_its_own_commit() {
    let (dir, root) = repo();
    let library = use_library(dir.path(), &root, "../system");
    assert_eq!(screens(&root), []);
    write(&library, "tokens/base.tokens.json", tokens("#ff00ff"));
    let list = screens(&root);
    assert_eq!(list.len(), 1, "{list:#?}");
    assert_eq!(list[0].state, ScreenState::Affected);
    let c = compared(&root, "screens/home.json", None);
    assert_eq!(fields(&c.layers[0]), [("fill", "#0000ff", "#ff00ff")]);
}

/// Git has no older version of it, so only the project's own changes show.
#[test]
fn a_library_outside_the_repo_stands_in_as_it_is_now() {
    let outer = tempfile::tempdir().unwrap();
    let (dir, _) = repo();
    let top = outer.path().join("repo");
    std::fs::rename(dir.path(), &top).unwrap();
    let root = top.join("design");
    let library = use_library(&top, &root, "../../system");
    assert_eq!(screens(&root), []);
    write(&library, "tokens/base.tokens.json", tokens("#ff00ff"));
    assert_eq!(screens(&root), []);
    edit(&root, "screens/home.json", |s| {
        s["children"][1]["text"] = json!("Hi there");
    });
    let list = screens(&root);
    assert_eq!(list.len(), 1, "{list:#?}");
    assert_eq!(list[0].layers.changed, 1);
}

/// A change only a state shows is one to review, in that state.
#[test]
fn states_are_compared_too() {
    let (_dir, root) = repo();
    let look = |y: i64| json!({ "overrides": { "title": { "y": y } }, "announce": "It broke" });
    edit(&root, "screens/home.json", |s| {
        s["states"] =
            json!({ "error": look(300), "empty": look(300), "loading": { "when": "It loads" } });
    });
    git(&root, &["commit", "--quiet", "-am", "states"]);
    edit(&root, "screens/home.json", |s| {
        s["states"]["error"] = look(400);
        s["states"].as_object_mut().unwrap().remove("empty");
        s["states"]["offline"] = look(300);
    });
    let found = screens(&root);
    assert!(found[0].different);
    let place = |breakpoint, state| Place { breakpoint, state };
    let c = review(&root, |r| {
        r.compare("screens/home.json", place(None, Some("error")))
            .unwrap()
    });
    let base: Vec<_> = c
        .layouts
        .iter()
        .filter(|l| l.breakpoint.is_none())
        .map(|l| (l.screen_state.as_deref(), l.state))
        .collect();
    // One with no look has nothing to compare.
    assert_eq!(
        base,
        [
            (None, LayoutState::Same),
            (Some("empty"), LayoutState::Removed),
            (Some("error"), LayoutState::Changed),
            (Some("offline"), LayoutState::Added),
        ]
    );
    assert_eq!(c.layouts.len(), 8, "each of them at `md` as well");
    assert_eq!(c.screen_state.as_deref(), Some("error"));
    assert_eq!(ids(&c.layers), [("title", LayerState::Changed)]);
    review(&root, |r| {
        let error = place(Some("md"), Some("error"));
        r.version("screens/home.json", error, Which::Before)
            .unwrap();
        let none = r.compare("screens/home.json", place(None, Some("loading")));
        assert!(matches!(none, Err(ReviewError::NoVersion(_))));
        let g = r.glance("screens/home.json").unwrap();
        let modes = Default::default();
        assert!(g.marks(None, &modes).is_empty());
        let marks = g.marks(place(None, Some("error")), &modes);
        assert_eq!(marks.len(), 1);
        assert_eq!(marks[0].id, "title");
    });
}
