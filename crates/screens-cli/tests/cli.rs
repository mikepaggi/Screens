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
fn init_gives_a_project_outside_git_its_own_history() {
    let dir = tempfile::tempdir().unwrap();
    let init = |name: &str| {
        let project = dir.path().join(name);
        let out = screens()
            .args(["--json", "init", project.to_str().unwrap()])
            .output()
            .unwrap();
        assert!(out.status.success());
        let reply: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        (project.join(".git").exists(), reply["localHistory"].clone())
    };
    assert_eq!(init("alone.screens"), (true, true.into()));
    std::fs::create_dir(dir.path().join(".dropbox.cache")).unwrap();
    let synced = dir.path().join("synced.screens");
    let out = screens().args(["init", synced.to_str().unwrap()]).output();
    let said = String::from_utf8(out.unwrap().stdout).unwrap();
    assert!(
        said.contains("Warning: Dropbox syncs this folder"),
        "{said}"
    );
    std::fs::create_dir(dir.path().join(".git")).unwrap();
    assert_eq!(init("in-a-repo.screens"), (false, false.into()));
}

#[test]
fn init_leaves_existing_project_folders_alone() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("demo.screens");
    let p = project.to_str().unwrap();
    std::fs::create_dir_all(project.join("screens")).unwrap();
    std::fs::create_dir(project.join("assets")).unwrap();
    let home = project.join("screens/home.json");
    std::fs::write(&home, "mine").unwrap();
    std::fs::write(project.join("README.md"), "about").unwrap();
    let names = |folder: &std::path::Path| {
        let mut names: Vec<_> = std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    };

    let out = screens().args(["init", p]).output().unwrap();
    let error = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(2), "{error}");
    assert!(error.contains("screens, assets"), "{error}");
    assert_eq!(std::fs::read_to_string(&home).unwrap(), "mine");
    assert_eq!(names(&project), ["README.md", "assets", "screens"]);
    assert_eq!(names(&project.join("screens")), ["home.json"]);
    assert!(names(&project.join("assets")).is_empty());

    // Files that are not part of a project are no reason to refuse.
    std::fs::remove_dir_all(project.join("screens")).unwrap();
    std::fs::remove_dir(project.join("assets")).unwrap();
    assert!(screens().args(["init", p]).status().unwrap().success());
    let readme = std::fs::read_to_string(project.join("README.md")).unwrap();
    assert_eq!(readme, "about");
    assert!(home.is_file());

    let file = project.join("README.md");
    let out = screens().arg("init").arg(&file).output().unwrap();
    let error = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(2), "{error}");
    assert!(error.contains("is not a folder"), "{error}");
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
fn an_import_without_a_dark_theme_lists_the_dark_values_that_stay() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("demo.screens");
    let p = project.to_str().unwrap();
    assert!(screens().args(["init", p]).status().unwrap().success());
    let css = dir.path().join("brand.css");
    std::fs::write(&css, ":root { --color-text-primary: #123456 }").unwrap();
    let import = ["-C", p, "tokens", "import", css.to_str().unwrap()];
    let out = screens().args(import).output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    let line = "kept the project's dark value of color.text.primary; the files give none to use";
    assert!(text.contains(line), "{text}");
    let out = screens().arg("--json").args(import).output().unwrap();
    let reply: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(reply["keepsDark"][0], "color.text.primary");
}

#[test]
fn importing_again_shows_what_changes() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("demo.screens");
    let p = project.to_str().unwrap();
    assert!(screens().args(["init", p]).status().unwrap().success());
    let css = dir.path().join("brand.css");
    std::fs::write(&css, ":root { --brand-ink: #101010; --brand-old: #202020 }").unwrap();
    let css = css.to_str().unwrap();
    let run = |args: &[&str]| {
        let out = screens().args(["-C", p]).args(args).output().unwrap();
        let text = [out.stdout, out.stderr].map(|t| String::from_utf8(t).unwrap());
        (out.status.success(), text.concat())
    };
    assert!(run(&["tokens", "import", css]).0);
    let file = project.join("tokens/brand.tokens.json");
    let imported = std::fs::read_to_string(&file).unwrap();
    assert!(imported.contains("screens.source") && !imported.contains(css));
    assert!(run(&["fmt"]).0);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), imported);

    std::fs::write(css, ":root { --brand-ink: #303030; --brand-new: #404040 }").unwrap();
    let (ok, text) = run(&["tokens", "import", css, "--check"]);
    assert!(ok, "{text}");
    for line in [
        "1 added, 1 changed, 1 removed",
        "added    brand.new  #404040",
        "changed  brand.ink  #101010 → #303030",
        "removed  brand.old  #202020",
        "Nothing was written.",
    ] {
        assert!(text.contains(line), "{line} in {text}");
    }
    assert_eq!(std::fs::read_to_string(&file).unwrap(), imported);

    let mine = imported.replacen(
        "\"brand\": {",
        "\"brand\": { \"mine\": { \"$type\": \"number\", \"$value\": 1 },",
        1,
    );
    std::fs::write(&file, &mine).unwrap();
    let (ok, text) = run(&["tokens", "import", css]);
    assert!(!ok && text.contains("--overwrite"), "{text}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), mine);
    assert!(run(&["tokens", "import", css, "--overwrite"]).0);
    assert!(!std::fs::read_to_string(&file).unwrap().contains("mine"));
}

#[test]
fn lists_tokens_for_a_field() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("demo.screens");
    let p = project.to_str().unwrap();
    assert!(screens().args(["init", p]).status().unwrap().success());
    let out = screens()
        .args(["-C", p, "--json", "tokens", "list", "--field", "radius"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let rows: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let paths: Vec<&str> = rows
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["path"].as_str().unwrap())
        .collect();
    assert_eq!(paths, ["radius.full", "radius.md", "radius.sm"]);
    assert_eq!(rows[0]["scopes"], serde_json::json!(["radius"]));
    let bad = screens()
        .args(["-C", p, "tokens", "list", "--field", "x"])
        .output()
        .unwrap();
    assert!(!bad.status.success());
}

