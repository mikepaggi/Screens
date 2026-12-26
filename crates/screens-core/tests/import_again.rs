//! Importing a file again: what changes, what would be lost, and where the
//! tokens are from.

use screens_core::edit;
use screens_core::import::{ImportError, Replace, TokenChange, import_text, import_tokens};
use screens_core::project::Project;
use screens_core::tokens::SOURCE_KEY;
use serde_json::{Value as Json, json};
use std::path::{Path, PathBuf};

fn put(root: &Path, file: &str, text: &str) -> PathBuf {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, text).unwrap();
    path
}

fn read(path: &Path) -> Json {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// A repository with a project in it, one screen of which uses `color.old`.
fn repo() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), ".git/HEAD", "");
    let root = dir.path().join("app.screens");
    let manifest = json!({ "format": "screens/0", "name": "T" });
    put(&root, "screens.json", &manifest.to_string());
    let screen = json!({ "format": "screens/0", "id": "home", "name": "Home", "width": 100, "height": 100,
        "children": [{ "id": "box", "type": "rect", "width": 10, "height": 10, "fill": "{color.old}" }] });
    put(&root, "screens/home.json", &screen.to_string());
    (dir, root)
}

fn record(path: &Path) -> Json {
    read(path)["$extensions"][SOURCE_KEY].clone()
}

const FIRST: &str = ":root { --color-ink: #111111; --color-old: #222222; --color-same: #333333; --color-gone: #444444 }
.dark { --color-ink: #eeeeee }";
const SECOND: &str = ":root { --color-ink: #000000; --color-same: #333333; --color-new: #555555 }
.dark { --color-ink: #ffffff }";

fn paths(list: &[TokenChange]) -> Vec<String> {
    let name = |c: &TokenChange| match &c.mode {
        Some(mode) => format!("{} in {mode}", c.path),
        None => c.path.clone(),
    };
    list.iter().map(name).collect()
}

#[test]
fn a_check_says_what_changes_and_writes_nothing() {
    let (dir, root) = repo();
    let css = put(dir.path(), "acme.css", FIRST);
    let files = [css.clone()];
    let r = import_tokens(&files, None, &root, Replace::Check).unwrap();
    assert_eq!((r.tokens, r.changes), (4, None));
    assert_eq!(r.dark.unwrap().tokens, 1);
    assert!(!root.join("tokens").exists());

    let r = import_tokens(&files, None, &root, Replace::Safely).unwrap();
    assert!(r.changes.is_none());
    let all = || {
        let files = ["acme.tokens.json", "tokens.resolver.json"];
        files.map(|f| std::fs::read_to_string(root.join("tokens").join(f)).unwrap())
    };
    let before = all();
    // The same file again changes nothing, not even the text.
    let r = import_tokens(&files, None, &root, Replace::Safely).unwrap();
    assert!(r.changes.unwrap().is_empty());
    assert_eq!(all(), before);

    std::fs::write(&css, SECOND).unwrap();
    let r = import_tokens(&files, None, &root, Replace::Check).unwrap();
    assert_eq!(all(), before);
    let changes = r.changes.unwrap();
    assert_eq!(paths(&changes.added), ["color.new"]);
    assert_eq!(paths(&changes.changed), ["color.ink", "color.ink in dark"]);
    assert_eq!(
        (&changes.changed[0].from, &changes.changed[0].to),
        (&Some("#111111".into()), &Some("#000000".into()))
    );
    assert_eq!(paths(&changes.removed), ["color.gone", "color.old"]);
    assert!(changes.removed[0].used_by.is_empty());
    assert_eq!(changes.removed[1].used_by, ["screen home"]);
    assert!(!changes.loses_edits());

    // Another file still has it, so nothing on the screen is missing.
    let own = r##"{ "color": { "old": { "$type": "color", "$value": "#222222" } } }"##;
    put(&root, "tokens/own.tokens.json", own);
    let resolver = root.join("tokens/tokens.resolver.json");
    let mut doc = read(&resolver);
    let sources = doc["sets"]["base"]["sources"].as_array_mut().unwrap();
    sources.push(json!({ "$ref": "own.tokens.json" }));
    std::fs::write(&resolver, doc.to_string()).unwrap();
    let r = import_tokens(&files, None, &root, Replace::Safely).unwrap();
    let removed = r.changes.unwrap().removed;
    assert_eq!(paths(&removed), ["color.gone", "color.old"]);
    assert!(removed.iter().all(|c| c.used_by.is_empty()));
}

#[test]
fn changes_made_since_are_not_lost_without_asking() {
    let (dir, root) = repo();
    let files = [put(dir.path(), "acme.css", FIRST)];
    let again = |replace| import_tokens(&files, None, &root, replace);
    again(Replace::Safely).unwrap();
    let file = root.join("tokens/acme.tokens.json");
    let dark = root.join("tokens/color-mode/acme-dark.tokens.json");
    let imported = std::fs::read_to_string(&file).unwrap();

    // Written another way, it is still what was imported.
    std::fs::write(&file, read(&file).to_string()).unwrap();
    again(Replace::Safely).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), imported);

    for edited in [&file, &dark] {
        let name = edited.strip_prefix(&root).unwrap().to_string_lossy();
        let name = name.replace('\\', "/");
        let mut doc = read(edited);
        doc["color"]["ink"]["$description"] = json!("Ours");
        std::fs::write(edited, doc.to_string()).unwrap();
        let mine = std::fs::read_to_string(edited).unwrap();
        let e = again(Replace::Safely).unwrap_err();
        assert!(e.to_string().contains(&name), "{e}");
        let ImportError::LosesEdits(changes) = e else {
            panic!("{e}")
        };
        assert_eq!((&changes.edited, changes.unknown.len()), (&vec![name], 0));
        assert_eq!(changes.changed[0].also, ["description"]);
        assert_eq!(std::fs::read_to_string(edited).unwrap(), mine);
        assert!(
            again(Replace::Check)
                .unwrap()
                .changes
                .unwrap()
                .loses_edits()
        );
        again(Replace::Always).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), imported);
        assert!(
            !again(Replace::Safely)
                .unwrap()
                .changes
                .unwrap()
                .loses_edits()
        );
    }

    // A file that nobody imported may be someone's own.
    let own = r##"{ "a": { "$type": "color", "$value": "#222222" } }"##;
    let own = put(&root, "tokens/own.tokens.json", own);
    let e = import_text("own.css", ":root { --b: #111111 }", &root).unwrap_err();
    assert!(e.to_string().contains("doesn't say it was imported"), "{e}");
    assert!(read(&own).get("a").is_some());
    // Nothing is lost when it only gets more.
    import_text("own.css", ":root { --a: #222222; --b: #111111 }", &root).unwrap();
    assert!(read(&own).get("b").is_some());
}

