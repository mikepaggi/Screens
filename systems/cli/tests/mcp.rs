use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdout, Command, Stdio},
};

struct Client(Child, BufReader<ChildStdout>);

impl Client {
    fn start(root: &Path, preview: bool) -> Self {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_systems"));
        cmd.args(["mcp", "-C"]).arg(root);
        if preview {
            cmd.arg("--check");
        }
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let out = child.stdout.take().unwrap();
        Self(child, BufReader::new(out))
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        let msg = json!({"jsonrpc":"2.0","id":7,"method":method,"params":params});
        writeln!(self.0.stdin.as_mut().unwrap(), "{msg}").unwrap();
        let mut line = String::new();
        self.1.read_line(&mut line).unwrap();
        let reply: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(reply["id"], 7, "{reply}");
        reply
    }

    fn call(&mut self, name: &str, args: Value) -> Value {
        self.request("tools/call", json!({"name":name,"arguments":args}))
    }

    fn ok(&mut self, name: &str, args: Value) -> Value {
        let reply = self.call(name, args);
        let result = &reply["result"];
        assert_eq!(result["isError"], false, "{reply}");
        let text: Value =
            serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(text, result["structuredContent"]);
        text
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.0.stdin.take();
        self.0.wait().unwrap();
    }
}

fn cli(root: &Path, args: &[&str]) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_systems"))
        .args(["--json", "-C"])
        .arg(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn discovery_and_dispatch_are_systems_only() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = Client::start(dir.path(), false);
    let hello = c.request("initialize", json!({"protocolVersion":"2025-11-25"}));
    assert_eq!(hello["result"]["serverInfo"]["name"], "systems");
    assert_eq!(hello["result"]["protocolVersion"], "2025-11-25");
    writeln!(
        c.0.stdin.as_mut().unwrap(),
        "{}",
        json!({"jsonrpc":"2.0","method":"notifications/initialized"})
    )
    .unwrap();
    assert_eq!(
        c.request("server/discover", json!({}))["result"]["supportedVersions"][0],
        "2026-07-28"
    );
    let list = c.request("tools/list", json!({}));
    let tools = list["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 15);
    assert!(
        tools
            .iter()
            .all(|t| t["name"].as_str().unwrap().starts_with("systems_"))
    );
    for (name, args) in [
        ("screens_render", json!({})),
        ("screens_create_project", json!({})),
        ("systems_init", json!({"directory":"elsewhere"})),
        ("systems_init", json!({"check":"true"})),
        ("systems_create_token", json!({"path":"color.brand"})),
    ] {
        assert_eq!(c.call(name, args)["error"]["code"], -32602);
    }
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn reads_edits_and_external_reload_match_cli() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut c = Client::start(root, false);
    c.ok("systems_init", json!({}));
    assert_eq!(c.ok("systems_modes", json!({})), cli(root, &["modes"]));
    assert_eq!(
        c.ok(
            "systems_create_token",
            json!({"path":"color.brand","value":"#2457ff","check":true})
        ),
        cli(
            root,
            &["tokens", "create", "color.brand=#2457ff", "--check"]
        )
    );
    assert_eq!(c.ok("systems_tokens", json!({}))["tokens"], json!([]));
    c.ok(
        "systems_create_token",
        json!({"path":"color.brand","value":"#2457ff"}),
    );
    c.ok(
        "systems_create_token",
        json!({"path":"opacity.scrim","value":0.5,"type":"number"}),
    );
    c.ok(
        "systems_set_token_mode",
        json!({"path":"color.brand","value":"#ffffff","mode":"theme=dark"}),
    );
    let dark = c.ok("systems_tokens", json!({"modes":["theme=dark"]}));
    assert_eq!(dark, cli(root, &["tokens", "list", "-m", "theme=dark"]));
    c.ok(
        "systems_set_token",
        json!({"path":"color.brand","value":"#123456"}),
    );
    let before = cli(root, &["tokens", "list"]);
    assert_ne!(before, dark);
    assert_eq!(
        c.call(
            "systems_set_token",
            json!({"path":"color.brand","value":"{missing}"})
        )["result"]["isError"],
        true
    );
    assert_eq!(c.ok("systems_tokens", json!({})), before);
    cli(root, &["tokens", "set", "color.brand=#000000"]);
    let after = c.ok("systems_tokens", json!({}));
    assert_ne!(after, before);
    assert_eq!(after, cli(root, &["tokens", "list"]));
    assert_eq!(
        c.ok("systems_validate", json!({})),
        cli(root, &["validate"])
    );
}

#[test]
fn server_preview_cannot_be_disabled_and_projects_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut c = Client::start(root, true);
    assert_eq!(c.ok("systems_init", json!({"check":false}))["check"], true);
    assert!(!root.join("tokens").exists());
    fs::write(root.join("screens.json"), "{}").unwrap();
    let mut writer = Client::start(root, false);
    assert_eq!(
        writer.call("systems_init", json!({}))["result"]["isError"],
        true
    );
    assert_eq!(
        writer.call("systems_validate", json!({}))["result"]["isError"],
        true
    );
    assert!(!root.join("tokens").exists());
}