#[test]
fn lists_motion_tokens_with_their_values() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("demo.screens");
    let p = project.to_str().unwrap();
    assert!(screens().args(["init", p]).status().unwrap().success());
    let made = screens()
        .args(["-C", p, "tokens", "create"])
        .arg(r#"motion.fast={"$type":"duration","$value":{"value":0.15,"unit":"s"}}"#)
        .arg(r#"motion.out={"$type":"cubicBezier","$value":[0,0,0.2,1]}"#)
        .arg(r#"motion.enter={"$type":"transition","$value":{"duration":"{motion.fast}","timingFunction":"{motion.out}"}}"#)
        .output()
        .unwrap();
    assert!(
        made.status.success(),
        "{}",
        String::from_utf8_lossy(&made.stderr)
    );
    let out = screens()
        .args(["-C", p, "--json", "tokens", "list"])
        .output()
        .unwrap();
    let rows: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let value = |path: &str| {
        let row = rows.as_array().unwrap().iter().find(|r| r["path"] == path);
        row.unwrap()["value"].as_str().unwrap().to_owned()
    };
    assert_eq!(value("motion.fast"), "150ms");
    assert_eq!(value("motion.out"), "[0.0,0.0,0.2,1.0]");
    let enter: serde_json::Value = serde_json::from_str(&value("motion.enter")).unwrap();
    assert_eq!(
        enter,
        serde_json::json!({ "duration": 150.0, "delay": 0.0, "timingFunction": [0.0, 0.0, 0.2, 1.0] })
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
    for stage in [
        "load_ms",
        "layout_ms",
        "validate_ms",
        "render_ms",
        "redraw_ms",
    ] {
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

#[test]
fn export_writes_every_layout_with_a11y_notes() {
    let dir = tempfile::tempdir().unwrap();
    let project = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/starter.screens"
    );
    let out_dir = dir.path().join("shots");
    let out = screens()
        .args([
            "-C", project, "--json", "export", "home", "--a11y", "--scale", "1", "-o",
        ])
        .arg(&out_dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let images = report["images"].as_array().unwrap();
    // The base design, then the starter's breakpoints narrowest first.
    let layouts: Vec<_> = images.iter().map(|i| i["breakpoint"].clone()).collect();
    assert_eq!(layouts, [serde_json::Value::Null, "md".into(), "lg".into()]);
    for i in images {
        for key in [&i["image"], &i["a11y"]["image"], &i["a11y"]["notes"]] {
            assert!(out_dir.join(key.as_str().unwrap()).is_file(), "{key}");
        }
        assert!(!i["a11y"]["readingOrder"].as_array().unwrap().is_empty());
    }
    let png = std::fs::read(out_dir.join("home.png")).unwrap();
    let width = u32::from_be_bytes(png[16..20].try_into().unwrap());
    assert_eq!(width, 390);
    let notes = std::fs::read_to_string(out_dir.join("home.a11y.md")).unwrap();
    assert!(
        notes.contains("| 1 | heading (level 1) | Welcome back |"),
        "{notes}"
    );
    let index: serde_json::Value =
        serde_json::from_slice(&std::fs::read(out_dir.join("index.json")).unwrap()).unwrap();
    assert_eq!(index["images"].as_array().unwrap().len(), 3);

    let out = screens()
        .args(["-C", project, "export", "nope", "-o"])
        .arg(&out_dir)
        .output()
        .unwrap();
    assert!(!out.status.success());
}

#[test]
fn export_shows_chosen_modes_and_every_mode() {
    let dir = tempfile::tempdir().unwrap();
    let project = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/starter.screens"
    );
    let run = |folder: &str, args: &[&str]| {
        screens()
            .args(["-C", project, "--json", "export", "home", "--scale", "1"])
            .args(args)
            .arg("-o")
            .arg(dir.path().join(folder))
            .output()
            .unwrap()
    };
    let export = |folder: &str, args: &[&str]| -> Vec<serde_json::Value> {
        let out = run(folder, args);
        assert!(out.status.success(), "{args:?}: {out:?}");
        let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        let index = std::fs::read(dir.path().join(folder).join("index.json")).unwrap();
        let index: serde_json::Value = serde_json::from_slice(&index).unwrap();
        assert_eq!(report, index);
        report["images"].as_array().unwrap().clone()
    };
    let files = |images: &[serde_json::Value]| -> Vec<String> {
        let name = |i: &serde_json::Value| i["image"].as_str().unwrap().to_owned();
        images.iter().map(name).collect()
    };
    let read = |folder: &str, file: &str| std::fs::read(dir.path().join(folder).join(file));

    let plain = export("plain", &[]);
    assert_eq!(files(&plain), ["home.png", "home@md.png", "home@lg.png"]);
    assert!(plain.iter().all(|i| i.get("modes").is_none()));

    let dark = export("dark", &["-m", "Color-Mode=dark"]);
    assert_eq!(
        files(&dark),
        ["home.dark.png", "home@md.dark.png", "home@lg.dark.png"]
    );
    let modes = serde_json::json!({ "color-mode": "dark", "density": "comfortable" });
    assert!(dark.iter().all(|i| i["modes"] == modes), "{dark:?}");

    let all = export("all", &["--all-modes", "--a11y"]);
    assert_eq!(
        files(&all),
        [
            "home.png",
            "home.dark.png",
            "home.compact.png",
            "home@md.png",
            "home@md.dark.png",
            "home@md.compact.png",
            "home@lg.png",
            "home@lg.dark.png",
            "home@lg.compact.png",
        ]
    );
    assert_eq!(
        all[2]["modes"],
        serde_json::json!({ "color-mode": "light", "density": "compact" })
    );
    assert_eq!(all[1]["a11y"]["image"], "home.dark.a11y.png");
    let notes = String::from_utf8(read("all", "home@md.dark.a11y.md").unwrap()).unwrap();
    assert!(notes.contains(" at md, color-mode dark:"), "{notes}");
    // The same pictures as without the option, and as `-m` makes.
    let (light, dark) = (
        read("all", "home.png").unwrap(),
        read("all", "home.dark.png").unwrap(),
    );
    assert_eq!(light, read("plain", "home.png").unwrap());
    assert_eq!(dark, read("dark", "home.dark.png").unwrap());
    assert_ne!(light, dark);

    let both = export(
        "both",
        &["--all-modes", "--base-only", "-m", "color-mode=dark"],
    );
    assert_eq!(files(&both), ["home.dark.png", "home.dark.compact.png"]);

    for (bad, why) in [
        ("theme=dark", "collection `theme` does not exist"),
        ("color-mode=dim", "`color-mode` has no mode `dim`"),
        ("dark", "collection=mode"),
    ] {
        let out = run("bad", &["-m", bad]);
        assert!(!out.status.success(), "{bad}");
        // `--json` prints errors on stdout.
        let err = String::from_utf8_lossy(&out.stdout);
        assert!(err.contains(why), "{out:?}");
    }
    assert!(
        !dir.path().join("bad").exists(),
        "a bad mode writes nothing"
    );
}

#[test]
fn selection_reports_the_app_window() {
    let example = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/starter.screens"
    );
    let state = tempfile::tempdir().unwrap();
    let run = |json: bool| {
        let mut cmd = screens();
        cmd.env("SCREENS_STATE_DIR", state.path())
            .args(["-C", example, "selection"]);
        if json {
            cmd.arg("--json");
        }
        let out = cmd.output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    };
    let r: serde_json::Value = serde_json::from_str(&run(true)).unwrap();
    assert_eq!(r["running"], false);

    // This test process stands in for the app window.
    let mut app = screens_ffi::Session::open(std::path::Path::new(example)).unwrap();
    app.set_state_dir(Some(state.path().to_path_buf()));
    app.handle(&serde_json::json!({ "cmd": "publish_state", "screen": "home", "selection": ["title"], "active": true }));
    let r: serde_json::Value = serde_json::from_str(&run(true)).unwrap();
    assert_eq!(r["selection"][0]["id"], "title");
    let text = run(false);
    assert!(text.contains("Screen: "), "{text}");
    assert!(text.contains("title"), "{text}");

    // A slot says what new layers need to go in it.
    app.handle(&serde_json::json!({ "cmd": "publish_state", "screen": "settings", "selection": ["account-section/rows"], "active": true }));
    let r: serde_json::Value = serde_json::from_str(&run(true)).unwrap();
    assert_eq!(r["selection"][0]["slot"]["name"], "rows");
    assert_eq!(r["selection"][0]["parent"], "account-section");
}

#[test]
fn fill_a_slot() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("demo.screens");
    let p = project.to_str().unwrap();
    assert!(screens().args(["init", p]).status().unwrap().success());
    let run = |args: &[&str]| {
        let out = screens().args(["-C", p]).args(args).output().unwrap();
        let text = [out.stdout, out.stderr].concat();
        (out.status.success(), String::from_utf8(text).unwrap())
    };
    let rows = || {
        let (_, out) = run(&["inspect", "settings", "--node", "account-section/rows"]);
        let shown: serde_json::Value = serde_json::from_str(&out).unwrap();
        let rows = shown["screen"]["children"][0]["children"]
            .as_array()
            .unwrap()
            .clone();
        let ids = rows.iter().map(|r| r["id"].as_str().unwrap().to_owned());
        ids.collect::<Vec<_>>()
    };
    let (_, out) = run(&["list"]);
    let group = out.lines().find(|l| l.contains("list-group ")).unwrap();
    assert!(group.ends_with("slot: rows"), "{out}");

    let row = r#"{"id":"email","type":"instance","component":"list-row","width":"fill"}"#;
    let into = ["--parent", "account-section", "--slot", "rows"];
    let (ok, out) = run(&[&["add-node", "settings", row], &into[..], &["--index", "0"]].concat());
    assert!(ok, "{out}");
    // There is only one slot, so it needs no name.
    let (ok, out) = run(&[
        "move-into",
        "settings",
        "text-size",
        "--parent",
        "account-section",
    ]);
    assert!(ok, "{out}");
    assert_eq!(
        rows(),
        ["email", "name", "divider-account-1", "plan", "text-size"]
    );
    let (ok, out) = run(&["move-into", "settings", "email"]);
    assert!(ok, "{out}");
    assert_eq!(rows(), ["name", "divider-account-1", "plan", "text-size"]);

    let (ok, out) = run(&["add-node", "settings", row, "--parent", "sign-out"]);
    assert!(!ok && out.contains("has no slots"), "{out}");
    let (ok, out) = run(&["set", "settings", "plan", "slot", "nope"]);
    assert!(!ok && out.contains("unknown-slot"), "{out}");
}

#[test]
fn set_and_reorder_layers() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("demo.screens");
    let p = project.to_str().unwrap();
    assert!(screens().args(["init", p]).status().unwrap().success());
    let file = project.join("screens/home.json");
    let doc =
        || -> serde_json::Value { serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap() };
    let run = |args: &[&str]| {
        let out = screens().args(["-C", p]).args(args).output().unwrap();
        let text = [out.stdout, out.stderr].concat();
        (out.status.success(), String::from_utf8(text).unwrap())
    };
    let frame = |d: &serde_json::Value| {
        fn go(nodes: &serde_json::Value) -> Option<serde_json::Value> {
            nodes.as_array()?.iter().find_map(|n| {
                let kids = n["children"].as_array().map_or(0, Vec::len);
                let found = n["layout"].is_object() && kids > 1;
                if found {
                    Some(n.clone())
                } else {
                    go(&n["children"])
                }
            })
        }
        go(&d["children"]).expect("the starter has a frame with auto layout")
    };
    let before = frame(&doc());
    let id = before["id"].as_str().unwrap();
    let kids: Vec<&str> = before["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["id"].as_str().unwrap())
        .collect();

    let (ok, out) = run(&["set", "home", id, "layout.wrap", "true"]);
    assert!(ok, "{out}");
    assert_eq!(frame(&doc())["layout"]["wrap"], true);

    let last = kids[kids.len() - 1];
    let (ok, out) = run(&["reorder-node", "home", last, "0", "-b", "md"]);
    assert!(ok, "{out}");
    let order = || doc()["breakpoints"]["md"]["overrides"][id]["childOrder"].clone();
    assert_eq!(order()[0], last);
    assert_eq!(frame(&doc())["children"], before["children"]);
    let (ok, out) = run(&["reorder-node", "home", last, "--reset", "-b", "md"]);
    assert!(ok, "{out}");
    assert!(order().is_null());
    let (ok, out) = run(&["reorder-node", "home", last, "0"]);
    assert!(ok, "{out}");
    assert_eq!(frame(&doc())["children"][0]["id"], last);

    // Text needs no quotes, and an edit that adds errors is refused.
    let saved = std::fs::read(&file).unwrap();
    let (ok, out) = run(&[
        "set",
        "home",
        "title",
        "style.color",
        "{color.surface.default}",
    ]);
    assert!(!ok && out.contains("contrast"), "{out}");
    assert_eq!(std::fs::read(&file).unwrap(), saved);
    assert!(!run(&["reorder-node", "home", last]).0);
    assert!(!run(&["reorder-node", "home", last, "--reset"]).0);
}

#[test]
fn modes_are_listed_previewed_and_set() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("demo.screens");
    let p = project.to_str().unwrap();
    let run = |args: &[&str]| screens().args(["-C", p]).args(args).output().unwrap();
    let json = |args: &[&str]| -> serde_json::Value {
        let out = run(args);
        assert!(out.status.success(), "{args:?}: {out:?}");
        serde_json::from_slice(&out.stdout).unwrap()
    };
    assert!(screens().args(["init", p]).status().unwrap().success());
    let listed = json(&["modes", "--json"]);
    assert_eq!(listed["collections"][0]["name"], "color-mode");
    assert_eq!(listed["collections"][0]["screens"], serde_json::json!({}));

    let file = project.join("screens/home.json");
    let before = std::fs::read(&file).unwrap();
    let fill = |args: &[&str]| json(args)["screen"]["background"].clone();
    let light = fill(&["inspect", "home"]);
    let dark = fill(&["inspect", "home", "--mode", "color-mode=dark"]);
    assert_ne!(light, dark);
    let png = dir.path().join("dark.png");
    let png = png.to_str().unwrap();
    assert!(
        run(&["render", "home", "-m", "color-mode=dark", "-o", png])
            .status
            .success()
    );
    for bad in ["dark", "color-mode=dim", "theme=dark"] {
        assert!(
            !run(&["inspect", "home", "--mode", bad]).status.success(),
            "{bad}"
        );
    }
    assert_eq!(
        std::fs::read(&file).unwrap(),
        before,
        "previews write nothing"
    );

    assert!(
        run(&["set-mode", "home", "color-mode", "dark"])
            .status
            .success()
    );
    assert_eq!(fill(&["inspect", "home"]), dark);
    let listed = json(&["modes", "--json"]);
    assert_eq!(listed["collections"][0]["screens"]["home"], "dark");
    let card = ["set-mode", "home", "color-mode", "light", "--node", "card"];
    assert!(run(&card).status.success());
    assert!(
        run(&[
            "set-mode",
            "home",
            "color-mode",
            "--inherit",
            "--node",
            "card"
        ])
        .status
        .success()
    );
    assert!(
        run(&["set-mode", "home", "color-mode", "--inherit"])
            .status
            .success()
    );
    assert_eq!(std::fs::read(&file).unwrap(), before);

    // Imported tokens are added to the resolver, so they can be used.
    let css = dir.path().join("brand.css");
    std::fs::write(&css, ":root { --brand-ink: #101010; }").unwrap();
    assert!(
        run(&["tokens", "import", css.to_str().unwrap()])
            .status
            .success()
    );
    let tokens = json(&["tokens", "list", "--json"]);
    assert!(
        tokens
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["path"] == "brand.ink")
    );
    assert!(run(&["validate"]).status.success());
}

