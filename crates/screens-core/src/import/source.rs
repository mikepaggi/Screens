//! Where an imported file came from, which it says itself under [`SOURCE_KEY`].

use super::Source;
use crate::modes::tidy;
use crate::project::rel;
use crate::tokens::SOURCE_KEY;
use serde_json::{Map, Value as Json, json};
use std::path::Path;

/// Writes the source on the document's top group: the files, the package they
/// are from, and a fingerprint of the tokens to tell later whether they changed.
/// There is no date, so that importing the same file again changes nothing.
pub(crate) fn record(doc: &mut Json, sources: &[Source], project_root: &Path) {
    let print = fingerprint(doc);
    let there = doc.pointer("/$extensions").and_then(|e| e.get(SOURCE_KEY));
    let mut record = Map::new();
    let files: Vec<String> = match sources.iter().any(|s| s.path.is_some()) {
        true => sources.iter().map(|s| place(s, project_root)).collect(),
        // Only who wrote the tokens can say what they are from.
        false => {
            let files = there.and_then(|t| t["files"].as_array());
            let files = files.into_iter().flatten().filter_map(Json::as_str);
            files.map(without_root).collect()
        }
    };
    if !files.is_empty() {
        record.insert("files".into(), json!(files));
    }
    let first = sources.iter().find_map(|s| s.path.as_deref());
    if let Some((name, version)) = first.and_then(package) {
        record.insert("package".into(), name.into());
        record.insert("version".into(), version.into());
    }
    record.insert("fingerprint".into(), print.into());
    let Json::Object(doc) = doc else { return };
    if !doc.get("$extensions").is_some_and(Json::is_object) {
        doc.shift_insert(0, "$extensions".into(), json!({}));
    }
    doc["$extensions"][SOURCE_KEY] = record.into();
}

/// Whether a file's tokens differ from those that were imported. `None` when
/// the file doesn't say what those were.
pub(crate) fn edited(doc: &Json) -> Option<bool> {
    let record = doc.get("$extensions")?.get(SOURCE_KEY)?;
    Some(record.get("fingerprint")?.as_str()? != fingerprint(doc))
}

/// A path from the project, for a file in the same repository. For any other,
/// only its name: the folders of someone's computer are theirs.
fn place(source: &Source, project_root: &Path) -> String {
    let inside = || {
        let root = tidy(&std::path::absolute(project_root).ok()?);
        let path = tidy(&std::path::absolute(source.path.as_ref()?).ok()?);
        let repo = root.ancestors().find(|d| d.join(".git").exists())?;
        path.starts_with(repo).then(|| rel(&root, &path))
    };
    inside().unwrap_or_else(|| source.name.clone())
}

fn without_root(file: &str) -> String {
    let file = file.replace('\\', "/");
    match file.starts_with(['/', '~']) || file.contains(':') {
        true => file.rsplit('/').next().unwrap_or_default().to_owned(),
        false => file,
    }
}

/// The name and version of the published package a file is in. An app's own
/// `package.json` is private, and its version says nothing about the tokens.
fn package(file: &Path) -> Option<(String, String)> {
    let file = std::path::absolute(file).ok()?;
    let folder = file
        .ancestors()
        .skip(1)
        .take(8)
        .find(|d| d.join("package.json").is_file())?;
    let text = std::fs::read_to_string(folder.join("package.json")).ok()?;
    let package: Json = serde_json::from_str(&text).ok()?;
    let text = |key: &str| package[key].as_str().map(str::to_owned);
    (package["private"] != true).then_some(())?;
    Some((text("name")?, text("version")?))
}

/// The same for two documents with the same content, however they are written:
/// the order of keys and `1.0` or `1` make no difference. 64-bit FNV-1a, as this
/// only has to notice a change.
pub(crate) fn fingerprint(doc: &Json) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325;
    let mut doc = doc.clone();
    if let Some(extensions) = doc.get_mut("$extensions").and_then(Json::as_object_mut) {
        extensions.shift_remove(SOURCE_KEY);
        if extensions.is_empty()
            && let Some(doc) = doc.as_object_mut()
        {
            doc.shift_remove("$extensions");
        }
    }
    add(&doc, &mut hash);
    format!("{hash:016x}")
}

fn add(value: &Json, hash: &mut u64) {
    let bytes = |text: &str, hash: &mut u64| {
        for byte in text.bytes() {
            *hash = (*hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    };
    match value {
        Json::Object(all) => {
            let mut all: Vec<_> = all.iter().collect();
            all.sort_by_key(|(key, _)| *key);
            bytes("{", hash);
            for (key, value) in all {
                add(&Json::from(key.as_str()), hash);
                add(value, hash);
            }
            bytes("}", hash);
        }
        Json::Array(all) => {
            bytes("[", hash);
            all.iter().for_each(|v| add(v, hash));
            bytes("]", hash);
        }
        Json::Number(n) => bytes(&format!("{},", n.as_f64().unwrap_or_default()), hash),
        other => bytes(&format!("{other},"), hash),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fingerprint_is_of_the_content() {
        let print = |text: &str| fingerprint(&serde_json::from_str(text).unwrap());
        let same = print(r#"{ "a": { "$value": 1, "$type": "number" }, "b": {} }"#);
        assert_eq!(
            print(r#"{ "b": {}, "a": { "$type": "number", "$value": 1.0 } }"#),
            same
        );
        assert_ne!(
            print(r#"{ "a": { "$value": 2, "$type": "number" }, "b": {} }"#),
            same
        );
        assert_ne!(
            print(r#"{ "a": { "$value": 1, "$type": "number", "b": {} } }"#),
            same
        );
        // It stays the same between versions of Screens, as files keep it.
        assert_eq!(
            print("{}"),
            fingerprint(&json!({ "$extensions": { SOURCE_KEY: {} } }))
        );
    }

    #[test]
    fn a_path_from_somewhere_else_is_only_its_name() {
        for (file, kept) in [
            ("/Users/someone/theme.swift", "theme.swift"),
            ("~/theme.swift", "theme.swift"),
            ("C:\\work\\theme.swift", "theme.swift"),
            ("Sources/theme.swift", "Sources/theme.swift"),
        ] {
            assert_eq!(without_root(file), kept);
        }
    }
}