#[test]
fn import_inputs_stay_inside_library_and_overwrite_is_explicit() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("library");
    let mut c = Client::start(&root, false);
    c.ok("systems_init", json!({}));
    fs::write(dir.path().join("outside.css"), ":root{--ink:#111111}").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("../outside.css", root.join("link.css")).unwrap();
    for name in ["../outside.css", "link.css"] {
        assert_eq!(
            c.call("systems_import_tokens", json!({"files":[name]}))["result"]["isError"],
            true
        );
    }
    fs::write(root.join("theme.css"), ":root{--ink:#123456}").unwrap();
    let args = json!({"files":["theme.css"]});
    c.ok("systems_import_tokens", args.clone());
    fs::write(root.join("theme.css"), ":root{--ink:#abcdef}").unwrap();
    assert_eq!(
        c.call("systems_import_tokens", args)["result"]["isError"],
        true
    );
    c.ok(
        "systems_import_tokens",
        json!({"files":["theme.css"],"overwrite":true}),
    );
}

#[test]
fn sample_build_matches_cli_and_only_rewrites_changed_targets() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/acme");
    fs::create_dir(root.join("tokens")).unwrap();
    for file in fs::read_dir(sample.join("tokens")).unwrap() {
        let file = file.unwrap();
        fs::copy(file.path(), root.join("tokens").join(file.file_name())).unwrap();
    }
    let config = root.join("systems.build.json");
    fs::copy(sample.join("systems.build.json"), &config).unwrap();
    let snapshot = || {
        let mut files = std::collections::BTreeMap::new();
        for file in fs::read_dir(root.join("tokens")).unwrap() {
            let path = file.unwrap().path();
            files.insert(path.clone(), fs::read(path).unwrap());
        }
        files
    };
    let original = snapshot();
    let mut preview = Client::start(root, true);
    let mut c = Client::start(root, false);
    let expected = cli(root, &["build", "--check"]);
    assert_eq!(
        preview.ok("systems_build", json!({"check":false})),
        expected
    );
    assert_eq!(c.ok("systems_build", json!({"check":true})), expected);
    assert!(!root.join("dist").exists());
    let built = c.ok("systems_build", json!({}));
    assert_eq!(expected["outputs"], built["outputs"]);
    let outputs = built["outputs"].as_array().unwrap();
    assert_eq!(outputs.len(), 3);
    for output in outputs {
        let file = output["file"].as_str().unwrap();
        assert_eq!(
            fs::read_to_string(root.join(file)).unwrap(),
            output["content"]
        );
    }
    assert!(
        outputs[0]["content"]
            .as_str()
            .unwrap()
            .contains("--acme-color-brand: #2457ff;")
    );
    let dark = outputs[1]["content"].as_str().unwrap();
    assert!(dark.contains("--acme-color-brand: #ffffff;"));
    assert!(dark.contains("--acme-color-link: var(--acme-color-brand);"));
    let mut cfg: Value = serde_json::from_slice(&fs::read(&config).unwrap()).unwrap();
    cfg["targets"][1]["prefix"] = json!("new-");
    fs::write(&config, cfg.to_string()).unwrap();
    let changed = cli(root, &["build"]);
    for (i, item) in changed["outputs"].as_array().unwrap().iter().enumerate() {
        assert_eq!(item["changed"], i == 1);
        assert_eq!(outputs[i]["content"] != item["content"], i == 1);
        assert_eq!(
            fs::read_to_string(root.join(item["file"].as_str().unwrap())).unwrap(),
            item["content"]
        );
    }
    let one = c.ok(
        "systems_build",
        json!({"config":"systems.build.json","target":"dark"}),
    );
    assert_eq!(
        one,
        cli(
            root,
            &[
                "build",
                "--config",
                "systems.build.json",
                "--target",
                "dark"
            ]
        )
    );
    assert_eq!(one["outputs"].as_array().unwrap().len(), 1);
    assert_eq!(one["outputs"][0]["changed"], false);
    assert_eq!(original, snapshot());
}