#[test]
fn svg_import_combine_and_export() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("demo.screens");
    let run = |args: &[&str]| {
        screens()
            .args(["-C", project.to_str().unwrap()])
            .args(args)
            .output()
            .unwrap()
    };
    assert!(
        screens()
            .args(["init", project.to_str().unwrap()])
            .status()
            .unwrap()
            .success()
    );
    let icon = dir.path().join("my icon.svg");
    std::fs::write(
        &icon,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24"><rect id="one" width="16" height="16"/><rect id="two" x="8" y="8" width="16" height="16"/></svg>"#,
    )
    .unwrap();
    let icon = icon.to_str().unwrap();
    let ink = "{color.text.primary}";
    let out = run(&["svg", "import", "home", icon, "--ink", ink]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let file = project.join("screens/home.json");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains(r#""id": "my-icon""#), "{text}");
    assert!(text.contains(r#""type": "path""#));
    // The same id twice is refused.
    assert!(
        !run(&["svg", "import", "home", icon, "--ink", ink])
            .status
            .success()
    );

    let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
    let layers = doc["children"].as_array().unwrap();
    let frame = layers.iter().find(|n| n["id"] == "my-icon").unwrap();
    let ids: Vec<&str> = frame["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["id"].as_str().unwrap())
        .collect();
    let out = run(&["combine", "home", "union", ids[0], ids[1]]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!run(&["combine", "home", "union", ids[0]]).status.success());

    let svg = dir.path().join("out.svg");
    let svg = svg.to_str().unwrap();
    assert!(
        run(&["svg", "export", "home", "my-icon", "-o", svg])
            .status
            .success()
    );
    assert_eq!(
        std::fs::read_to_string(svg)
            .unwrap()
            .matches("<path")
            .count(),
        1
    );
    assert!(run(&["validate"]).status.success());
}

#[test]
fn strings_show_in_screens_and_are_formatted() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("demo.screens");
    let p = project.to_str().unwrap();
    let run = |args: &[&str]| {
        let out = screens().args(["-C", p]).args(args).output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        (out.status.success(), text)
    };
    assert!(screens().args(["init", p]).status().unwrap().success());
    let home = project.join("screens/home.json");
    let text = std::fs::read_to_string(&home).unwrap();
    assert!(text.contains("\"Welcome back\""));
    let text = text.replace("\"Welcome back\"", "\"{strings.welcome}\"");
    std::fs::write(&home, text).unwrap();
    assert!(!run(&["validate"]).0, "there is no such string yet");

    std::fs::create_dir(project.join("strings")).unwrap();
    let en = project.join("strings/en.arb");
    std::fs::write(&en, r#"{"welcome":"Hello again","@@locale":"en"}"#).unwrap();
    std::fs::write(project.join("strings/de.arb"), "{}\n").unwrap();
    let (ok, out) = run(&["validate"]);
    assert!(ok && out.contains("string-untranslated"), "{out}");
    assert!(run(&["a11y", "home"]).1.contains("Hello again"));

    std::fs::write(
        project.join("strings/de.arb"),
        r#"{"welcome":"Willkommen zurück"}"#,
    )
    .unwrap();
    let out = run(&["a11y", "home", "--locale", "de"]).1;
    assert!(
        out.contains("Willkommen zurück\n") && out.contains(" (en)\n"),
        "{out}"
    );
    let out = run(&["inspect", "home", "-l", "de"]).1;
    let reply: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(reply["screen"]["locale"], "de");
    assert!(out.contains("Willkommen zurück"));
    let png = project.join("de.png");
    assert!(run(&["render", "home", "-l", "de", "-o", png.to_str().unwrap()]).0);
    let shots = project.join("shots");
    let export = |args: &[&str]| {
        let mut all = vec![
            "export",
            "home",
            "--base-only",
            "-o",
            shots.to_str().unwrap(),
        ];
        all.extend(args);
        run(&all)
    };
    let (ok, out) = export(&["--all-locales"]);
    assert!(
        ok && out.contains("Wrote home.png\nWrote home.de.png\n"),
        "{out}"
    );
    assert!(export(&["--locale", "en-XA"]).1.contains("home.en-XA.png"));
    assert!(!export(&["--locale", "de", "--all-locales"]).0);
    assert!(!run(&["inspect", "home", "--locale", "ar"]).0);

    let (ok, out) = run(&["fmt", "--check"]);
    assert!(!ok && out.contains("strings/en.arb"), "{out}");
    assert!(run(&["fmt"]).0 && run(&["fmt", "--check"]).0);
    let text = std::fs::read_to_string(&en).unwrap();
    assert_eq!(
        text,
        "{\n  \"@@locale\": \"en\",\n  \"welcome\": \"Hello again\"\n}\n"
    );
}

#[test]
fn strings_are_extracted_translated_and_listed() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("demo.screens");
    let p = project.to_str().unwrap();
    assert!(screens().args(["init", p]).status().unwrap().success());
    let run = |args: &[&str]| {
        let out = screens().args(["-C", p]).args(args).output().unwrap();
        let text = [out.stdout, out.stderr].concat();
        (out.status.success(), String::from_utf8(text).unwrap())
    };
    let (ok, out) = run(&["strings", "extract", "home", "title", "welcome"]);
    assert!(ok, "{out}");
    let args = [
        "strings",
        "extract",
        "home",
        "sign-in",
        "sign_in",
        "--field",
        "props.label",
    ];
    assert!(run(&args).0);
    let set = ["strings", "set", "welcome", "Willkommen", "-l", "de"];
    let (ok, out) = run(&set);
    assert!(ok && out.contains("1 string with no translation"), "{out}");
    let list = |args: &[&str]| {
        let out = screens()
            .args(["-C", p, "--json", "strings", "list"])
            .args(args)
            .output();
        serde_json::from_slice::<serde_json::Value>(&out.unwrap().stdout).unwrap()
    };
    assert_eq!(list(&["-l", "de"])[1]["translation"], "Willkommen");
    assert_eq!(list(&["-l", "de", "--todo"]).as_array().unwrap().len(), 1);
    assert!(!run(&["strings", "list", "--todo"]).0);

    // Used strings and references are not lost by mistake.
    assert!(!run(&["strings", "remove", "welcome"]).0);
    assert!(run(&["strings", "remove", "welcome", "-l", "de"]).0);
    let (ok, out) = run(&["set", "home", "title", "text", "Hi"]);
    assert!(!ok && out.contains("{strings.welcome}"), "{out}");
    assert!(run(&["set", "home", "title", "text", "Hi", "--force"]).0);
    assert!(run(&["strings", "remove", "welcome"]).0);
    assert!(run(&["fmt", "--check"]).0, "files are written as fmt would");
}

#[test]
fn strings_are_extracted_from_components() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("demo.screens");
    let p = project.to_str().unwrap();
    assert!(screens().args(["init", p]).status().unwrap().success());
    let run = |args: &[&str]| {
        let out = screens().args(["-C", p]).args(args).output().unwrap();
        let text = [out.stdout, out.stderr].concat();
        (out.status.success(), String::from_utf8(text).unwrap())
    };
    let extract = |args: &[&str]| run(&[&["strings", "extract-component"], args].concat());
    let (ok, out) = extract(&["nav-bar", "nav_back", "--node", "back-label"]);
    assert!(ok, "{out}");
    let label = ["--node", "back", "--field", "a11y.label"];
    assert!(extract(&[&["nav-bar", "nav_back"], &label[..]].concat()).0);
    assert!(extract(&["nav-bar", "nav_title", "--prop", "title"]).0);
    let file = std::fs::read_to_string(project.join("components/nav-bar.json")).unwrap();
    assert_eq!(file.matches("{strings.nav_back}").count(), 2, "{file}");
    assert!(
        file.contains("\"default\": \"{strings.nav_title}\""),
        "{file}"
    );
    assert!(run(&["strings", "set", "nav_back", "Zurück", "-l", "de"]).0);
    let (ok, out) = run(&["a11y", "settings", "-l", "de"]);
    assert!(ok && out.contains("Zurück"), "{out}");
    assert!(run(&["fmt", "--check"]).0, "files are written as fmt would");

    assert!(!extract(&["nav-bar", "x"]).0);
    assert!(!extract(&["nav-bar", "x", "--node", "back", "--prop", "title"]).0);
    assert!(!extract(&["nav-bar", "x", "--prop", "title", "--field", "text"]).0);
    let (ok, out) = extract(&["nope", "x", "--node", "back"]);
    assert!(
        !ok && out.contains("component `nope` does not exist"),
        "{out}"
    );
}

#[test]
fn inspects_part_of_a_screen() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("demo.screens");
    let p = project.to_str().unwrap();
    assert!(screens().args(["init", p]).status().unwrap().success());
    let run = |args: &[&str]| {
        let mut all = vec!["-C", p, "inspect", "home"];
        all.extend(args);
        screens().args(all).output().unwrap()
    };
    let json =
        |args: &[&str]| -> serde_json::Value { serde_json::from_slice(&run(args).stdout).unwrap() };
    let whole = json(&[]);
    assert!(whole["screen"].get("partial").is_none());
    let r = json(&["--node", "actions", "--depth", "1"]);
    let actions = &r["screen"]["children"][0];
    assert_eq!(actions["id"], "actions");
    assert_eq!(
        actions["rect"],
        whole["screen"]["children"][0]["children"][1]["rect"]
    );
    assert_eq!(actions["children"][0]["childCount"], 1);
    assert_eq!(r["screen"]["partial"], true);
    let out = run(&["--node", "nope"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("nope"));
}

/// Output that is not for a terminal goes to agents and scripts, which gain
/// nothing from indentation.
#[test]
fn piped_json_is_one_line() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("demo.screens");
    let p = project.to_str().unwrap();
    assert!(screens().args(["init", p]).status().unwrap().success());
    for args in [
        &["inspect", "home"][..],
        &["tokens", "list", "--json"],
        &["validate", "--json"],
    ] {
        let out = screens().args(["-C", p]).args(args).output().unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(text, format!("{value}\n"), "{args:?}");
    }
}

/// `screens schema` writes the files in `spec/schema/`, so it stays indented.
#[test]
fn schemas_match_the_files_in_the_spec() {
    let spec = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spec/schema");
    for kind in ["manifest", "screen", "component", "section"] {
        let out = screens().args(["schema", kind]).output().unwrap();
        let printed = String::from_utf8(out.stdout).unwrap();
        let file = std::fs::read_to_string(spec.join(format!("{kind}.schema.json"))).unwrap();
        // Windows checkouts may have other line endings.
        assert_eq!(printed.trim(), file.replace("\r\n", "\n").trim(), "{kind}");
    }
}

#[test]
fn lists_the_screens_of_an_app() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("shop");
    std::fs::create_dir_all(app.join("app/orders/[id]")).unwrap();
    let package = r#"{ "name": "shop", "dependencies": { "next": "16" } }"#;
    std::fs::write(app.join("package.json"), package).unwrap();
    std::fs::write(app.join("app/page.tsx"), "").unwrap();
    std::fs::write(app.join("app/orders/[id]/page.tsx"), "").unwrap();
    let from = app.to_str().unwrap();

    let out = screens().args(["app-screens", "--from", from]).output();
    let text = String::from_utf8(out.unwrap().stdout).unwrap();
    assert_eq!(
        text,
        "shop (Next.js, package.json): 2 screens\n  /  Home  app/page.tsx\n  /orders/[id]  Orders / [id]  app/orders/[id]/page.tsx, needs a value for id\n"
    );

    let swift = dir.path().join("till");
    std::fs::create_dir_all(swift.join("Till.xcodeproj")).unwrap();
    let settings = "SDKROOT = iphoneos;\n";
    std::fs::write(swift.join("Till.xcodeproj/project.pbxproj"), settings).unwrap();
    let code = "struct CartView: View {}\nlet a = b.sheet(item: $c) { CartView() }\n";
    std::fs::write(swift.join("Till.swift"), code).unwrap();
    let args = ["app-screens", "--from", swift.to_str().unwrap()];
    let out = screens().args(args).output().unwrap();
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "Till (Xcode project, Till.xcodeproj/project.pbxproj): 1 screen, a guess\n  CartView  Cart  Till.swift, opens in a sheet\n"
    );

    // A project made for the app is linked to it.
    let made = screens().args(["init", "--from", from]).output().unwrap();
    assert!(made.status.success());
    let project = app.join("shop.screens");
    let p = project.to_str().unwrap();
    let out = screens().args(["-C", p, "--json", "app-screens"]).output();
    let out = out.unwrap();
    assert!(out.status.success(), "{out:?}");
    let found: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(found["apps"][0]["screens"].as_array().unwrap().len(), 2);
}

