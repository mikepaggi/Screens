//! CSS variables that refer to one that is not in their file.

use screens_core::import::{ImportReport, Replace, import_text, import_tokens};
use screens_core::project::Project;
use screens_core::validate::validate_project;
use serde_json::json;
use std::path::{Path, PathBuf};

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let manifest = json!({ "format": "screens/0", "name": "T" });
    std::fs::write(dir.path().join("screens.json"), manifest.to_string()).unwrap();
    dir
}

fn css(root: &Path, name: &str, text: &str) -> PathBuf {
    let path = root.join(name);
    std::fs::write(&path, text).unwrap();
    path
}

fn errors(root: &Path) -> Vec<String> {
    let found = validate_project(&Project::open(root).unwrap());
    found.iter().map(|d| d.to_string()).collect()
}

fn together(root: &Path, files: &[PathBuf]) -> ImportReport {
    import_tokens(files, Some("acme"), root, Replace::default()).unwrap()
}

const THEME: &str =
    ":root { --link: var(--blue); --hover: var(--link); --page: #ffffff; --ink: #111111;
  --shade: 0 1px 2px red; --card: var(--shade); --text: var(--ink) }
.dark { --page: var(--black); --link: #0000ff; --ink: #eeeeee }";
const BASE: &str = ":root { --blue: #2457f5; --black: #000000; --blue-soft: #aabbff }";

#[test]
fn a_reference_to_nothing_is_skipped() {
    let dir = project();
    let root = dir.path();
    let r = import_text("theme.css", THEME, root).unwrap();
    assert_eq!(
        r.skipped,
        [
            "--shade: 0 1px 2px red (unsupported value)",
            "card: refers to `shade`, which was skipped",
            "hover: refers to `link`, which was skipped",
            "link: refers to `blue`, which is not in the file or the project",
            "page (dark): refers to `black`, which is not in the file or the project",
        ]
    );
    // Without its light value, the dark one of `link` changes nothing.
    assert_eq!((r.tokens, r.dark.unwrap().tokens), (3, 1));
    assert_eq!(errors(root), [""; 0]);
}

#[test]
fn a_reference_to_a_token_of_the_project_stays() {
    let dir = project();
    let root = dir.path();
    // `blue` has a value besides `blue.soft`, so its token is `blue.$root`.
    import_text("base.css", BASE, root).unwrap();
    let r = import_text("theme.css", THEME, root).unwrap();
    assert_eq!(r.skipped.len(), 2, "{:?}", r.skipped);
    assert_eq!(errors(root), [""; 0]);
    let tokens = Project::open(root).unwrap().tokens;
    assert_eq!(tokens.color("hover").unwrap().to_hex(), "#2457f5");

    // Not to one that this import takes away.
    import_text("own.css", ":root { --a: #111111; --b: var(--a) }", root).unwrap();
    let r = import_text("own.css", ":root { --b: var(--a); --c: 1px }", root).unwrap();
    assert_eq!(r.tokens, 1);
    assert_eq!(errors(root), [""; 0]);
}

#[test]
fn css_files_are_imported_together() {
    let dir = project();
    let root = dir.path();
    // A block that isn't closed ends with its file.
    let open = THEME.trim_end_matches('}');
    let files = [css(root, "theme.css", open), css(root, "base.css", BASE)];
    let r = together(root, &files);
    assert_eq!(r.skipped.len(), 2, "{:?}", r.skipped);
    assert_eq!((r.tokens, r.dark.unwrap().tokens), (8, 3));
    assert_eq!(errors(root), [""; 0]);
    let tokens = Project::open(root).unwrap().tokens;
    assert_eq!(tokens.color("hover").unwrap().to_hex(), "#2457f5");

    // Of two values, the first file's is used.
    let more = css(root, "more.css", ":root { --blue: #123456 }");
    let r = together(root, &[files[1].clone(), more]);
    assert_eq!(r.skipped, ["--blue: #123456 (defined twice)"]);

    let json = css(root, "a.json", r#"{ "a": { "$value": 1 } }"#);
    let mixed = [files[1].clone(), json];
    let e = import_tokens(&mixed, Some("acme"), root, Replace::default()).unwrap_err();
    assert!(e.to_string().contains("CSS"), "{e}");
}

#[test]
fn a_reference_that_goes_in_a_circle_is_skipped() {
    let dir = project();
    let root = dir.path();
    let text = "@theme inline { --font: var(--font); --body: var(--font); --ink: var(--ink) }
:root { --ink: #111111; --a: var(--b); --b: var(--a); --c: var(--a);
  --page: #ffffff; --card: var(--page) }
.dark { --page: var(--card); --ink: var(--ink) }";
    let r = import_text("theme.css", text, root).unwrap();
    assert_eq!(
        r.skipped,
        [
            "--font: var(--font) (refers to itself)",
            "--ink: var(--ink) (refers to itself)",
            "--ink: var(--ink) (refers to itself)",
            "a: refers to itself through `b`",
            "b: refers to itself through `a`",
            "body: refers to `font`, which was skipped",
            "c: refers to `a`, which was skipped",
            "page (dark): refers to itself through `card`",
        ]
    );
    assert_eq!((r.tokens, r.dark.is_none()), (3, true));
    assert_eq!(errors(root), [""; 0]);
    let tokens = Project::open(root).unwrap().tokens;
    assert_eq!(tokens.color("ink").unwrap().to_hex(), "#111111");
}