#[test]
fn a_file_says_where_its_tokens_are_from() {
    let (dir, root) = repo();
    let package = "node_modules/@acme/tokens";
    let about = r#"{ "name": "@acme/tokens", "version": "3.2.0" }"#;
    put(dir.path(), &format!("{package}/package.json"), about);
    let css = put(dir.path(), &format!("{package}/dist/acme.css"), FIRST);
    import_tokens(&[css], None, &root, Replace::Safely).unwrap();
    for file in ["acme.tokens.json", "color-mode/acme-dark.tokens.json"] {
        let mut source = record(&root.join("tokens").join(file));
        let print = source.as_object_mut().unwrap().remove("fingerprint");
        assert_eq!(print.unwrap().as_str().unwrap().len(), 16);
        assert_eq!(
            source,
            json!({ "files": ["../node_modules/@acme/tokens/dist/acme.css"],
                "package": "@acme/tokens", "version": "3.2.0" })
        );
    }

    // From outside the repository, only the name, and not an app's own version.
    let other = tempfile::tempdir().unwrap();
    let about = r#"{ "name": "app", "version": "0.0.1", "private": true }"#;
    put(other.path(), "package.json", about);
    let json = put(other.path(), "a/b.json", r#"{ "b": { "$value": 1 } }"#);
    import_tokens(&[json], None, &root, Replace::Safely).unwrap();
    let source = record(&root.join("tokens/b.tokens.json"));
    assert_eq!(source["files"], json!(["b.json"]));
    assert!(source.get("package").is_none());

    // Tokens without a file say it themselves.
    let extensions = json!({ "com.other": 1, SOURCE_KEY: { "files": ["Theme.swift", "/Users/me/Color.swift"] } });
    let doc = json!({ "$extensions": extensions, "c": { "$value": 1 } });
    import_text("c.json", &doc.to_string(), &root).unwrap();
    let c = root.join("tokens/c.tokens.json");
    assert_eq!(record(&c)["files"], json!(["Theme.swift", "Color.swift"]));
    assert_eq!(read(&c)["$extensions"]["com.other"], 1);
}

#[test]
fn an_edit_keeps_the_source_and_counts_as_a_change() {
    let (dir, root) = repo();
    let files = [put(dir.path(), "acme.css", FIRST)];
    import_tokens(&files, None, &root, Replace::Safely).unwrap();
    let file = root.join("tokens/acme.tokens.json");
    let before = record(&file);
    let mut project = Project::open(&root).unwrap();
    edit::set_field(&mut project, "home", "box", "fill", json!("#abcdef")).unwrap();
    edit::promote_to_token(&mut project, "home", "box", "fill", "color.mine", None).unwrap();
    assert_eq!(record(&file), before);
    let e = import_tokens(&files, None, &root, Replace::Safely).unwrap_err();
    let ImportError::LosesEdits(changes) = e else {
        panic!("{e}")
    };
    assert_eq!(paths(&changes.removed), ["color.mine"]);
    assert_eq!(changes.removed[0].used_by, ["screen home"]);
}

#[test]
fn an_inferred_value_is_marked() {
    let (_dir, root) = repo();
    let how = |text: &str| json!({ SOURCE_KEY: { "inferred": text } });
    let doc = json!({ "color": { "$type": "color",
        "old": { "$value": "#111111", "$extensions": how("measured in a screenshot") },
        "text": { "$value": "{color.old}" },
        "said": { "$value": "#111111", "$description": "Inferred from the logo" },
        "read": { "$value": "#111111", "$description": "Not Inferred from anything" },
    } });
    import_text("a.json", &doc.to_string(), &root).unwrap();
    let tokens = Project::open(&root).unwrap().tokens;
    let inferred = |path: &str| tokens.inferred(path).map(str::to_owned);
    let measured = Some("measured in a screenshot".to_owned());
    assert_eq!(inferred("color.old"), measured);
    assert_eq!(inferred("color.text"), measured, "it has the same value");
    assert_eq!(inferred("color.said"), Some("from the logo".into()));
    assert_eq!(inferred("color.read"), None);

    let bad = json!({ "a": { "$value": 1, "$extensions": { SOURCE_KEY: { "inferred": true } } } });
    let e = import_text("bad.json", &bad.to_string(), &root).unwrap_err();
    assert!(e.to_string().contains("inferred"), "{e}");
}