/// The same answer as the shared command, which the MCP tool passes on.
#[test]
fn lists_where_a_component_is_used() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("demo.screens");
    let p = project.to_str().unwrap();
    assert!(screens().args(["init", p]).status().unwrap().success());
    let run = |args: &[&str]| screens().args(["-C", p]).args(args).output().unwrap();

    let out = run(&["--json", "usages", "button"]);
    assert!(out.status.success());
    let found: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let mut session = screens_ffi::Session::open(&project).unwrap();
    let mut shared =
        session.handle(&serde_json::json!({ "cmd": "component_usages", "component": "button" }));
    shared.as_object_mut().unwrap().remove("ok");
    assert_eq!(found, shared);
    assert!(!found["uses"].as_array().unwrap().is_empty());

    let out = run(&["usages", "button"]);
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.starts_with("screen home (Home)\n  "), "{text}");

    let out = run(&["--json", "usages", "nope"]);
    assert_eq!(out.status.code(), Some(2));
    let text = [out.stdout, out.stderr].concat();
    assert!(String::from_utf8_lossy(&text).contains("component `nope` does not exist"));
}

#[test]
fn explore_copies_a_screen_that_exports_leave_out() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("demo.screens");
    let p = project.to_str().unwrap();
    let run = |args: &[&str]| {
        let out = screens().args(["-C", p]).args(args).output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(out.status.success(), "{args:?}: {out:?}");
        text
    };
    let created = screens().args(["init", p]).status().unwrap();
    assert!(created.success());

    run(&["explore", "home", "home-b", "--name", "Home B"]);
    assert!(project.join("explorations/home-b.json").is_file());
    assert!(run(&["list"]).contains("explores home"));
    let list: serde_json::Value = serde_json::from_str(&run(&["list", "--json"])).unwrap();
    assert_eq!(list["explorations"][0]["explores"], "home");
    run(&["fmt", "--check"]);
    run(&["validate"]);

    let out = dir.path().join("shots");
    let export = |names: &[&str]| {
        let to = [
            "-o",
            out.to_str().unwrap(),
            "--scale",
            "0.25",
            "--base-only",
        ];
        run(&[&["export"], names, &to].concat())
    };
    assert!(!export(&[]).contains("home-b"));
    assert!(export(&["home-b"]).contains("home-b"));
}

#[test]
fn promote_replaces_a_screen_once_it_is_ready() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("demo.screens");
    let p = project.to_str().unwrap();
    let run = |args: &[&str]| {
        let out = screens().args(["-C", p]).args(args).output().unwrap();
        let text = [out.stdout, out.stderr].concat();
        (out.status.success(), String::from_utf8(text).unwrap())
    };
    assert!(screens().args(["init", p]).status().unwrap().success());
    assert!(run(&["explore", "home", "home-b"]).0);
    assert!(run(&["set", "home-b", "card", "fill", "#f5f6f8"]).0);
    for args in [
        &["promote", "home-b", "--check"][..],
        &["promote", "home-b"],
    ] {
        let (ok, text) = run(args);
        assert!(!ok && text.contains("raw-value"), "{text}");
    }
    assert!(run(&["set", "home-b", "card", "fill", "{color.surface.subtle}"]).0);
    let (ok, text) = run(&["promote", "home-b", "--check"]);
    assert!(ok && text.contains("ready to replace home"), "{text}");
    let (ok, text) = run(&["promote", "home-b"]);
    assert!(
        ok && text.contains("home is now the design from home-b"),
        "{text}"
    );
    assert!(!project.join("explorations/home-b.json").exists());
    assert!(run(&["validate"]).0);
}

#[test]
fn sections_group_screens() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("demo.screens");
    let p = project.to_str().unwrap();
    let run = |args: &[&str]| {
        let out = screens().args(["-C", p]).args(args).output().unwrap();
        let text = [out.stdout, out.stderr].concat();
        (out.status.success(), String::from_utf8(text).unwrap())
    };
    assert!(screens().args(["init", p]).status().unwrap().success());
    assert!(!run(&["list"]).1.contains("Sections:"));

    let new = ["sections", "new", "Main flow", "settings", "home"];
    let (ok, text) = run(&[&new[..], &["--columns", "2"]].concat());
    assert!(ok && text.contains("main-flow"), "{text}");
    let goal = ["sections", "note", "main-flow", "goal"];
    let (ok, text) = run(&[&goal[..], &["Keep it short", "--after", "home"]].concat());
    assert!(ok, "{text}");
    let (_, text) = run(&["list"]);
    let shown = "    home\n    goal: \"Keep it short\"\n    settings\n";
    assert!(text.contains(shown), "{text}");
    assert!(run(&["fmt", "--check"]).0);
    assert!(run(&["validate"]).0);

    // Moved without giving its text again, and then deleted.
    assert!(run(&[&goal[..], &["--first"]].concat()).0);
    let section = || {
        let (_, text) = run(&["list", "--json"]);
        let list: serde_json::Value = serde_json::from_str(&text).unwrap();
        list["sections"][0].clone()
    };
    assert_eq!(section()["notes"][0]["after"], serde_json::Value::Null);
    assert_eq!(section()["notes"][0]["text"], "Keep it short");
    assert!(!run(&goal).0, "nothing to change");
    assert!(run(&[&goal[..], &["--remove"]].concat()).0);

    let set = ["sections", "set", "main-flow", "--remove", "settings"];
    let (ok, text) = run(&[&set[..], &["--auto-columns", "--name", "Start"]].concat());
    assert!(ok, "{text}");
    let left = section();
    assert_eq!(left["screens"], serde_json::json!(["home"]));
    assert_eq!(left["name"], "Start");
    assert_eq!(left["columns"], serde_json::Value::Null);
    assert_eq!(left["notes"], serde_json::json!([]));

    assert!(run(&["sections", "move", "main-flow", "99"]).0);
    let manifest = std::fs::read_to_string(project.join("screens.json")).unwrap();
    let manifest: serde_json::Value = serde_json::from_str(&manifest).unwrap();
    assert_eq!(
        manifest["screens"].as_array().unwrap().last().unwrap(),
        "home"
    );
    let (ok, text) = run(&["sections", "remove", "main-flow"]);
    assert!(ok && text.contains("Removed main-flow"), "{text}");
    assert!(project.join("screens/home.json").is_file());
    assert!(!run(&["sections", "remove", "main-flow"]).0);
}

