//! What the Mac app needs of a view's platforms: all of them side by side.

use screens_ffi::Session;
use serde_json::{Value, json};
use std::path::Path;

/// A Mac and an iPad screen of one view, the first with an error state, and a
/// screen in no view.
fn linked() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let write = |path: &str, doc: Value| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, doc.to_string()).unwrap();
    };
    write(
        "screens.json",
        json!({ "format": "screens/0", "name": "P", "screens": ["mac", "pad", "alone"] }),
    );
    let screen = |id: &str, width: u32, more: Value| {
        let mut doc = json!({ "format": "screens/0", "id": id, "name": id, "width": width, "height": 300, "children": [] });
        let fields = more.as_object().unwrap().clone();
        doc.as_object_mut().unwrap().extend(fields);
        doc
    };
    write(
        "screens/mac.json",
        screen("mac", 500, json!({ "view": "main", "platform": "macos" })),
    );
    write(
        "screens/pad.json",
        screen("pad", 400, json!({ "view": "main", "platform": "ipados" })),
    );
    write("screens/alone.json", screen("alone", 300, json!({})));
    let session = Session::open(Path::new(dir.path())).unwrap();
    (dir, session)
}

#[test]
fn a_views_platforms_sit_side_by_side() {
    let (_dir, mut s) = linked();
    let ask = |s: &mut Session, id: &str| {
        s.handle(&json!({ "cmd": "board", "screen": id, "platforms": true }))
    };
    let r = ask(&mut s, "pad");
    assert_eq!(r["ok"], true, "{r}");
    let frames = r["frames"].as_array().unwrap();
    let found: Vec<_> = frames
        .iter()
        .map(|f| {
            json!([
                f["screen"],
                f["platform"],
                f["x"],
                f["width"],
                f["breakpoint"]
            ])
        })
        .collect();
    assert_eq!(
        json!(found),
        json!([
            ["mac", "macos", 0.0, 500.0, null],
            ["pad", "ipados", 620.0, 400.0, null]
        ])
    );
    // The same wherever it is asked from, so the canvas stays put.
    assert_eq!(ask(&mut s, "mac")["frames"], r["frames"]);
    assert_eq!(ask(&mut s, "alone")["ok"], false);
}