#[test]
fn components_and_contracts_reload_over_stdio_without_writes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    cli(root, &["init"]);
    let mut client = Client::start(root, false);
    assert_eq!(
        client.ok("systems_components", json!({}))["components"],
        json!([])
    );
    fs::create_dir(root.join("components")).unwrap();
    let file = root.join("components/test.json");
    let mut doc =
        json!({"format":"screens/0","name":"Test","id":"test","root":{"id":"box","type":"frame"}});
    fs::write(&file, doc.to_string()).unwrap();
    for (tool, args, cmd) in [
        ("systems_components", json!({}), vec!["components", "list"]),
        (
            "systems_inspect_components",
            json!({"id":"test"}),
            vec!["components", "inspect", "test"],
        ),
        (
            "systems_contract",
            json!({}),
            vec!["components", "contract"],
        ),
        (
            "systems_contract",
            json!({"schema":true}),
            vec!["components", "contract", "--schema"],
        ),
    ] {
        assert_eq!(client.ok(tool, args), cli(root, &cmd));
    }
    assert_eq!(fs::read_to_string(&file).unwrap(), doc.to_string());
    doc["props"] = json!({"title":{"type":"string"}});
    fs::write(&file, doc.to_string()).unwrap();
    assert_eq!(
        client.ok("systems_contract", json!({}))["components"]["test"]["props"]["title"]["required"],
        true
    );
    doc["root"] = json!({"id":"picture","type":"image","src":"assets/missing.png"});
    fs::write(&file, doc.to_string()).unwrap();
    let error = client.call("systems_inspect_components", json!({}));
    assert_eq!(error["result"]["isError"], true);
    let out = Command::new(env!("CARGO_BIN_EXE_systems"))
        .arg("-C")
        .arg(root)
        .args(["components", "inspect", "--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        serde_json::from_slice::<Value>(&out.stdout).unwrap(),
        error["result"]["structuredContent"]
    );
    assert_eq!(
        client.call("systems_contract", json!({}))["result"]["isError"],
        true
    );
    assert_eq!(fs::read_to_string(file).unwrap(), doc.to_string());
    assert!(!root.join("assets").exists());
}

#[test]
fn comparison_and_usage_match_cli_and_mcp_and_fail_closed() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples");
    for name in ["candidate.json", "compact.json", "regular.json"] {
        fs::copy(examples.join("compatibility").join(name), root.join(name)).unwrap();
    }
    fs::copy(examples.join("cards/contract.json"), root.join("old.json")).unwrap();
    let run = |args: &[&str], code: i32| {
        let out = Command::new(env!("CARGO_BIN_EXE_systems"))
            .current_dir(root)
            .args(["--json", "components"])
            .args(args)
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(code),
            "{}",
            String::from_utf8_lossy(&out.stdout)
        );
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    let mut client = Client::start(root, false);
    for (name, args, cmd, code) in [
        (
            "systems_diff_contracts",
            json!({"baseline":"old.json","candidate":"candidate.json"}),
            vec!["diff", "old.json", "candidate.json"],
            1,
        ),
        (
            "systems_check_usage",
            json!({"usage":"compact.json","contract":"candidate.json"}),
            vec!["check", "compact.json", "--contract", "candidate.json"],
            1,
        ),
        (
            "systems_check_usage",
            json!({"usage":"regular.json","contract":"candidate.json"}),
            vec!["check", "regular.json", "--contract", "candidate.json"],
            0,
        ),
        (
            "systems_check_usage",
            json!({"usage":"compact.json","contract":"old.json"}),
            vec!["check", "compact.json", "--contract", "old.json"],
            0,
        ),
    ] {
        let reply = client.call(name, args);
        assert_eq!(reply["result"]["isError"], code == 1, "{reply}");
        assert_eq!(reply["result"]["structuredContent"], run(&cmd, code));
    }
    assert_eq!(
        run(
            &["diff", "old.json", examples.join("cards").to_str().unwrap()],
            0
        )["changes"],
        json!([])
    );
    for data in [
        "[]",
        r#"[{"source":"test","component":"card","props":"do-not-print"}]"#,
    ] {
        fs::write(root.join("compact.json"), data).unwrap();
        let reply = client.call(
            "systems_check_usage",
            json!({"usage":"compact.json","contract":"candidate.json"}),
        );
        assert_eq!(reply["result"]["isError"], true);
        assert!(!reply.to_string().contains("do-not-print"));
        let err = run(&["check", "compact.json", "--contract", "old.json"], 2);
        assert!(!err.to_string().contains("do-not-print"));
    }
    let reply = client.call(
        "systems_diff_contracts",
        json!({"baseline":examples.join("cards/contract.json")}),
    );
    assert_eq!(reply["result"]["isError"], true);
    assert_eq!(fs::read_dir(root).unwrap().count(), 4);
}