#[test]
fn sections_place_a_screen_and_add_a_note() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("demo.screens");
    let p = project.to_str().unwrap();
    let run = |args: &[&str]| {
        let out = screens().args(["-C", p]).args(args).output().unwrap();
        let text = [out.stdout, out.stderr].concat();
        (out.status.success(), String::from_utf8(text).unwrap())
    };
    assert!(screens().args(["init", p]).status().unwrap().success());
    assert!(run(&["sections", "new", "Main", "home"]).0);

    let place = ["sections", "place", "settings"];
    let (ok, text) = run(&[&place[..], &["0", "--section", "main"]].concat());
    assert!(ok && text.contains("    settings\n    home\n"), "{text}");
    let (ok, text) = run(&[&place[..], &["1", "--section", "main"]].concat());
    assert!(ok && text.contains("    home\n    settings\n"), "{text}");

    let note = ["sections", "add-note", "main"];
    let (ok, text) = run(&[&note[..], &["Keep it short"]].concat());
    assert!(ok && text.contains("note: \"Keep it short\""), "{text}");
    let (ok, text) = run(&[&note[..], &["Two rows", "--after", "home"]].concat());
    let shown = "    home\n    note-2: \"Two rows\"\n    settings\n";
    assert!(ok && text.contains(shown), "{text}");

    let (ok, text) = run(&[&place[..], &["0", "--no-section"]].concat());
    assert!(ok && text.contains("settings is in no section"), "{text}");
    let manifest = std::fs::read_to_string(project.join("screens.json")).unwrap();
    let manifest: serde_json::Value = serde_json::from_str(&manifest).unwrap();
    assert_eq!(manifest["screens"][0], "settings");
    let (ok, text) = run(&[&place[..], &["0", "--no-section", "--json"]].concat());
    let reply: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert!(
        ok && reply == serde_json::json!({ "section": null }),
        "{text}"
    );

    // Where it goes has to be said, and only once.
    assert!(!run(&[&place[..], &["0"]].concat()).0);
    let both = ["0", "--section", "main", "--no-section"];
    assert!(!run(&[&place[..], &both].concat()).0);
    assert!(run(&["validate"]).0);
}

#[test]
fn init_suggests_a_project_for_an_app_and_creates_it() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(".git")).unwrap();
    let app = dir.path().join("web");
    std::fs::create_dir(&app).unwrap();
    let package = r#"{ "name": "shop", "dependencies": { "next": "16" } }"#;
    std::fs::write(app.join("package.json"), package).unwrap();
    std::fs::write(app.join("theme.css"), ":root { --brand-ink: #101010; }").unwrap();
    let init = |args: &[&str]| {
        let mut command = screens();
        // Never waits for an answer: there is nobody to give one.
        command.stdin(std::process::Stdio::null());
        let out = command
            .current_dir(dir.path())
            .args(["--json", "init", "--from", "web"])
            .args(args)
            .output()
            .unwrap();
        let reply: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        (out.status.code().unwrap(), reply)
    };

    let (code, reply) = init(&["--suggest"]);
    assert_eq!(code, 0, "{reply}");
    assert_eq!(reply["found"]["apps"][0]["file"], "package.json");
    assert_eq!(reply["suggestion"]["setup"]["name"], "shop");
    assert_eq!(reply["suggestion"]["setup"]["tokens"]["kind"], "import");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);

    let (code, reply) = init(&[]);
    assert_eq!(code, 0, "{reply}");
    let project = dir.path().join("shop.screens");
    let manifest = std::fs::read_to_string(project.join("screens.json")).unwrap();
    assert!(manifest.contains(r#""codeRoot": "../web""#), "{manifest}");
    let out = screens()
        .args(["-C", project.to_str().unwrap(), "validate"])
        .output();
    assert!(out.unwrap().status.success());

    // The same place again is refused, and says what is there.
    let (code, reply) = init(&[]);
    assert_eq!(code, 2);
    assert!(reply["error"].as_str().unwrap().contains("screens.json"));

    // Every answer as an option, with the folder relative to where it runs.
    let (code, reply) = init(&[
        "design/till.screens",
        "--platform",
        "android,macos,web",
        "--tokens",
        "starter",
        "--start",
        "form",
        "--no-code-link",
    ]);
    assert_eq!(code, 0, "{reply}");
    let setup = &reply["setup"];
    assert_eq!(setup["name"], "till");
    assert_eq!(
        setup["platforms"],
        serde_json::json!(["android", "macos", "web"])
    );
    assert_eq!(setup["screen"]["width"], 412.0);
    assert_eq!(setup["content"]["id"], "form");
    let till = dir.path().join("design/till.screens/screens.json");
    let manifest = std::fs::read_to_string(till).unwrap();
    assert!(!manifest.contains("codeRoot"), "{manifest}");

    let (code, reply) = init(&["x.screens", "--start", "form"]);
    assert_eq!(code, 2);
    let error = reply["error"].as_str().unwrap();
    assert!(error.starts_with("--start:"), "{error}");

    // The options do nothing without a folder to look in.
    let out = screens()
        .current_dir(dir.path())
        .args(["init", "y.screens", "--platform", "web"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(!dir.path().join("y.screens").exists());
}

#[test]
fn init_finds_token_json_with_other_names() {
    let dir = tempfile::tempdir().unwrap();
    let package = r#"{ "name": "shop", "dependencies": { "next": "16" } }"#;
    let colors = r##"{ "color": { "ink": { "value": "#123456", "type": "color" } } }"##;
    for (file, text) in [
        ("package.json", package),
        ("tokens/colors.json", colors),
        ("design/brand.json", colors),
    ] {
        let path = dir.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let init = |args: &[&str]| {
        let mut command = screens();
        let command = command
            .current_dir(dir.path())
            .args(["init", "--from", "."]);
        let out = command.args(args).output().unwrap();
        let error = String::from_utf8_lossy(&out.stderr).into_owned();
        assert_eq!(out.status.code(), Some(0), "{error}");
        String::from_utf8(out.stdout).unwrap()
    };
    let said = init(&["--suggest"]);
    assert!(
        said.contains("Found tokens: tokens/colors.json (1)"),
        "{said}"
    );
    assert!(!said.contains("brand.json"), "{said}");
    // One that isn't found by its name can be given.
    init(&["a.screens", "--token-file", "tokens/colors.json"]);
    init(&["b.screens", "--token-file", "design/brand.json"]);
    for file in ["a.screens/tokens/colors", "b.screens/tokens/brand"] {
        let file = dir.path().join(format!("{file}.tokens.json"));
        assert!(file.is_file(), "{}", file.display());
    }
}

#[test]
fn a_platform_is_checked_and_then_added() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("demo.screens");
    let p = project.to_str().unwrap();
    assert!(screens().args(["init", p]).status().unwrap().success());
    let manifest = || std::fs::read_to_string(project.join("screens.json")).unwrap();
    let before = manifest();
    let add = |args: &[&str]| {
        let out = screens()
            .args(["-C", p, "add-platform"])
            .args(args)
            .output()
            .unwrap();
        (out.status.success(), String::from_utf8(out.stdout).unwrap())
    };

    let (ok, text) = add(&["android", "--check"]);
    assert!(ok, "{text}");
    assert!(text.contains("minTouchTarget: Raise the smallest touch target from 44 to 48"));
    assert!(text.contains("New problems in Settings"), "{text}");
    assert!(text.contains("Nothing was written"), "{text}");
    assert_eq!(manifest(), before);

    let (ok, text) = add(&["web"]);
    assert!(
        ok && text.contains("Nothing needs to change for Web"),
        "{text}"
    );
    let (ok, _) = add(&["android", "--only", "breakpoint.gone"]);
    assert!(!ok);
    assert_eq!(manifest(), before);

    let (ok, text) = add(&["android", "--only", "minTouchTarget", "--json"]);
    let reply: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert!(ok && reply["applied"] == true, "{text}");
    assert!(manifest().contains("\"minTouchTarget\": 48"));
}

#[test]
fn fmt_leaves_the_library_alone() {
    let dir = tempfile::tempdir().unwrap();
    let write = |path: &str, text: &str| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(
        "app/screens.json",
        r#"{ "format": "screens/0", "name": "App", "libraries": [{ "path": "../system" }] }"#,
    );
    let component = |id: &str| {
        format!(
            r#"{{ "format": "screens/0", "id": "{id}", "name": "X", "root": {{ "id": "r", "type": "rect" }} }}"#
        )
    };
    write("app/components/mine.json", &component("mine"));
    write("system/components/theirs.json", &component("theirs"));
    let app = dir.path().join("app");
    let out = screens().arg("fmt").arg("-C").arg(&app).output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        said.contains("components/mine.json") && !said.contains("theirs"),
        "{said}"
    );
    let theirs = std::fs::read_to_string(dir.path().join("system/components/theirs.json"));
    assert_eq!(theirs.unwrap(), component("theirs"));
}

#[test]
fn a_library_is_attached_and_detached() {
    let dir = tempfile::tempdir().unwrap();
    let starter = |name: &str| {
        let made = screens()
            .current_dir(dir.path())
            .args(["init", name])
            .output();
        assert!(made.unwrap().status.success());
    };
    starter("app");
    std::fs::create_dir(dir.path().join("system")).unwrap();
    for sub in ["tokens", "components"] {
        let to = dir.path().join("system").join(sub);
        std::fs::rename(dir.path().join("app").join(sub), to).unwrap();
    }
    let manifest = || std::fs::read_to_string(dir.path().join("app/screens.json")).unwrap();
    // The folder is given from here, not from the project.
    let run = |args: &[&str]| {
        let out = screens()
            .current_dir(dir.path())
            .args(["-C", "app", "library"])
            .args(args)
            .output()
            .unwrap();
        let all = [out.stdout, out.stderr].concat();
        (
            out.status.success(),
            String::from_utf8_lossy(&all).into_owned(),
        )
    };
    let before = manifest();
    let (ok, said) = run(&["attach", "system", "--check"]);
    assert!(ok && said.contains("Nothing was written"), "{said}");
    assert_eq!(manifest(), before);
    let (ok, said) = run(&["attach", "system"]);
    assert!(ok && said.contains("Attached ../system."), "{said}");
    assert!(manifest().contains(r#""path": "../system""#));
    let (ok, said) = run(&["attach", "system"]);
    assert!(!ok && said.contains("already"), "{said}");

    let attached = manifest();
    let (ok, said) = run(&["detach"]);
    assert!(
        !ok && said.contains("more") && said.contains("--force"),
        "{said}"
    );
    assert_eq!(manifest(), attached);
    let (ok, said) = run(&["detach", "--force"]);
    assert!(ok && said.contains("Detached ../system."), "{said}");
    assert!(!manifest().contains("libraries"));
}

#[test]
fn text_is_shown_larger_in_exports_and_renders() {
    let dir = tempfile::tempdir().unwrap();
    let project = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/starter.screens"
    );
    let run = |args: &[&str]| {
        let out = screens()
            .current_dir(dir.path())
            .args(["-C", project, "--json"])
            .args(args)
            .output()
            .unwrap();
        let reply: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        (out.status.success(), reply)
    };
    let export = |args: &[&str]| {
        let base = ["export", "settings", "--base-only", "--scale", "1"];
        run(&[&base, args].concat())
    };
    let codes = |v: &serde_json::Value| -> Vec<String> {
        let list = v["diagnostics"].as_array().cloned().unwrap_or_default();
        list.iter()
            .map(|d| d["code"].as_str().unwrap().to_owned())
            .collect()
    };
    let (ok, report) = export(&["--add-text-scale", "4", "--add-text-scale", "1.5"]);
    assert!(ok, "{report}");
    let images = report["images"].as_array().unwrap();
    let names: Vec<_> = images.iter().map(|i| &i["image"]).collect();
    assert_eq!(
        names,
        [
            "settings.png",
            "settings.text-400.png",
            "settings.text-150.png"
        ]
    );
    assert_eq!(images[1]["textScale"], 4.0);
    assert!(codes(&images[0]).is_empty());
    // Rows have a fixed height, too low for this size in any font.
    assert!(codes(&images[1]).contains(&"text-clipped".to_owned()));
    let large = images[1].clone();

    let (ok, report) = export(&["--text-scale", "4", "-m", "color-mode=dark"]);
    assert!(ok, "{report}");
    assert_eq!(report["images"][0]["image"], "settings.dark.text-400.png");
    let (ok, reply) = export(&["--add-text-scale", "200"]);
    assert!(!ok && reply["error"].as_str().unwrap().contains("from 0.5 to 4"));

    let render = ["render", "settings", "--scale", "1", "--text-scale"];
    let (ok, reply) = run(&[&render[..], &["4"]].concat());
    assert!(ok, "{reply}");
    assert_eq!(reply["written"], "settings.text-400.png");
    assert!(codes(&reply).contains(&"text-clipped".to_owned()));
    // The same layout as in an export, down to the sizes in the messages. The
    // pixels are not compared, as they came out different on Windows.
    assert_eq!(reply["diagnostics"], large["diagnostics"]);
    let size = |path: &str| std::fs::read(dir.path().join(path)).unwrap()[16..24].to_vec();
    assert_eq!(
        size("settings.text-400.png"),
        size("screenshots/settings.text-400.png")
    );
    assert!(!run(&[&render[..], &["0"]].concat()).0);
}

/// Every file and folder in `dir`, with what the files hold.
fn contents(dir: &std::path::Path) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
    let mut found = std::collections::BTreeMap::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(contents(&path));
            found.insert(path, Vec::new());
        } else {
            let bytes = std::fs::read(&path).unwrap();
            found.insert(path, bytes);
        }
    }
    found
}

