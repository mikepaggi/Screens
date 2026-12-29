use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};
use tempfile::{TempDir, tempdir};

const CARD: &str = include_str!("../../examples/declarations/contract.json");

fn fixture() -> TempDir {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("contract.json"), CARD).unwrap();
    dir
}

fn generate(root: &Path, language: &str, flags: &[&str], code: i32) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_systems"))
        .arg("-C")
        .arg(root)
        .args([
            "--json",
            "generate",
            language,
            "--contract",
            "contract.json",
        ])
        .args(flags)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(code), "{out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

fn round_trip(language: &str, file: &str) -> String {
    let dir = fixture();
    let root = dir.path();
    let path = root.join(file);
    let preview = generate(root, language, &["--check"], 0);
    assert_eq!(preview["outputs"][0]["file"], file);
    assert_eq!(generate(root, language, &["--verify"], 1)["valid"], false);
    assert!(!root.join("dist").exists());
    generate(root, language, &[], 0);
    let text = fs::read_to_string(&path).unwrap();
    assert_eq!(preview["outputs"][0]["content"], text);
    assert_eq!(
        generate(root, language, &["--verify"], 0)["outputs"][0]["changed"],
        false
    );
    fs::write(&path, "stale").unwrap();
    generate(root, language, &["--verify"], 1);
    assert_eq!(fs::read_to_string(&path).unwrap(), "stale");
    text
}

#[test]
fn typescript_props() {
    let text = round_trip("typescript", "dist/Components.d.ts");
    assert!(text.contains("readonly title: string;"));
    assert!(text.contains("readonly iconSrc?: string;"));
    assert!(text.contains(r#"readonly size?: "compact" | "regular";"#));
}

fn rejected(language: &str, pointer: &str, value: Value, error: &str) {
    let dir = fixture();
    let mut card: Value = serde_json::from_str(CARD).unwrap();
    *card["components"]["card"].pointer_mut(pointer).unwrap() = value;
    fs::write(dir.path().join("contract.json"), card.to_string()).unwrap();
    let reply = generate(dir.path(), language, &[], 2);
    assert!(reply["error"].as_str().unwrap().contains(error), "{reply}");
    assert!(!dir.path().join("dist").exists());
}

#[test]
fn invalid_react_names() {
    for (name, error) in [
        ("class", "reserved"),
        ("bad-key", "unsupported"),
        ("title", "ambiguous"),
    ] {
        rejected(
            "typescript",
            "/bindings/react/props/icon",
            json!(name),
            error,
        );
    }
    rejected(
        "typescript",
        "/bindings/react/name",
        json!("Icon"),
        "duplicate",
    );
}

#[cfg(unix)]
#[test]
fn refuses_linked_destinations() {
    use std::os::unix::fs::symlink;
    let dir = fixture();
    let other = tempdir().unwrap();
    symlink(other.path(), dir.path().join("dist")).unwrap();
    generate(dir.path(), "typescript", &[], 2);
    assert!(!other.path().join("Components.d.ts").exists());
}

#[test]
#[ignore = "requires tsc 4.4 or later"]
fn compile_typescript() {
    let dir = fixture();
    generate(dir.path(), "typescript", &[], 0);
    fs::write(
        dir.path().join("consumer.ts"),
        include_str!("../../examples/declarations/consumer.ts"),
    )
    .unwrap();
    assert!(
        Command::new("tsc")
            .current_dir(dir.path())
            .args([
                "--noEmit",
                "--strict",
                "--exactOptionalPropertyTypes",
                "consumer.ts"
            ])
            .status()
            .unwrap()
            .success()
    );
}
