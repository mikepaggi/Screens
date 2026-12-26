//! Style Dictionary's older JSON, in one file or several.

use screens_core::import::{Replace, import_text, import_tokens};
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
    write(
        dir.path(),
        "screens.json",
        json!({ "format": "screens/0", "name": "T" }),
    );
    dir
}

#[test]
fn a_design_system_in_several_files_is_saved_as_one() {
    let dir = project();
    let root = dir.path();
    // Two with the same name, as Orbit has.
    let files = [
        write(
            root,
            "src/component/color.json",
            json!({ "button": {
                "fill": { "value": "{brand.500.value}", "type": "color" },
                "glow": { "value": "{brand.glow}" },
                "ring": { "value": "{button.glow}" }
            } }),
        ),
        write(
            root,
            "src/base/color.json",
            json!({ "brand": {
                "500": { "value": "#2457f5", "type": "color", "comment": "Main" },
                "glow": { "value": "{brand.500} * 2", "type": "color" }
            } }),
        ),
        write(
            root,
            "src/dtcg.json",
            json!({ "$type": "dimension",
                "brand": { "gap": { "$value": { "value": 4, "unit": "px" } }, "500": { "$value": "1px" } },
                "button": { "fill": { "deep": { "$value": "1px" } } }
            }),
        ),
    ];
    let e = import_tokens(&files, None, root, Replace::default())
        .unwrap_err()
        .to_string();
    assert!(e.contains("need a name"), "{e}");
    let r = import_tokens(&files, Some("acme"), root, Replace::default()).unwrap();
    assert_eq!(r.written, root.join("tokens/acme.tokens.json"));
    assert_eq!(r.tokens, 3);
    assert_eq!(
        r.skipped,
        [
            "brand.glow: combines tokens or calculates with them; write out the result",
            "button.glow: refers to `brand.glow`, which was skipped",
            "button.ring: refers to `button.glow`, which was skipped",
            "brand.500: dtcg.json has another value; the first file's is used",
            "button.fill: is both a token and a group; dtcg.json's is left out",
        ]
    );
    let project = Project::open(root).unwrap();
    assert_eq!(
        project.tokens.color("button.fill").unwrap().to_hex(),
        "#2457f5"
    );
    assert_eq!(project.tokens.dimension("brand.gap").unwrap(), 4.0);
    assert_eq!(
        project
            .tokens
            .get("brand.500")
            .unwrap()
            .description
            .as_deref(),
        Some("Main")
    );
    assert!(validate_project(&project).is_empty());
}

#[test]
fn one_file_keeps_its_name_or_gets_another() {
    let dir = project();
    let root = dir.path();
    let older = json!({ "gap": { "value": "4", "type": "spacing" } });
    let r = import_text("space.json", &older.to_string(), root).unwrap();
    assert_eq!(r.written, root.join("tokens/space.tokens.json"));
    let file = write(root, "src/space.json", older);
    let css = root.join("src/a.css");
    std::fs::write(&css, ":root { --a: #fff }").unwrap();
    let r = import_tokens(
        std::slice::from_ref(&css),
        Some("b"),
        root,
        Replace::default(),
    )
    .unwrap();
    assert_eq!(r.written, root.join("tokens/b.tokens.json"));
    for (files, name) in [
        (vec![file.clone()], "../out"),
        (vec![file.clone()], ""),
        (vec![file, css], "both"),
        (vec![root.join("none.json")], "a"),
        (vec![], "a"),
    ] {
        assert!(
            import_tokens(&files, Some(name), root, Replace::default()).is_err(),
            "{files:?} {name}"
        );
    }
}