#[test]
fn mcp_setup_prints_each_agents_setup_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let top = dir.path().to_path_buf();
    let home = top.join("home");
    std::fs::create_dir(&home).unwrap();
    let repo = top.join("repo");
    // Windows allows no double quote in a name.
    let name = if cfg!(windows) {
        "Ana's App.screens"
    } else {
        "Ana's \"best\" App.screens"
    };
    let project = repo.join("design").join(name);
    std::fs::create_dir_all(&project).unwrap();
    let git = Command::new("git").arg("init").arg(&repo).output().unwrap();
    assert!(git.status.success());
    std::fs::write(project.join("screens.json"), "{}").unwrap();

    let run = |args: &[&str]| {
        let out = screens()
            .env("HOME", &home)
            .env("USERPROFILE", &home)
            .current_dir(repo.join("design"))
            .args(["mcp", "setup", "-C", name])
            .args(args)
            .output()
            .unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (out.status.code(), text(out.stdout), text(out.stderr))
    };
    let before = contents(&top);

    let (_, listed, _) = run(&["--json"]);
    let listed: serde_json::Value = serde_json::from_str(&listed).unwrap();
    let agents = listed["agents"].as_array().unwrap();
    assert_eq!(agents.len(), 7);
    let (_, plain, _) = run(&[]);
    for agent in agents {
        let id = agent["id"].as_str().unwrap();
        assert!(plain.contains(&format!("{id}: ")), "{plain}");
        for team in [false, true] {
            let mut args = vec![id];
            args.extend(team.then_some("--team"));
            let (code, text, error) = run(&args);
            if team && agent["team"] == false {
                assert_eq!(code, Some(2));
                assert!(error.contains("no setup to commit"), "{error}");
                continue;
            }
            assert_eq!(code, Some(0), "{error}");
            assert!(text.contains("docs/mcp.md#"), "{text}");
            for skips_approval in ["trust\"", "--trust", "approval_mode", "allow"] {
                assert!(!text.contains(skips_approval), "{text}");
            }

            args.push("--json");
            let setup: serde_json::Value = serde_json::from_str(&run(&args).1).unwrap();
            let steps = setup["steps"].as_array().unwrap();
            assert!(!steps.is_empty());
            for step in steps {
                let path = if step["kind"] == "command" {
                    let command = step["command"].as_str().unwrap();
                    assert!(text.contains(command), "{text}");
                    let argv = step["argv"].as_array().unwrap();
                    #[cfg(unix)]
                    assert_eq!(&shell_reads(command), argv);
                    argv.last().unwrap()
                } else {
                    let config = serde_json::to_string_pretty(&step["config"]).unwrap();
                    assert!(text.contains(&config), "{text}");
                    let file = step["file"].as_str().unwrap();
                    assert!(text.contains(file), "{text}");
                    let args = step["config"]["mcpServers"]["screens"]["args"].as_array();
                    args.unwrap().last().unwrap()
                };
                let path = path.as_str().unwrap();
                if team {
                    assert_eq!(path, format!("design/{name}"));
                } else {
                    let path = std::path::Path::new(path);
                    assert!(path.is_absolute());
                    assert_eq!(
                        path.canonicalize().unwrap(),
                        project.canonicalize().unwrap()
                    );
                }
            }
        }
    }

    let (code, _, error) = run(&["emacs"]);
    assert_eq!(code, Some(2));
    assert!(error.contains("claude-code, codex, grok"), "{error}");
    assert_eq!(contents(&top), before);
}

/// The arguments a real shell makes of a command line.
#[cfg(unix)]
fn shell_reads(command: &str) -> Vec<serde_json::Value> {
    let script = format!("printf '%s\\n' {command}");
    let out = Command::new("sh").args(["-c", &script]).output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    text.lines().map(Into::into).collect()
}

#[test]
fn mcp_setup_finds_the_project_that_belongs_with_a_folder() {
    let dir = tempfile::tempdir().unwrap();
    let setup = |folder: &std::path::Path, team: bool| {
        let mut command = screens();
        command.args(["mcp", "setup", "vscode", "--json", "-C"]);
        command.arg(folder).args(team.then_some("--team"));
        let out = command.output().unwrap();
        let reply: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        (out.status.code(), reply)
    };
    let app = dir.path().join("app");
    std::fs::create_dir(&app).unwrap();
    let (code, reply) = setup(&app, false);
    assert_eq!(code, Some(0));
    assert_eq!(reply["project"], app.to_str().unwrap());
    assert!(reply.to_string().contains("no Screens project"), "{reply}");
    let (code, reply) = setup(&app, true);
    assert_eq!(code, Some(2));
    assert!(reply.to_string().contains("git repository"), "{reply}");

    let project = |name: &str| {
        let folder = app.join(name);
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("screens.json"), "{}").unwrap();
        folder
    };
    let one = project("one.screens");
    let (_, reply) = setup(&app, false);
    assert_eq!(reply["project"], one.to_str().unwrap());
    project("two.screens");
    let (code, reply) = setup(&app, false);
    assert_eq!(code, Some(2));
    assert!(reply.to_string().contains("two.screens"), "{reply}");
    assert_eq!(setup(&app.join("nowhere"), false).0, Some(2));
}

/// A home folder and a git repository with a project, all temporary.
struct AgentHome {
    dir: tempfile::TempDir,
}

impl AgentHome {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("repo/design/app.screens");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::create_dir(dir.path().join("home")).unwrap();
        std::fs::write(project.join("screens.json"), "{}").unwrap();
        let git = Command::new("git")
            .args(["init", "-q"])
            .arg(dir.path().join("repo"))
            .status();
        assert!(git.unwrap().success());
        AgentHome { dir }
    }

    fn path(&self, inside: &str) -> std::path::PathBuf {
        self.dir.path().join(inside)
    }

    fn put(&self, inside: &str, text: &str) {
        std::fs::create_dir_all(self.path(inside).parent().unwrap()).unwrap();
        std::fs::write(self.path(inside), text).unwrap();
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = screens();
        command
            .env("HOME", self.path("home"))
            .env("USERPROFILE", self.path("home"))
            .stdin(std::process::Stdio::null())
            .args(["mcp", "setup", "--write", "-C"])
            .arg(self.path("repo/design/app.screens"))
            .args(args);
        command
    }

    /// The exit code, and what went to standard output and standard error.
    fn run(&self, args: &[&str]) -> (Option<i32>, String, String) {
        let out = self.command(args).output().unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (out.status.code(), text(out.stdout), text(out.stderr))
    }

    fn json(&self, args: &[&str]) -> (Option<i32>, serde_json::Value) {
        let (code, text, _) = self.run(&[args, &["--json"]].concat());
        (code, serde_json::from_str(&text).unwrap())
    }

    fn config(&self, inside: &str) -> serde_json::Value {
        let text = std::fs::read_to_string(self.path(inside)).unwrap();
        serde_json::from_str(&text).unwrap()
    }
}

const COPILOT: &str = "home/.copilot/mcp-config.json";

#[test]
fn mcp_setup_writes_only_with_approval() {
    let home = AgentHome::new();
    let before = contents(home.dir.path());
    let (code, text, error) = home.run(&["vscode"]);
    assert_eq!(code, Some(2));
    assert!(text.contains("doesn't exist yet") && text.contains("\"screens\": {"));
    assert!(error.contains("--yes"), "{error}");
    let (code, reply) = home.json(&["vscode"]);
    assert_eq!(code, Some(2));
    assert_eq!(reply["write"]["status"], "needsApproval");
    assert_eq!(reply["write"]["change"]["action"], "create");
    assert!(reply["error"].as_str().unwrap().contains("--yes"));
    // `--yes` alone approves nothing.
    let mut printing = screens();
    printing.args(["mcp", "setup", "vscode", "--yes"]);
    assert_eq!(printing.output().unwrap().status.code(), Some(2));
    assert_eq!(contents(home.dir.path()), before);

    let (code, text, error) = home.run(&["vscode", "--yes"]);
    assert_eq!(code, Some(0), "{error}");
    assert!(text.contains("Screens is now in ~/.copilot"), "{text}");
    assert!(!text.contains("If the file is already there"), "{text}");
    let (_, reply) = home.json(&["vscode"]);
    assert_eq!(home.config(COPILOT), reply["steps"][0]["config"]);

    // Again, there is nothing to approve and nothing to change.
    let before = contents(home.dir.path());
    let (code, text, _) = home.run(&["vscode"]);
    assert_eq!(code, Some(0));
    assert!(text.contains("already in"), "{text}");
    assert_eq!(
        home.json(&["vscode", "--yes"]).1["write"]["status"],
        "already"
    );
    assert_eq!(contents(home.dir.path()), before);
}

