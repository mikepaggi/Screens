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
    assert_eq!(tools.len(), 8);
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
