//! A dark theme in JSON files of its own becomes a mode.

use screens_core::import::{ImportReport, Replace, import_sources, read_sources};
use screens_core::project::Project;
use screens_core::validate::validate_project;
use serde_json::{Value as Json, json};
use std::path::{Path, PathBuf};

fn write(root: &Path, file: &str, doc: Json) -> PathBuf {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, doc.to_string()).unwrap();
    path
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let manifest = json!({ "format": "screens/0", "name": "T" });
    write(dir.path(), "screens.json", manifest);
    dir
}

fn import(root: &Path, light: &[PathBuf], dark: &[PathBuf]) -> Result<ImportReport, String> {
    let sources = read_sources(light, dark).unwrap();
    import_sources("acme", &sources, root, Replace::Safely).map_err(|e| e.to_string())
}

fn color(root: &Path, dark: bool, path: &str) -> String {
    let project = Project::open(root).unwrap();
    let mut modes = project.modes.defaults();
    if dark {
        modes.insert("color-mode".into(), "dark".into());
    }
    project.tokens_in(&modes).color(path).unwrap().to_hex()
}

fn errors(root: &Path) -> Vec<String> {
    let found = validate_project(&Project::open(root).unwrap());
    found.iter().map(|d| d.to_string()).collect()
}

/// A palette and what uses it, in the older format, for each theme.
fn older(root: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let palette = |ink: &str, blue: &str| {
        json!({ "gray": {
            "ink": { "value": ink, "type": "color" },
            "same": { "value": "#808080", "type": "color" }
        }, "blue": { "value": blue, "type": "color" } })
    };
    let uses = |link: &str, page: &str| {
        json!({ "text": { "value": "{gray.ink}", "type": "color" },
            "link": { "value": link, "type": "color" },
            "page": { "value": page, "type": "color" } })
    };
    let light = vec![
        write(
            root,
            "src/acme-light/colors.json",
            palette("#111111", "#2457f5"),
        ),
        write(root, "src/acme-light/uses.json", uses("{blue}", "#ffffff")),
    ];
    let mut dark = palette("#eeeeee", "#2457f5");
    dark["sky"] = json!({ "value": "#99bbff", "type": "color" });
    let dark = vec![
        write(root, "src/acme-dark/colors.json", dark),
        write(root, "src/acme-dark/uses.json", uses("{sky}", "#000000")),
    ];
    (light, dark)
}

#[test]
fn dark_files_become_a_mode() {
    let dir = project();
    let root = dir.path();
    let (light, dark) = older(root);
    let r = import(root, &light, &dark).unwrap();
    assert_eq!((r.tokens, r.skipped), (6, vec![]));
    let mode = r.dark.unwrap();
    // `gray.ink`, `sky`, `link` and `page`: the rest is as in the light theme.
    assert_eq!(mode.tokens, 4);
    assert_eq!(mode.from, ["acme-dark/colors.json", "acme-dark/uses.json"]);
    // As with CSS, a token of only the dark theme gets a warning.
    let found = errors(root);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("warning[mode-missing]") && found[0].contains("`sky`"));
    assert_eq!(color(root, false, "text"), "#111111");
    assert_eq!(color(root, true, "text"), "#eeeeee");
    assert_eq!(color(root, true, "link"), "#99bbff");
    assert_eq!(color(root, true, "blue"), "#2457f5");

    let saved = |file: &str| std::fs::read_to_string(root.join("tokens").join(file)).unwrap();
    let files = ["acme.tokens.json", "color-mode/acme-dark.tokens.json"];
    let before = files.map(saved);
    let record = |text: &str| {
        let doc: Json = serde_json::from_str(text).unwrap();
        doc["$extensions"]["io.github.mikepaggi.screens.source"]["files"].to_string()
    };
    assert!(!record(&before[0]).contains("dark"), "{}", before[0]);
    assert!(!record(&before[1]).contains("light"), "{}", before[1]);

    // The same files change nothing, and one new value is all there is to tell.
    let r = import(root, &light, &dark).unwrap();
    assert!(r.changes.unwrap().changed.is_empty());
    assert_eq!(files.map(saved), before);
    let text = std::fs::read_to_string(&dark[1]).unwrap();
    std::fs::write(&dark[1], text.replace("#000000", "#0a0a0a")).unwrap();
    let changed = import(root, &light, &dark)
        .unwrap()
        .changes
        .unwrap()
        .changed;
    assert_eq!(changed.len(), 1);
    assert_eq!(color(root, true, "page"), "#0a0a0a");
}