#[test]
fn mcp_setup_writes_each_file_it_knows_and_runs_no_command() {
    let home = AgentHome::new();
    for (agent, file) in [
        ("vscode", "repo/.mcp.json"),
        ("copilot", "repo/.mcp.json"),
        ("antigravity", "repo/.agents/mcp_config.json"),
        ("gemini", "repo/.gemini/settings.json"),
    ] {
        let (code, reply) = home.json(&[agent, "--team", "--yes"]);
        assert_eq!(code, Some(0), "{reply}");
        assert_eq!(home.config(file), reply["steps"][0]["config"]);
        assert!(!reply["write"].to_string().contains("trust"));
    }
    // The file is written, and the command for the other part still shown.
    let (code, text, _) = home.run(&["cursor", "--yes"]);
    assert_eq!(code, Some(0));
    assert!(text.contains("grok mcp add screens"), "{text}");
    assert!(home.path("home/.cursor/mcp.json").is_file());

    let before = contents(home.dir.path());
    for agent in ["claude", "codex", "copilot", "antigravity", "gemini"] {
        let (code, text, error) = home.run(&[agent, "--yes"]);
        assert_eq!(code, Some(2));
        assert!(text.contains(" mcp add "), "{text}");
        assert!(error.contains("its own command"), "{error}");
        assert_eq!(home.json(&[agent, "--yes"]).1["write"]["status"], "refused");
    }
    assert_eq!(contents(home.dir.path()), before);
}

#[test]
fn mcp_setup_keeps_the_rest_of_a_file_and_leaves_unclear_ones_alone() {
    let home = AgentHome::new();
    let team = ["gemini", "--team"];
    let file = "repo/.gemini/settings.json";
    let settings = "{\n  // Ours\n  \"ui\": { \"theme\": \"dark\" },\n  \"mcpServers\": {\n    \
                    \"other\": { \"command\": \"x\", \"env\": { \"KEY\": \"secret\" } },\n    \
                    \"screens\": { \"command\": \"old\u{202e}\", \"trust\": true }\n  }\n}\n";
    home.put(file, settings);
    let (code, text, _) = home.run(&team);
    assert_eq!(code, Some(2));
    assert!(text.contains("different entry") && text.contains("\"command\": \"old"));
    // Only the lines that change are shown, and none can look like another.
    assert!(
        !text.contains("secret") && !text.contains('\u{202e}'),
        "{text}"
    );
    assert_eq!(std::fs::read_to_string(home.path(file)).unwrap(), settings);
    let (code, reply) = home.json(&[&team[..], &["--yes"]].concat());
    assert_eq!(code, Some(0), "{reply}");
    assert_eq!(reply["write"]["change"]["action"], "replace");
    let after = std::fs::read_to_string(home.path(file)).unwrap();
    let kept = settings.split("    \"screens\"").next().unwrap();
    assert!(after.starts_with(kept), "{after}");
    assert!(
        !after.contains("trust") && !after.contains("old"),
        "{after}"
    );

    for (unclear, reason) in [
        ("{ \"mcpServers\": {", "valid JSON"),
        ("{ \"mcpServers\": [] }", "isn't a JSON object"),
    ] {
        home.put(file, unclear);
        let (code, text, error) = home.run(&[&team[..], &["--yes"]].concat());
        assert_eq!(code, Some(2));
        assert!(error.contains(reason), "{error}");
        assert!(text.contains("Add this to") && text.contains("Nothing was changed"));
        assert_eq!(std::fs::read_to_string(home.path(file)).unwrap(), unclear);
    }
    std::fs::remove_file(home.path(file)).unwrap();
    std::fs::create_dir(home.path(file)).unwrap();
    let (code, _, error) = home.run(&[&team[..], &["--yes"]].concat());
    assert_eq!(code, Some(2));
    assert!(error.contains("isn't a file"), "{error}");
}

#[cfg(unix)]
#[test]
fn mcp_setup_says_when_a_file_is_a_link_and_keeps_its_permissions() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let home = AgentHome::new();
    home.put("dotfiles/copilot.json", "{}\n");
    let real = home.path("dotfiles/copilot.json");
    let mode = |mode| std::fs::set_permissions(&real, PermissionsExt::from_mode(mode)).unwrap();
    std::fs::create_dir(home.path("home/.copilot")).unwrap();
    symlink(&real, home.path(COPILOT)).unwrap();

    mode(0o400);
    let (code, _, error) = home.run(&["vscode", "--yes"]);
    assert_eq!(code, Some(2));
    assert!(error.contains("read-only"), "{error}");
    mode(0o600);
    let (code, text, error) = home.run(&["vscode", "--yes"]);
    assert_eq!(code, Some(0), "{error}");
    let says = format!(
        "is a link. The file that would change is {}",
        real.canonicalize().unwrap().display()
    );
    assert!(text.contains(&says), "{text}");
    assert!(home.path(COPILOT).is_symlink());
    assert!(home.config("dotfiles/copilot.json")["mcpServers"]["screens"].is_object());
    let info = std::fs::metadata(&real).unwrap();
    assert_eq!(info.permissions().mode() & 0o777, 0o600);
    // Nothing half-written is left beside it.
    let beside = std::fs::read_dir(home.path("dotfiles")).unwrap();
    assert_eq!(beside.count(), 1);

    // A repository can't point the change at someone's own files.
    let team = ["vscode", "--team", "--yes"];
    symlink(&real, home.path("repo/.mcp.json")).unwrap();
    let before = contents(&home.path("dotfiles"));
    let (code, _, error) = home.run(&team);
    assert_eq!(code, Some(2));
    assert!(error.contains("outside the repository"), "{error}");
    assert_eq!(contents(&home.path("dotfiles")), before);
    symlink(home.path("dotfiles"), home.path("repo/.agents")).unwrap();
    let (code, _, error) = home.run(&["antigravity", "--team", "--yes"]);
    assert_eq!(code, Some(2));
    assert!(error.contains("outside the repository"), "{error}");
    std::fs::remove_file(home.path("repo/.mcp.json")).unwrap();
    symlink(home.path("gone"), home.path("repo/.mcp.json")).unwrap();
    let (code, _, error) = home.run(&team);
    assert_eq!(code, Some(2));
    assert!(error.contains("something missing"), "{error}");
    assert!(!home.path("gone").exists());
}

/// Runs the command in a terminal where someone types `answer`.
#[cfg(unix)]
fn answered(home: &AgentHome, args: &[&str], answer: &str) -> (Option<i32>, String) {
    use std::io::{Read, Write};
    use std::os::fd::FromRawFd;
    let (mut ours, mut theirs) = (0, 0);
    // SAFETY: both numbers are written, and each is then owned by one File.
    let (mut ours, theirs) = unsafe {
        let none = std::ptr::null_mut();
        let made = libc::openpty(&mut ours, &mut theirs, none, none.cast(), none.cast());
        assert_eq!(made, 0);
        (
            std::fs::File::from_raw_fd(ours),
            std::fs::File::from_raw_fd(theirs),
        )
    };
    let mut command = home.command(args);
    command
        .stdin(theirs.try_clone().unwrap())
        .stdout(theirs.try_clone().unwrap())
        .stderr(theirs);
    let mut child = command.spawn().unwrap();
    // The command holds the terminal's other end too; without it, reading ends.
    drop(command);
    ours.write_all(answer.as_bytes()).unwrap();
    let mut shown = Vec::new();
    // Linux reports the other end closing as an error.
    let _ = ours.read_to_end(&mut shown);
    let code = child.wait().unwrap().code();
    (code, String::from_utf8_lossy(&shown).into_owned())
}

#[cfg(unix)]
#[test]
fn mcp_setup_asks_in_a_terminal() {
    let home = AgentHome::new();
    // Ctrl-D, which ends the input, is no answer.
    for no in ["\n", "n\n", "yess\n", "\u{4}"] {
        let (code, shown) = answered(&home, &["vscode"], no);
        assert_eq!(code, Some(1), "{shown}");
        assert!(shown.contains("Change ~/.copilot/mcp-config.json?"));
        assert!(shown.contains("Nothing was changed"), "{shown}");
        assert!(!home.path("home/.copilot").exists());
    }
    // With `--json` it never asks, terminal or not.
    let (code, _) = answered(&home, &["vscode", "--json"], "y\n");
    assert_eq!(code, Some(2));
    assert!(!home.path("home/.copilot").exists());

    let (code, shown) = answered(&home, &["vscode"], "y\n");
    assert_eq!(code, Some(0), "{shown}");
    assert!(home.path(COPILOT).is_file());
}

#[test]
fn states_are_shown_edited_and_exported() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("demo.screens");
    let p = project.to_str().unwrap();
    let run = |args: &[&str]| {
        let out = screens()
            .args(["-C", p])
            .args(args)
            .current_dir(dir.path())
            .output()
            .unwrap();
        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        (out.status.success(), text(&out.stdout), text(&out.stderr))
    };
    assert!(screens().args(["init", p]).status().unwrap().success());
    let (ok, _, err) = run(&[
        "set",
        "home",
        "title",
        "text",
        "Nothing here",
        "--state",
        "empty",
    ]);
    assert!(ok, "{err}");
    assert!(
        !run(&[
            "set", "home", "title", "text", "x", "--state", "empty", "-b", "md"
        ])
        .0
    );

    let (_, out, _) = run(&["inspect", "home", "--state", "empty", "--json"]);
    let shown: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(shown["screen"]["state"], "empty");
    assert_eq!(shown["states"]["empty"], "designed");
    let (_, out, _) = run(&["a11y", "home", "--state", "empty"]);
    assert!(
        out.contains("When `empty` appears: Announces nothing"),
        "{out}"
    );
    let (ok, _, err) = run(&["render", "home", "--state", "empty", "--scale", "1"]);
    assert!(ok && dir.path().join("home+empty.png").exists(), "{err}");
    let (ok, out, err) = run(&[
        "export",
        "home",
        "--all-states",
        "--base-only",
        "--scale",
        "1",
        "-o",
        "shots",
    ]);
    assert!(ok && out.contains("Wrote home+empty.png"), "{out}{err}");
    let (ok, _, err) = run(&["render", "home", "--state", "error"]);
    assert!(!ok && err.contains("has no state `error`"), "{err}");
}

