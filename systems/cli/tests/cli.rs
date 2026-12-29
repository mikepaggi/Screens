use serde_json::Value;
use std::{fs, path::Path, process::Command};

fn run(root: &Path, args: &[&str], code: i32) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_systems"))
        .arg("--json")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        output.status.code(),
        Some(code),
        "{args:?}: {text} {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(text.lines().count(), 1);
    let reply: Value = serde_json::from_str(&text).unwrap();
    if code != 0 {
        assert!(reply["error"].is_string());
    }
    reply
}

#[test]
fn terminal_workflow_preserves_aliases_and_previews_writes() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    run(root, &["init", "--check"], 0);
    assert!(!root.join("tokens").exists());
    run(root, &["init"], 0);
    run(root, &["init"], 1);
    assert!(!root.join("screens.json").exists());
    assert_eq!(
        run(root, &["modes"], 0)["collections"][0]["default"],
        "light"
    );
    run(root, &["tokens", "create", "color.brand=#2457ff"], 0);
    run(root, &["tokens", "create", "color.link={color.brand}"], 0);
    let file = root.join("tokens/base.tokens.json");
    let old = fs::read(&file).unwrap();
    let preview = run(
        root,
        &["tokens", "set", "color.brand=#123456", "--check"],
        0,
    );
    assert_eq!(
        preview["changes"][0]["after"]["color"]["brand"]["$value"]["hex"],
        "#123456"
    );
    assert_eq!(fs::read(&file).unwrap(), old);
    run(root, &["tokens", "set", "color.brand=#123456"], 0);
    run(
        root,
        &["tokens", "set-mode", "color.brand", "theme=dark", "#ffffff"],
        0,
    );
    assert_eq!(
        run(root, &["tokens", "list"], 0)["tokens"][1]["value"]["hex"],
        "#123456"
    );
    assert_eq!(
        run(root, &["tokens", "list", "-m", "theme=dark"], 0)["tokens"][1]["value"]["hex"],
        "#ffffff"
    );
    run(root, &["tokens", "set", "color.brand={color.link}"], 1);
    run(root, &["tokens", "list", "-m", "theme=missing"], 1);
    assert_eq!(run(root, &["validate"], 0)["valid"], true);
    run(root, &["tokens", "set"], 2);
}

#[test]
fn imports_preview_dark_overrides_and_protect_hand_edits() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    run(root, &["init"], 0);
    let source = root.join("theme.css");
    fs::write(&source, ":root{--ink:#111111} .dark{--ink:#eeeeee}").unwrap();
    let css = source.to_str().unwrap();
    assert_eq!(
        run(root, &["tokens", "import", css, "--check"], 0)["changes"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        run(root, &["tokens", "list"], 0)["tokens"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    run(root, &["tokens", "import", css], 0);
    assert_eq!(
        run(root, &["tokens", "list", "-m", "theme=dark"], 0)["tokens"][0]["value"]["hex"],
        "#eeeeee"
    );
    run(root, &["tokens", "set", "ink=#ff0000"], 0);
    run(root, &["tokens", "import", css], 1);
    assert_eq!(
        run(root, &["tokens", "list"], 0)["tokens"][0]["value"]["hex"],
        "#ff0000"
    );
    run(root, &["tokens", "import", css, "--overwrite"], 0);
    run(root, &["validate"], 0);
}

#[test]
fn flat_library_and_legacy_json_need_no_manifest() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    fs::create_dir(root.join("tokens")).unwrap();
    let source = root.join("space.json");
    fs::write(&source, r#"{"gap":{"type":"dimension","value":"8px"}}"#).unwrap();
    run(root, &["tokens", "import", source.to_str().unwrap()], 0);
    run(root, &["tokens", "set", "gap=16"], 0);
    assert_eq!(
        run(root, &["tokens", "list"], 0)["tokens"][0]["value"]["value"],
        16
    );
    fs::write(
        root.join("tokens/bad.tokens.json"),
        r#"{"x":{"$value":"{missing}"}}"#,
    )
    .unwrap();
    run(root, &["validate"], 1);
    fs::write(root.join("screens.json"), "{}").unwrap();
    run(root, &["tokens", "create", "space=4"], 1);
}

#[test]
fn a_flat_import_cannot_promote_dark_values_to_defaults() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    fs::create_dir(root.join("tokens")).unwrap();
    let source = root.join("theme.css");
    fs::write(&source, ":root{--ink:#111111} .dark{--ink:#eeeeee}").unwrap();
    let args = ["tokens", "import", source.to_str().unwrap()];
    let error = run(root, &args, 1);
    assert!(error["error"].as_str().unwrap().contains("resolver"));
    assert_eq!(fs::read_dir(root.join("tokens")).unwrap().count(), 0);
}

#[test]
fn split_json_themes_and_text_output_work_from_the_library_folder() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    run(root, &["init"], 0);
    fs::write(
        root.join("light.json"),
        r##"{"ink":{"type":"color","value":"#111111"}}"##,
    )
    .unwrap();
    fs::write(
        root.join("dark.json"),
        r##"{"ink":{"type":"color","value":"#eeeeee"}}"##,
    )
    .unwrap();
    let invoke = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_systems"))
            .current_dir(root)
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    };
    invoke(&["tokens", "import", "light.json", "--dark", "dark.json"]);
    invoke(&["tokens", "set", "ink=#333333"]);
    assert!(invoke(&["tokens", "list"]).contains("#333333"));
    assert!(invoke(&["tokens", "list", "-m", "theme=dark"]).contains("#eeeeee"));
}
