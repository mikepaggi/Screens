//! The app shares its screen, breakpoint and selection; agents read them.

use screens_ffi::Session;
use serde_json::json;
use std::path::Path;

fn starter() -> &'static Path {
    Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/starter.screens"
    ))
}

fn session(state: &Path) -> Session {
    let mut s = Session::open(starter()).unwrap();
    s.set_state_dir(Some(state.to_path_buf()));
    s
}

#[test]
fn agents_see_what_the_app_window_shows() {
    let state = tempfile::tempdir().unwrap();
    let mut agent = session(state.path());
    let r = agent.handle(&json!({ "cmd": "app_state" }));
    assert_eq!(r["ok"], true);
    assert_eq!(r["running"], false, "no window yet is not an error");

    let mut app = session(state.path());
    let r = app.handle(&json!({
        "cmd": "publish_state", "screen": "home", "breakpoint": "md",
        "selection": ["title", "gone"], "active": true
    }));
    assert_eq!(r["published"], true);

    let r = agent.handle(&json!({ "cmd": "app_state" }));
    assert_eq!(r["running"], true);
    assert_eq!(r["screen"]["id"], "home");
    assert_eq!(r["breakpoint"], "md");
    let sel = r["selection"].as_array().unwrap();
    assert_eq!(sel.len(), 1);
    assert_eq!(sel[0]["id"], "title");
    assert_eq!(sel[0]["type"], "text");
    assert_eq!(sel[0]["parent"], "content");
    assert_eq!(sel[0]["node"]["id"], "title");
    assert!(sel[0]["rect"]["w"].as_f64().unwrap() > 0.0);
    assert_eq!(r["missing"], json!(["gone"]));

    // Closing the window takes its state away.
    drop(app);
    let r = agent.handle(&json!({ "cmd": "app_state" }));
    assert_eq!(r["running"], false);
}

#[test]
fn the_window_used_last_comes_first() {
    let state = tempfile::tempdir().unwrap();
    let mut a = session(state.path());
    let mut b = session(state.path());
    a.handle(&json!({ "cmd": "publish_state", "screen": "home", "selection": [], "active": true }));
    std::thread::sleep(std::time::Duration::from_millis(5));
    b.handle(
        &json!({ "cmd": "publish_state", "screen": "settings", "selection": [], "active": true }),
    );
    std::thread::sleep(std::time::Duration::from_millis(5));
    // A selection change in the back window doesn't bring it forward.
    a.handle(&json!({ "cmd": "publish_state", "screen": "home", "selection": ["title"] }));

    let r = a.app_state_reply();
    assert_eq!(r["windows"], 2);
    assert_eq!(r["screen"]["id"], "settings");
    assert_eq!(r["otherWindows"][0]["screen"], "home");
    assert_eq!(r["otherWindows"][0]["selection"], json!(["title"]));

    a.handle(&json!({ "cmd": "publish_state", "screen": "home", "selection": ["title"], "active": true }));
    assert_eq!(b.app_state_reply()["screen"]["id"], "home");
}

#[test]
fn sharing_state_keeps_a_preview() {
    let state = tempfile::tempdir().unwrap();
    let mut app = session(state.path());
    let r = app.handle(&json!({ "cmd": "preview", "screen": "home", "node": "title", "field": "text", "value": "Draft" }));
    assert_eq!(r["ok"], true, "{r}");
    app.handle(&json!({ "cmd": "publish_state", "screen": "home", "selection": ["title"] }));
    let r = app.app_state_reply();
    assert_eq!(r["selection"][0]["node"]["text"], "Draft");
}

#[test]
fn agents_see_the_modes_a_window_previews() {
    let state = tempfile::tempdir().unwrap();
    let mut app = session(state.path());
    app.handle(
        &json!({ "cmd": "publish_state", "screen": "home", "selection": [], "active": true }),
    );
    assert!(app.app_state_reply().get("previewModes").is_none());
    let modes = json!({ "color-mode": "dark" });
    app.handle(
        &json!({ "cmd": "publish_state", "screen": "home", "selection": [], "modes": modes }),
    );
    assert_eq!(app.app_state_reply()["previewModes"], modes);
}