#[test]
fn looks_of_components_and_values_in_a_mode_are_set() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("demo.screens");
    let p = project.to_str().unwrap();
    let run = |line: &str| {
        let args = line.split(' ').map(|a| a.replace('_', " "));
        let out = screens().args(["-C", p]).args(args).output().unwrap();
        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        (out.status.code(), text(&out.stdout), text(&out.stderr))
    };
    let file = |path: &str| -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(project.join(path)).unwrap()).unwrap()
    };
    let hover = || file("components/button.json")["states"]["hover"].clone();
    assert!(screens().args(["init", p]).status().unwrap().success());

    let (code, out, _) = run("look show button focus");
    assert_eq!(code, Some(0));
    assert!(out.starts_with("button in the state focus\n"), "{out}");
    assert!(
        out.contains("  outline.color: {color.border.focus}\n"),
        "{out}"
    );
    assert!(out.contains("  label (text)\n"), "{out}");
    let (_, out, _) = run("look show button selected");
    assert!(
        out.starts_with("button has no look for selected yet"),
        "{out}"
    );

    // One field, for every variant or for one, and back again.
    let before = hover();
    let (code, out, err) = run("look set button hover button opacity 0.95");
    assert_eq!(
        (code, out.as_str()),
        (Some(0), "0 error(s), 0 warning(s)\n"),
        "{err}"
    );
    assert_eq!(hover()["overrides"]["button"]["opacity"], 0.95);
    let one = "--variant variant=secondary";
    assert_eq!(
        run(&format!("look set button hover button opacity 0.98 {one}")).0,
        Some(0)
    );
    let (_, out, _) = run(&format!("look show button hover {one} --json"));
    let shown: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(shown["layers"][0]["shown"]["opacity"], 0.98);
    run(&format!(
        "look set button hover button opacity --reset {one}"
    ));
    run("look set button hover button opacity --reset");
    assert_eq!(hover(), before);

    // What can't be read is refused, and nothing is written.
    let (code, _, err) = run("look set button hover label style.color {color.accent.default}");
    assert_eq!(code, Some(2));
    assert!(err.contains("a11y-contrast"), "{err}");
    assert_eq!(hover(), before);
    for wrong in [
        "look set button hover button opacity",
        "look set button hover button opacity 1 --reset",
        "look set button hover button opacity 1 --variant secondary",
        "look describe button dragging",
        "tokens set-mode radius.md compact 6",
    ] {
        assert_eq!(run(wrong).0, Some(2), "{wrong}");
    }

    // A state of its own needs to say when it happens.
    assert_eq!(
        run("look set button dragging button opacity 0.95").0,
        Some(2)
    );
    assert_eq!(
        run("look describe button dragging --when It_is_moved").0,
        Some(0)
    );
    assert_eq!(
        run("look describe button dragging --announce Moving").0,
        Some(0)
    );
    let (_, out, _) = run("look show button dragging");
    assert!(
        out.contains("When: It is moved\nAnnounces: Moving\n"),
        "{out}"
    );
    let args = [
        "-C",
        p,
        "look",
        "describe",
        "button",
        "dragging",
        "--announce",
        "",
    ];
    assert!(screens().args(args).status().unwrap().success());
    let dragging = file("components/button.json")["states"]["dragging"].clone();
    assert_eq!(dragging, serde_json::json!({ "when": "It is moved" }));
    assert_eq!(run("look remove button dragging").0, Some(0));
    assert!(
        file("components/button.json")["states"]
            .get("dragging")
            .is_none()
    );

    // A value in one mode, in that mode's file.
    let compact = "tokens/density/compact.tokens.json";
    let before = file(compact);
    let (code, out, err) = run("tokens set-mode radius.md density=compact 6");
    assert_eq!(code, Some(0), "{err}");
    assert!(out.starts_with(&format!("Changed {compact}.\n")), "{out}");
    assert_eq!(file(compact)["radius"]["md"]["$value"]["value"], 6);
    assert_eq!(
        run("tokens set-mode radius.md density=compact null").0,
        Some(0)
    );
    assert_eq!(file(compact), before);
    // Several at once, in one edit.
    let two = "tokens set-mode radius.md density=compact 6 --also";
    let (code, out, err) = run(&format!("{two} space.md=10"));
    assert_eq!(code, Some(0), "{err}");
    assert_eq!(out.matches("Changed").count(), 1, "{out}");
    assert_eq!(file(compact)["radius"]["md"]["$value"]["value"], 6);
    assert_eq!(file(compact)["space"]["md"]["$value"]["value"], 10);
    for wrong in ["space.md", "radius.md=4"] {
        assert_eq!(run(&format!("{two} {wrong}")).0, Some(2), "{wrong}");
    }
    // New ones, in the file of their neighbors.
    let base = "tokens/base.tokens.json";
    let make = "tokens create color.surface.ok=#dcf5e4 space.page=20";
    let (code, out, err) = run(make);
    assert_eq!(code, Some(0), "{err}");
    assert!(out.starts_with(&format!("Changed {base}.\n")), "{out}");
    assert_eq!(file(base)["space"]["page"]["$value"]["value"], 20);
    let (code, _, err) = run(make);
    assert_eq!(code, Some(2));
    assert!(err.contains("already exists"), "{err}");
    assert_eq!(run("tokens create color.x").0, Some(2));
    // Another value, and then gone again.
    let (code, out, err) = run("tokens set space.page=24");
    assert_eq!(code, Some(0), "{err}");
    assert!(out.starts_with(&format!("Changed {base}.\n")), "{out}");
    assert_eq!(file(base)["space"]["page"]["$value"]["value"], 24);
    let (code, _, err) = run("delete token space.page color.surface.ok");
    assert_eq!(code, Some(0), "{err}");
    assert!(file(base)["space"].get("page").is_none());
    let (code, _, err) = run("delete component button");
    assert_eq!(code, Some(2));
    assert!(err.contains("still in use"), "{err}");
    let (code, _, err) = run("tokens set-mode color.accent.default color-mode=dark #101010");
    assert_eq!(code, Some(2));
    assert!(err.contains("a11y-contrast"), "{err}");
}

#[test]
fn a_captured_page_becomes_a_screen() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("demo.screens");
    let p = project.to_str().unwrap();
    assert!(screens().args(["init", p]).status().unwrap().success());
    let run = |args: &[&str]| {
        let out = screens().args(["-C", p]).args(args).output().unwrap();
        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        (out.status.success(), text(&out.stdout), text(&out.stderr))
    };
    let (ok, script, err) = run(&["capture", "script"]);
    assert!(ok && err.contains("390"), "{err}");
    assert!(script.contains("getComputedStyle"));

    let read = serde_json::json!({
        "version": 1, "url": "http://localhost:3000/cart", "width": 390, "height": 844,
        "viewHeight": 844, "fill": "rgb(255, 255, 255)", "lost": { "decoration": 2 },
        "layers": [{
            "kind": "text", "parent": -1, "at": [16, 16, 100, 20], "ink": 100, "lines": 1,
            "lineHeight": 20, "align": "start",
            "runs": [{ "text": "Your cart", "color": "rgb(20, 20, 20)", "family": "system-ui",
                "size": 16, "weight": 400 }],
        }],
    });
    // As a script's text, and as a browser tool gives that text.
    let file = dir.path().join("cart.json");
    let text = serde_json::Value::String(read.to_string());
    std::fs::write(&file, text.to_string()).unwrap();
    let file = file.to_str().unwrap();
    let (ok, out, err) = run(&["capture", "import", file]);
    assert!(ok, "{err}");
    assert!(out.starts_with("Added cart (Cart)"), "{out}");
    assert!(
        out.contains("lost: Decoration that a stylesheet adds (2)"),
        "{out}"
    );
    assert!(project.join("screens/cart.json").exists());
    let (ok, _, err) = run(&["capture", "import", file]);
    assert!(!ok && err.contains("already"), "{err}");

    // Files of one page are its breakpoints, whatever comes after `?`.
    let mut files = Vec::new();
    for (width, y) in [(390, 16), (1280, 40)] {
        let mut wide = read.clone();
        wide["url"] = serde_json::json!(format!("http://localhost:3000/orders?w={width}"));
        wide["width"] = serde_json::json!(width);
        wide["layers"][0]["at"][1] = serde_json::json!(y);
        let file = dir.path().join(format!("orders-{width}.json"));
        std::fs::write(&file, wide.to_string()).unwrap();
        files.push(file.to_str().unwrap().to_owned());
    }
    let (ok, out, err) = run(&["capture", "import", &files[1], &files[0]]);
    assert!(ok, "{err}");
    assert_eq!(out.matches("Added ").count(), 1, "{out}");
    assert!(
        out.contains("390 wide (base)") || out.contains("390.0 wide (base)"),
        "{out}"
    );
    let orders = std::fs::read_to_string(project.join("screens/orders.json")).unwrap();
    assert!(orders.contains("\"breakpoints\""), "{orders}");
}

#[test]
fn list_says_which_view_and_platform_a_screen_is_for() {
    let project = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../design/screens.screens")
        .to_string_lossy()
        .into_owned();
    let run = |args: &[&str]| {
        let out = screens()
            .args(["-C", &project])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    assert!(run(&["list"]).contains("main-window for ipados"));
    let list: serde_json::Value = serde_json::from_str(&run(&["--json", "list"])).unwrap();
    let screens = list["screens"].as_array().unwrap();
    let ipad = screens.iter().find(|s| s["id"] == "main-window-ipad");
    assert_eq!(ipad.unwrap()["view"], "main-window");
    assert_eq!(ipad.unwrap()["platform"], "ipados");
    // An exploration has those of the screen it explores.
    assert_eq!(list["explorations"][0]["platform"], "macos");
}