#[test]
fn dtcg_files_work_too() {
    let dir = project();
    let root = dir.path();
    let theme = |c: &str| json!({ "$type": "color", "page": { "$value": c }, "ink": { "$value": "#777777" } });
    let light = write(root, "light.json", theme("#ffffff"));
    let dark = write(root, "dark.json", theme("#000000"));
    let r = import(root, &[light], &[dark]).unwrap();
    assert_eq!((r.tokens, r.dark.unwrap().tokens), (2, 1));
    assert_eq!(color(root, true, "page"), "#000000");
    assert_eq!(errors(root), [""; 0]);
}

#[test]
fn dark_values_that_cannot_be_used_are_skipped() {
    let dir = project();
    let root = dir.path();
    let light = json!({
        "ink": { "value": "#111111", "type": "color" },
        "calc": { "value": "{ink} * 2", "type": "color" },
        "group": { "a": { "value": "#111111", "type": "color" } },
        "gap": { "value": "4px", "type": "spacing" },
        "fine": { "value": "#111111", "type": "color" },
        "line": { "value": "#111111", "type": "color" }
    });
    let dark = json!({
        "ink": { "value": "{fine} * 2", "type": "color" },
        "calc": { "value": "#eeeeee", "type": "color" },
        "group": { "value": "#eeeeee", "type": "color" },
        "gap": { "value": "#eeeeee", "type": "color" },
        "fine": { "value": "#eeeeee", "type": "color" },
        "line": { "value": "{calc}", "type": "color" }
    });
    let (light, dark) = (write(root, "l.json", light), write(root, "d.json", dark));
    let r = import(root, std::slice::from_ref(&light), &[dark]).unwrap();
    assert_eq!(
        r.skipped,
        [
            "calc: combines tokens or calculates with them; write out the result",
            "calc (dark): its light value was skipped",
            "gap (dark): is a color, and a dimension in the light theme",
            "group (dark): is a token in one theme and a group in the other",
            "ink (dark): combines tokens or calculates with them; write out the result",
            "line (dark): refers to `calc`, which was skipped",
        ]
    );
    assert_eq!(r.dark.unwrap().tokens, 1);
    assert_eq!(errors(root), [""; 0]);

    // The same values make no mode, and take away the one there was.
    let r = import(
        root,
        std::slice::from_ref(&light),
        std::slice::from_ref(&light),
    )
    .unwrap();
    assert!(r.dark.is_none());
    assert_eq!(color(root, true, "fine"), "#111111");
}

#[test]
fn a_dark_file_among_the_others_says_what_to_do() {
    let dir = project();
    let root = dir.path();
    let (light, dark) = older(root);
    let all = [light.clone(), dark.clone()].concat();
    let r = import(root, &all, &[]).unwrap();
    assert_eq!(
        r.skipped[0],
        "acme-dark/colors.json, acme-dark/uses.json: looks like a dark theme; to make it a mode, give it as `dark`"
    );
    // Without a clash there is nothing to say.
    let palette = write(root, "dark/other.json", json!({ "z": { "value": "1px" } }));
    let r = import(root, &[light[0].clone(), palette], &[]).unwrap();
    assert_eq!(r.skipped, [""; 0]);

    assert!(import(root, &[], &dark).unwrap_err().contains("light"));
    let css = root.join("dark.css");
    std::fs::write(&css, ":root { --page: #000 }").unwrap();
    let e = import(root, &light, &[css]).unwrap_err();
    assert!(e.contains("CSS"), "{e}");
}
