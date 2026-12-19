use std::process::Command;

fn screens() -> Command {
    Command::new(env!("CARGO_BIN_EXE_screens"))
}

#[test]
fn init_validate_render_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("demo.screens");
    let p = project.to_str().unwrap();

    assert!(
        screens()
            .args(["init", p, "--name", "Demo"])
            .status()
            .unwrap()
            .success()
    );
    let manifest = std::fs::read_to_string(project.join("screens.json")).unwrap();
    assert!(manifest.contains("\"name\": \"Demo\""));

    let out = screens()
        .args(["-C", p, "validate", "--json"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["errors"], 0);

    let png = dir.path().join("home.png");
    let status = screens()
        .args([
            "-C",
            p,
            "render",
            "home",
            "--scale",
            "1",
            "-o",
            png.to_str().unwrap(),
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let bytes = std::fs::read(&png).unwrap();
    assert_eq!(&bytes[1..4], b"PNG");
    let width = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
    let height = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
    assert_eq!((width, height), (390, 844));
}

#[test]
fn imports_css_tokens() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("demo.screens");
    let p = project.to_str().unwrap();
    assert!(screens().args(["init", p]).status().unwrap().success());
    let css = dir.path().join("brand.css");
    std::fs::write(&css, ":root { --brand-ink: #101010; --brand-gap: 12px; }").unwrap();
    let out = screens()
        .args(["-C", p, "--json", "tokens", "import", css.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let list = screens()
        .args(["-C", p, "--json", "tokens", "list"])
        .output()
        .unwrap();
    let rows: serde_json::Value = serde_json::from_slice(&list.stdout).unwrap();
    assert!(
        rows.as_array()
            .unwrap()
            .iter()
            .any(|r| r["path"] == "brand.ink" && r["value"] == "#101010")
    );
}

#[test]
fn schema_is_json() {
    let out = screens().args(["schema", "screen"]).output().unwrap();
    let schema: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(schema["title"], "Screen");
}

#[test]
fn bench_times_each_stage_and_checks_budgets() {
    let out = screens()
        .args([
            "--json",
            "bench",
            "--screens",
            "1",
            "--layers",
            "8",
            "--iterations",
            "1",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    for stage in ["load_ms", "layout_ms", "validate_ms", "render_ms"] {
        assert!(v["results"][stage].as_f64().unwrap() >= 0.0, "{stage}");
    }

    // A budget nothing can meet fails the run and names the stage.
    let dir = tempfile::tempdir().unwrap();
    let budget = dir.path().join("budget.json");
    std::fs::write(&budget, r#"{ "render_ms": 0 }"#).unwrap();
    let out = screens()
        .args([
            "bench",
            "--screens",
            "1",
            "--layers",
            "8",
            "--iterations",
            "1",
            "--budget",
        ])
        .arg(&budget)
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("render_ms"));
}
