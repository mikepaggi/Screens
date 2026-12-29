//! Source conversion needs only text. These tests never create a project.
use std::collections::BTreeSet;
use systems_core::import::{Source, convert_sources, token_set};

fn source(name: &str, text: &str) -> Source {
    Source {
        name: name.into(),
        text: text.into(),
        path: None,
        dark: false,
    }
}

#[test]
fn css_resolves_across_files_and_preserves_known_external_aliases() {
    let files = [
        source(
            "theme.css",
            ":root { --link: var(--ink); --panel: var(--surface); --lost: var(--absent) }",
        ),
        source(
            "base.css",
            ":root { --ink: #111111 } .dark { --ink: #eeeeee }",
        ),
    ];
    let known = BTreeSet::from(["surface".to_owned()]);
    let result = convert_sources(&files, &known).unwrap();
    assert_eq!(result.doc["panel"]["$value"], "{surface}");
    assert!(result.doc.get("lost").is_none());
    assert!(result.skipped.iter().any(|s| s.contains("absent")));
    let mut tokens = token_set(&result.doc, "light").unwrap();
    assert_eq!(tokens.color("link").unwrap().to_hex(), "#111111");
    tokens.overlay(&token_set(&result.dark.unwrap(), "dark").unwrap());
    assert_eq!(tokens.color("link").unwrap().to_hex(), "#eeeeee");
}

#[test]
fn older_json_and_dtcg_can_share_a_theme() {
    let files = [
        source(
            "legacy.json",
            r##"{"ink":{"type":"color","value":"#123456","comment":"Main"}} "##,
        ),
        source(
            "labels.tokens.json",
            r#"{"label":{"$type":"color","$value":"{ink}"}}"#,
        ),
        Source {
            dark: true,
            ..source(
                "dark.json",
                r##"{"ink":{"type":"color","value":"#ffffff"}}"##,
            )
        },
    ];
    let result = convert_sources(&files, &BTreeSet::new()).unwrap();
    assert_eq!(result.doc["ink"]["$description"], "Main");
    assert_eq!(result.dark_from, ["dark.json"]);
    let mut tokens = token_set(&result.doc, "base").unwrap();
    assert_eq!(tokens.color("label").unwrap().to_hex(), "#123456");
    let dark = result.dark.unwrap();
    assert!(dark.get("label").is_none());
    tokens.overlay(&token_set(&dark, "dark").unwrap());
    assert_eq!(tokens.color("label").unwrap().to_hex(), "#ffffff");
}

#[test]
fn empty_dark_only_and_mixed_inputs_give_errors() {
    let known = BTreeSet::new();
    let css = source("a.css", ":root { --gap: 4px }");
    let mut json = source("b.json", r#"{"size":{"value":"1px"}}"#);
    assert!(convert_sources(&[], &known).is_err());
    assert!(
        convert_sources(&[css, json.clone()], &known)
            .unwrap_err()
            .to_string()
            .contains("CSS and JSON")
    );
    json.dark = true;
    assert!(
        convert_sources(&[json], &known)
            .unwrap_err()
            .to_string()
            .contains("light files")
    );
}