#[test]
fn component_updates_match_the_cli_and_apply_only_the_previewed_plan() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("library");
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples");
    for (from, to) in [
        ("cards/components", "components"),
        ("cards/assets", "assets"),
        ("cards/tokens", "tokens"),
        ("updates", "drafts"),
    ] {
        fs::create_dir_all(root.join(to)).unwrap();
        for file in fs::read_dir(examples.join(from)).unwrap() {
            let file = file.unwrap();
            fs::copy(file.path(), root.join(to).join(file.file_name())).unwrap();
        }
    }
    let read = |file: &str| fs::read(root.join(file)).unwrap();
    let original = read("components/card.json");
    let with = |extra: Value| {
        let mut args = json!({"definitions":["drafts/card.json","drafts/notice.json"],
            "images":["assets/alert.svg=drafts/alert.svg"]});
        for (key, value) in extra.as_object().unwrap() {
            args[key] = value.clone();
        }
        args
    };
    let tool = "systems_apply_components";
    let cli_args = |extra: &[&str], code: i32| {
        let draft = |name: &str| root.join("drafts").join(name).display().to_string();
        let out = Command::new(env!("CARGO_BIN_EXE_systems"))
            .args(["--json", "-C"])
            .arg(&root)
            .args(["components", "apply", &draft("card.json")])
            .args([draft("notice.json"), "--image".into()])
            .arg(format!("assets/alert.svg={}", draft("alert.svg")))
            .args(extra)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(code));
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };

    // A server started with --check never writes.
    let mut preview = Client::start(&root, true);
    let shown = preview.ok(tool, with(json!({"check":false,"overwrite":true})));
    assert_eq!(shown["check"], true);
    assert_eq!(shown, cli_args(&["--check", "--overwrite"], 0));
    assert_eq!(read("components/card.json"), original);

    let mut c = Client::start(&root, false);
    let asked = c.ok(tool, with(json!({"check":true})));
    assert_eq!(asked["plan"], shown["plan"]);
    let warnings = asked["warnings"].to_string();
    assert!(warnings.contains("applying replaces components/card.json"));
    let refused = |reply: Value, why: &str| {
        assert_eq!(reply["result"]["isError"], true);
        let text = reply["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains(why), "{text}");
    };
    refused(c.call(tool, with(json!({}))), "already exists");
    refused(c.call(tool, json!({})), "propose a component");
    refused(
        c.call(tool, with(json!({"plan":"other","overwrite":true}))),
        "Preview it again",
    );
    cli_args(&["--plan", "other", "--overwrite"], 1);

    // Inputs stay inside the library.
    fs::write(dir.path().join("outside.svg"), "<svg/>").unwrap();
    for input in ["../outside.svg", "/outside.svg"] {
        let images = json!({"images":[format!("assets/a.svg={input}")]});
        assert_eq!(c.call(tool, images)["result"]["isError"], true);
        let definitions = json!({"definitions":[input]});
        assert_eq!(c.call(tool, definitions)["result"]["isError"], true);
    }
    assert_eq!(read("components/card.json"), original);
    assert!(!root.join("assets/alert.svg").exists());

    let plan = shown["plan"].clone();
    let done = c.ok(tool, with(json!({"plan":plan,"overwrite":true})));
    assert_eq!(done["changes"], shown["changes"]);
    assert_eq!(read("components/card.json"), read("drafts/card.json"));
    assert_eq!(read("assets/alert.svg"), read("drafts/alert.svg"));
    assert_eq!(cli_args(&[], 0)["changes"], json!([]));
    refused(
        c.call(tool, with(json!({"plan":plan,"overwrite":true}))),
        "Preview it again",
    );
}
