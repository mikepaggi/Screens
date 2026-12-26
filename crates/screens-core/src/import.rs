//! Importing an existing design system's tokens into a project.
//! DTCG JSON (Figma variables, Tokens Studio, Style Dictionary exports) is used
//! as-is; CSS custom properties are converted. Scopes the source states in its
//! own way (Figma variable scopes, Tailwind's theme namespaces) are written as
//! Screens scopes, so the file says what they are for instead of its names.

use crate::color::Color;
use crate::colorspace::{ColorSpace, SpaceColor};
use crate::model::token_ref;
use crate::modes::aliases;
use crate::project::{Project, rel, to_canonical_json};
use crate::tokens::{ROOT, SCOPES, SCOPES_KEY, TokenSet};
use serde_json::{Map, Value as Json, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct ImportReport {
    pub written: PathBuf,
    pub tokens: usize,
    /// Declarations that could not be converted and tokens that could not be
    /// used, with the reason.
    pub skipped: Vec<String>,
    /// The resolver file the tokens were added to, when the project has token
    /// collections and did not use the file yet.
    pub listed_in: Option<PathBuf>,
}

#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("{0}")]
    Invalid(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

pub fn import_tokens(src: &Path, project_root: &Path) -> Result<ImportReport, ImportError> {
    let text = std::fs::read_to_string(src)?;
    let name = src
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("imported");
    import_text(name, &text, project_root)
}

/// The file that importing one called `name` writes, replacing what is there.
pub fn imported_file(name: &str, project_root: &Path) -> PathBuf {
    let file = format!("{}.tokens.json", stem(name));
    project_root.join("tokens").join(file)
}

/// Like [`import_tokens`], for the text of a file called `name`. Also writes
/// the project's resolver file, when that has to list the new one.
pub fn import_text(
    name: &str,
    text: &str,
    project_root: &Path,
) -> Result<ImportReport, ImportError> {
    let (doc, skipped) = convert(name, text)?;
    let mut set = TokenSet::default();
    let count = set
        .add_document(&doc, Path::new(name))
        .map_err(|e| ImportError::Invalid(e.to_string()))?;
    let written = imported_file(name, project_root);
    std::fs::create_dir_all(project_root.join("tokens"))?;
    std::fs::write(&written, to_canonical_json(&doc))?;
    let listed_in = list_in_resolver(project_root, &written)?;
    Ok(ImportReport {
        written,
        tokens: count,
        skipped,
        listed_in,
    })
}

/// The name an imported file's tokens are saved under, without its extension.
pub(crate) fn stem(name: &str) -> &str {
    name.trim_end_matches(".json")
        .trim_end_matches(".tokens")
        .trim_end_matches(".css")
}

/// The tokens in a file's text as a DTCG document, and what in it could not be
/// converted or used, with the reason. `name` tells CSS from DTCG JSON.
pub(crate) fn convert(name: &str, text: &str) -> Result<(Json, Vec<String>), ImportError> {
    if name.ends_with(".css") {
        let (mut doc, skipped) = css_to_dtcg(text);
        if text.contains("@theme") {
            tailwind_scopes(&mut doc);
        }
        return Ok((doc, skipped));
    }
    let mut doc: Json =
        serde_json::from_str(text).map_err(|e| ImportError::Invalid(format!("{name}: {e}")))?;
    if !has_key(&doc, "$value") {
        let older = has_key(&doc, "value");
        return Err(ImportError::Invalid(format!(
            "{name}: {}. See {GUIDE}",
            match older {
                true =>
                    "this looks like Style Dictionary's older format, with `value` where DTCG has `$value`; convert it to DTCG first",
                false => "this is not DTCG token JSON: nothing in it has a `$value`",
            }
        )));
    }
    figma_scopes(&mut doc);
    let skipped = drop_unusable(&mut doc, name)?;
    Ok((doc, skipped))
}

/// What to do about a design system that has no file Screens can import.
const GUIDE: &str = "https://github.com/mikepaggi/Screens/blob/main/docs/importing-tokens.md";

/// Whether an object in a document, outside of lists, has a key.
fn has_key(doc: &Json, key: &str) -> bool {
    doc.as_object()
        .is_some_and(|o| o.contains_key(key) || o.values().any(|v| has_key(v, key)))
}

/// Takes out the tokens whose value Screens can't read, and those that refer to
/// one, and says why. Fails when none are left.
fn drop_unusable(doc: &mut Json, name: &str) -> Result<Vec<String>, ImportError> {
    let mut set = TokenSet::default();
    set.add_document(doc, Path::new(name))
        .map_err(|e| ImportError::Invalid(e.to_string()))?;
    let mut why: BTreeMap<String, String> = set
        .tokens
        .keys()
        .filter_map(|path| Some((path.clone(), set.unusable(path)?)))
        .collect();
    // Until no token refers to one that is gone.
    loop {
        let more: Vec<_> = set
            .tokens
            .values()
            .filter(|t| !why.contains_key(&t.path))
            .filter_map(|t| {
                let gone = aliases(&t.value)
                    .into_iter()
                    .find(|a| why.contains_key(*a))?;
                Some((
                    t.path.clone(),
                    format!("refers to `{gone}`, which was skipped"),
                ))
            })
            .collect();
        if more.is_empty() {
            break;
        }
        why.extend(more);
    }
    let skipped: Vec<String> = why
        .iter()
        .map(|(p, reason)| format!("{p}: {reason}"))
        .collect();
    if let Some(first) = skipped.first()
        && skipped.len() == set.tokens.len()
    {
        return Err(ImportError::Invalid(format!(
            "{name}: none of its tokens can be used. The first is {first}. See {GUIDE}"
        )));
    }
    for path in why.keys() {
        let (group, last) = path.rsplit_once('.').unwrap_or(("", path));
        let group = group
            .split('.')
            .filter(|g| !g.is_empty())
            .try_fold(&mut *doc, |v, name| v.get_mut(name));
        if let Some(Json::Object(group)) = group {
            group.shift_remove(last);
        }
    }
    Ok(skipped)
}

/// With token collections, only files the resolver names load. Adds `file` to
/// its set of shared tokens: the last one before any collection, so that modes
/// still apply on top. Without such a set nothing changes, and validation
/// warns that the file is not used.
fn list_in_resolver(root: &Path, file: &Path) -> Result<Option<PathBuf>, ImportError> {
    let project = Project::open(root).map_err(|e| ImportError::Invalid(e.to_string()))?;
    let file = rel(root, file);
    let Some(resolver) = &project.modes.file else {
        return Ok(None);
    };
    if !project
        .load_diagnostics
        .iter()
        .any(|d| d.code == "token-unlisted" && d.file.as_ref() == Some(&file))
    {
        return Ok(None);
    }
    let path = root.join(resolver);
    // Validation says that the file is not used.
    if !project.is_own(&path) {
        return Ok(None);
    }
    let mut doc: Json = serde_json::from_str(&std::fs::read_to_string(&path)?)
        .map_err(|e| ImportError::Invalid(format!("{resolver}: {e}")))?;
    let set = doc["resolutionOrder"]
        .as_array()
        .into_iter()
        .flatten()
        .map_while(|entry| entry["$ref"].as_str()?.strip_prefix("#/sets/"))
        .last()
        .map(|name| format!("/sets/{name}/sources"));
    // Both are in the project; the resolver's folder may be any of its own.
    let up = "../".repeat(resolver.matches('/').count());
    let reference = match resolver.rsplit_once('/') {
        Some((dir, _)) => file
            .strip_prefix(&format!("{dir}/"))
            .map_or(format!("{up}{file}"), str::to_owned),
        None => file,
    };
    let Some(sources) = set
        .and_then(|s| doc.pointer_mut(&s))
        .and_then(Json::as_array_mut)
    else {
        return Ok(None);
    };
    sources.push(json!({ "$ref": reference }));
    std::fs::write(&path, to_canonical_json(&doc))?;
    Ok(Some(path))
}

/// Adds Screens scopes to every token that has Figma variable scopes and no
/// Screens scopes yet. Figma's own data stays, as DTCG requires. Exports put
/// it under `com.figma.scopes` or `com.figma` → `scopes`.
pub fn figma_scopes(doc: &mut Json) {
    let Json::Object(obj) = doc else { return };
    if obj.contains_key("$value") {
        let ext = obj.get("$extensions");
        if ext.and_then(|e| e.get(SCOPES_KEY)).is_some() {
            return;
        }
        let figma = ext
            .and_then(|e| {
                e.get("com.figma.scopes")
                    .or_else(|| e.get("com.figma")?.get("scopes"))
            })
            .and_then(Json::as_array);
        let Some(figma) = figma else { return };
        let figma: Vec<&str> = figma.iter().filter_map(Json::as_str).collect();
        if figma.contains(&"ALL_SCOPES") {
            return;
        }
        let ours: Vec<&str> = SCOPES
            .iter()
            .filter(|s| s.figma.iter().any(|f| figma.contains(f)))
            .map(|s| s.name)
            .collect();
        if let Some(Json::Object(ext)) = obj.get_mut("$extensions") {
            ext.insert(SCOPES_KEY.into(), json!(ours));
        }
        return;
    }
    for (key, child) in obj.iter_mut() {
        if !key.starts_with('$') || key == ROOT {
            figma_scopes(child);
        }
    }
}

/// Tailwind v4 theme namespaces, and the scopes their tokens are for.
/// Colors (`--color-*`) suit every color field, so they need none.
const TAILWIND: &[(&str, &[&str])] = &[
    ("spacing", &["gap", "padding", "size"]),
    ("radius", &["radius"]),
    ("container", &["size"]),
    ("text", &["fontSize"]),
    ("leading", &["lineHeight"]),
    ("breakpoint", &[]),
];

/// Scopes a Tailwind `@theme`'s groups by namespace. A group whose tokens
/// don't all have the namespace's type is left alone: `--text-*` could be
/// colors in a theme of someone's own.
pub fn tailwind_scopes(doc: &mut Json) {
    fn kinds(v: &Json, out: &mut Vec<String>) {
        match v.get("$value") {
            Some(_) => out.push(
                v.get("$type")
                    .and_then(Json::as_str)
                    .unwrap_or("")
                    .to_owned(),
            ),
            None => v
                .as_object()
                .into_iter()
                .flatten()
                .for_each(|(_, c)| kinds(c, out)),
        }
    }
    /// `--text-xl--line-height` and the like sit among the font sizes, and are
    /// numbers for other fields.
    fn scope_numbers(group: &mut Map<String, Json>, path: &[&str]) {
        for (key, child) in group.iter_mut() {
            let path = [path, &[key.as_str()]].concat();
            match child {
                Json::Object(token) if token.get("$type").is_some_and(|t| t == "number") => {
                    let scopes: &[&str] = match path.ends_with(&["line", "height"]) {
                        true => &["lineHeight"],
                        false => &[],
                    };
                    token.insert("$extensions".into(), json!({ SCOPES_KEY: scopes }));
                }
                Json::Object(group) => scope_numbers(group, &path),
                _ => {}
            }
        }
    }
    let Json::Object(root) = doc else { return };
    for (namespace, scopes) in TAILWIND {
        let Some(Json::Object(group)) = root.get_mut(*namespace) else {
            continue;
        };
        let expected: Vec<&str> = SCOPES
            .iter()
            .filter(|s| scopes.contains(&s.name))
            .map(|s| s.kind)
            .chain((*namespace == "breakpoint").then_some("dimension"))
            .chain((*namespace == "text").then_some("number"))
            .collect();
        let mut found = Vec::new();
        kinds(&Json::Object(group.clone()), &mut found);
        if found.iter().any(|k| !expected.contains(&k.as_str())) {
            continue;
        }
        if *namespace == "text" {
            scope_numbers(group, &[]);
        }
        group.insert("$extensions".into(), json!({ SCOPES_KEY: scopes }));
    }
}

/// `--color-brand-primary: #0055ff;` becomes `color.brand.primary`.
pub fn css_to_dtcg(css: &str) -> (Json, Vec<String>) {
    let mut root = Map::new();
    let mut skipped = Vec::new();
    let without_comments = strip_css_comments(css);
    for decl in declarations(&without_comments) {
        let Some((name, value)) = decl.strip_prefix("--").and_then(|d| d.split_once(':')) else {
            continue;
        };
        let name = name.trim();
        let value = value.trim();
        let path: Vec<&str> = name.split('-').filter(|s| !s.is_empty()).collect();
        if path.is_empty() {
            continue;
        }
        // An escaped name such as `--space-0\.5`. Refusing it later would
        // refuse the whole file.
        if name.contains(['{', '}', '.', '\\']) {
            skipped.push(format!("--{name}: {value} (unsupported name)"));
            continue;
        }
        let token = if let Some(alias) = whole_reference(value) {
            json!({ "$value": format!("{{{}}}", alias.split('-').filter(|s| !s.is_empty()).collect::<Vec<_>>().join(".")) })
        } else if let Some(c) = SpaceColor::parse_css(value) {
            json!({ "$type": "color", "$value": dtcg_space_color(&c) })
        } else if let Some(px) = value
            .strip_suffix("px")
            .and_then(|v| v.trim().parse::<f64>().ok())
        {
            json!({ "$type": "dimension", "$value": { "value": px, "unit": "px" } })
        } else if let Some(rem) = value
            .strip_suffix("rem")
            .and_then(|v| v.trim().parse::<f64>().ok())
        {
            json!({ "$type": "dimension", "$value": { "value": rem, "unit": "rem" } })
        } else if let Ok(n) = value.parse::<f64>() {
            json!({ "$type": "number", "$value": n })
        } else {
            skipped.push(format!("--{name}: {value} (unsupported value)"));
            continue;
        };
        if let Err(conflict) = insert_path(&mut root, &path, token) {
            skipped.push(format!("--{name}: {conflict}"));
        }
    }
    point_aliases_at_roots(&mut root);
    (Json::Object(root), skipped)
}

/// The declarations in every block of a stylesheet, trimmed. A block's last one
/// may leave out its `;`, as minified CSS does. Selectors and at-rules are left
/// out. Strings and parentheses, as in `url(data:image/png;base64,…)`, don't end
/// a declaration.
fn declarations(css: &str) -> Vec<&str> {
    let bytes = css.as_bytes();
    let mut out = Vec::new();
    let (mut start, mut i, mut parens) = (0, 0, 0usize);
    let mut quote = None;
    while i < bytes.len() {
        let b = bytes[i];
        match (b, quote) {
            (b'\\', _) => i += 1,
            // CSS ends a string that isn't closed at the end of its line.
            (_, Some(q)) if b == q || b == b'\n' => quote = None,
            (_, Some(_)) => {}
            (b'"' | b'\'', None) => quote = Some(b),
            (b'(', None) => parens += 1,
            (b')', None) => parens = parens.saturating_sub(1),
            (b'{' | b'}' | b';', None) if parens == 0 => {
                // What comes before a `{` is a selector or an at-rule.
                if b != b'{' {
                    out.push(css[start..i].trim());
                }
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    out.push(css[start..].trim());
    out
}

/// The name in `var(--name)`, when that is the whole value and has no fallback.
fn whole_reference(value: &str) -> Option<&str> {
    let name = value
        .strip_prefix("var(")?
        .strip_suffix(')')?
        .trim()
        .strip_prefix("--")?;
    (!name.contains(|c: char| c.is_whitespace() || r"(),.{}\".contains(c))).then_some(name)
}

/// A DTCG color value in the space it was written in, with the sRGB `hex`
/// fallback the spec allows (gamut-mapped when the color is wider than sRGB).
pub fn dtcg_space_color(c: &SpaceColor) -> Json {
    if c.space == ColorSpace::Srgb {
        return dtcg_color(c.to_color());
    }
    let r = |v: f64| (v * 100000.0).round() / 100000.0;
    let hex = Color {
        a: 1.0,
        ..c.to_color()
    }
    .to_hex();
    let mut obj =
        json!({ "colorSpace": c.space.id(), "components": c.components.map(r), "hex": hex });
    if c.alpha < 1.0 {
        obj["alpha"] = json!(r(c.alpha));
    }
    obj
}

pub fn dtcg_color(c: Color) -> Json {
    let r4 = |v: f32| (v as f64 * 10000.0).round() / 10000.0;
    let mut obj = json!({ "colorSpace": "srgb", "components": [r4(c.r), r4(c.g), r4(c.b)], "hex": Color { a: 1.0, ..c }.to_hex() });
    if c.a < 1.0 {
        obj["alpha"] = json!(r4(c.a));
    }
    obj
}

/// Adds a token at `path`. A name that is also the start of others, such as
/// `--color-text` beside `--color-text-muted`, is its group's own token, in
/// whichever order they come.
fn insert_path(root: &mut Map<String, Json>, path: &[&str], token: Json) -> Result<(), String> {
    let (last, groups) = path.split_last().unwrap();
    let mut cur = root;
    for g in groups {
        let entry = cur
            .entry(g.to_string())
            .or_insert_with(|| Json::Object(Map::new()));
        if entry.get("$value").is_some() {
            *entry = json!({ ROOT: entry.take() });
        }
        cur = entry.as_object_mut().expect("only objects are added");
    }
    let (group, name) = match cur.get(*last) {
        Some(there) if there.get("$value").is_none() => {
            let group = cur.get_mut(*last).and_then(Json::as_object_mut);
            (group.expect("only objects are added"), ROOT)
        }
        _ => (cur, *last),
    };
    if group.contains_key(name) {
        return Err(format!("`{last}` is defined twice"));
    }
    group.insert(name.to_owned(), token);
    Ok(())
}

/// Points every alias to a name that turned out to be a group at the group's
/// own token. Run once all of them are in.
fn point_aliases_at_roots(doc: &mut Map<String, Json>) {
    fn walk(v: &mut Json, names: &Json) {
        let Json::Object(obj) = v else { return };
        for (key, child) in obj.iter_mut() {
            match child {
                Json::String(alias) if key == "$value" => {
                    let Some(path) = token_ref(alias) else {
                        continue;
                    };
                    let there = path.split('.').try_fold(names, |v, name| v.get(name));
                    if there.is_some_and(|t| t.get(ROOT).is_some()) {
                        *alias = format!("{{{path}.{ROOT}}}");
                    }
                }
                _ => walk(child, names),
            }
        }
    }
    let names = Json::Object(doc.clone());
    for child in doc.values_mut() {
        walk(child, &names);
    }
}

pub(crate) fn strip_css_comments(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        match rest[start..].find("*/") {
            Some(end) => rest = &rest[start + end + 2..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_css_custom_properties() {
        let (doc, skipped) = css_to_dtcg(
            ":root {\n  /* brand */\n  --color-brand: #0055ff;\n  --color-text: var(--color-brand);\n  --space-md: 16px;\n  --shadow: 0 1px 2px black;\n}",
        );
        let mut set = TokenSet::default();
        set.add_document(&doc, Path::new("x.css")).unwrap();
        assert_eq!(set.color("color.text").unwrap().to_hex(), "#0055ff");
        assert_eq!(set.dimension("space.md").unwrap(), 16.0);
        assert_eq!(skipped.len(), 1, "{skipped:?}");
    }

    #[test]
    fn only_a_whole_reference_is_an_alias() {
        let (doc, skipped) = css_to_dtcg(
            ":root { --a: 1px; --link: var( --a ); --border: var(--a) solid var(--a); --fallback: var(--a, 2px); }",
        );
        assert_eq!(doc["link"]["$value"], "{a}");
        assert!(doc.get("border").is_none() && doc.get("fallback").is_none());
        assert_eq!(
            skipped,
            [
                "--border: var(--a) solid var(--a) (unsupported value)",
                "--fallback: var(--a, 2px) (unsupported value)",
            ]
        );
    }

    #[test]
    fn minified_css_keeps_the_ends_of_blocks() {
        let (doc, skipped) =
            css_to_dtcg(".x{--a:1px}:root{--b:#111;--c:2px}@media print{:root{--d:3px}}.y{--e:4px");
        assert!(skipped.is_empty(), "{skipped:?}");
        for (name, px) in [("a", 1.0), ("c", 2.0), ("d", 3.0), ("e", 4.0)] {
            assert_eq!(doc[name]["$value"]["value"], px, "{name}");
        }
        assert_eq!(doc["b"]["$value"]["hex"], "#111111");
    }

    #[test]
    fn only_definitions_are_read_from_css() {
        let (doc, skipped) = css_to_dtcg(
            "@property --p { syntax: '<length>'; inherits: false; }\n.block--big:hover { color: var(--used,#1d70b8); margin: 0 }\n.a\\{b { --real: 1px }",
        );
        assert!(skipped.is_empty(), "{skipped:?}");
        assert_eq!(
            doc.as_object().unwrap().keys().collect::<Vec<_>>(),
            ["real"]
        );
    }

    #[test]
    fn a_name_that_others_start_with_is_kept() {
        // In either order, and for aliases before and after.
        let (doc, skipped) = css_to_dtcg(
            ":root { --link: var(--color-text); --color-text: #111; --color-text-muted: #444; --color-bg-deep-er: #222; --color-bg: #fff; --page: var(--color-bg); --color-bg: #000; }",
        );
        assert_eq!(skipped, ["--color-bg: `bg` is defined twice"]);
        let mut set = TokenSet::default();
        set.add_document(&doc, Path::new("x.css")).unwrap();
        for (path, hex) in [
            ("color.text.$root", "#111111"),
            ("color.text.muted", "#444444"),
            ("color.bg.$root", "#ffffff"),
            ("color.bg.deep.er", "#222222"),
            ("link", "#111111"),
            ("page", "#ffffff"),
        ] {
            assert_eq!(set.color(path).unwrap().to_hex(), hex, "{path}");
        }
    }

    #[test]
    fn tailwind_text_sizes_keep_their_scope_beside_line_heights() {
        let (doc, skipped) = convert(
            "tw.css",
            "@theme { --text-5xl: 3rem; --text-5xl--line-height: 1; --text-5xl--font-weight: 600; --radius: 4px; --radius-md: 6px; }",
        )
        .unwrap();
        assert!(skipped.is_empty(), "{skipped:?}");
        let mut set = TokenSet::default();
        set.add_document(&doc, Path::new("tw.css")).unwrap();
        assert_eq!(set.fields_for("text.5xl.$root"), ["style.fontSize"]);
        assert_eq!(set.fields_for("text.5xl.line.height"), ["style.lineHeight"]);
        assert!(set.fields_for("text.5xl.font.weight").is_empty());
        assert_eq!(set.fields_for("radius.$root"), ["radius"]);
    }

    #[test]
    fn a_name_tokens_cannot_have_skips_only_itself() {
        let (doc, skipped) =
            css_to_dtcg(":root { --space-0\\.5: 2px; --space-1: 4px; --gap: var(--space-0\\.5); }");
        assert_eq!(
            skipped,
            [
                "--space-0\\.5: 2px (unsupported name)",
                "--gap: var(--space-0\\.5) (unsupported value)"
            ]
        );
        let mut set = TokenSet::default();
        set.add_document(&doc, Path::new("x.css")).unwrap();
        assert_eq!(set.dimension("space.1").unwrap(), 4.0);
    }

    #[test]
    fn css_strings_and_urls_do_not_end_a_value() {
        let (doc, skipped) = css_to_dtcg(
            ":root{--icon:url(data:image/png;base64,AA==);--quote:\"};{\";--after:1px}",
        );
        assert_eq!(
            doc.as_object().unwrap().keys().collect::<Vec<_>>(),
            ["after"]
        );
        assert_eq!(
            skipped,
            [
                "--icon: url(data:image/png;base64,AA==) (unsupported value)",
                "--quote: \"};{\" (unsupported value)",
            ]
        );
    }

    fn import(doc: Json) -> Result<(Json, Vec<String>), String> {
        convert("ds.json", &doc.to_string()).map_err(|e| e.to_string())
    }

    #[test]
    fn json_that_is_not_dtcg_says_what_to_do() {
        let older = import(json!({ "color": { "ink": { "value": "#111", "type": "color" } } }));
        let older = older.unwrap_err();
        assert!(
            older.contains("older format") && older.contains("importing-tokens.md"),
            "{older}"
        );
        for other in [
            json!({ "color-ink": "#111" }),
            json!({ "Button": { "global": ["colorText"] } }),
            json!({ "props": [{ "name": "blue", "value": "#00f" }] }),
            json!([]),
        ] {
            let e = import(other).unwrap_err();
            assert!(
                e.contains("not DTCG") && e.contains("importing-tokens.md"),
                "{e}"
            );
        }
    }

    #[test]
    fn tokens_that_cannot_be_used_are_skipped_with_a_reason() {
        let (doc, skipped) = import(json!({
            "color": {
                "ink": { "$value": { "light": "#111", "dark": "#eee" } },
                "text": { "$type": "color", "$value": "{color.ink}" },
                "link": { "$value": "{color.text}" },
                "bad": { "$type": "color", "$value": "blurple" },
                "page": { "$type": "color", "$value": "#fff" }
            },
            "shadow": {
                "$type": "shadow",
                "md": { "$value": { "color": "#000", "offsetX": "0px", "offsetY": "1px", "blur": "2px", "spread": "0px" } },
                "modes": { "$value": { "light": "none", "dark": "none" } }
            },
            "ease": { "$type": "cubicBezier", "$value": [0, 0, 1, 1] },
            "own": { "$type": "acme-thing", "$value": { "a": 1 } },
            "font": { "$value": "Inter, sans-serif" },
            "body": { "$type": "typography", "$value": { "fontSize": "{size.elsewhere}" } }
        }))
        .unwrap();
        let modes = "has a value for each of light, dark, and a token has one; put each mode's in a file of its own";
        assert_eq!(
            skipped,
            [
                "color.bad: `blurple` is not a CSS color".to_owned(),
                format!("color.ink: {modes}"),
                "color.link: refers to `color.text`, which was skipped".into(),
                "color.text: refers to `color.ink`, which was skipped".into(),
                format!("shadow.modes: {modes}"),
            ]
        );
        let mut set = TokenSet::default();
        set.add_document(&doc, Path::new("x")).unwrap();
        assert_eq!(
            set.tokens.keys().collect::<Vec<_>>(),
            ["body", "color.page", "ease", "font", "own", "shadow.md"]
        );
    }

    #[test]
    fn a_file_with_no_token_to_use_is_refused() {
        let e =
            import(json!({ "a": { "$value": { "light": "#111", "dark": "#eee" } } })).unwrap_err();
        assert!(
            e.contains("none of its tokens") && e.contains("light, dark"),
            "{e}"
        );
    }

    #[test]
    fn modern_css_colors_keep_their_space() {
        // Tailwind v4 writes its palette in OKLCH.
        let (doc, skipped) = css_to_dtcg(
            "@theme { --color-red-500: oklch(63.7% 0.237 25.331); --color-p3: color(display-p3 1 0 0 / 50%); --color-rgb: rgb(0 85 255); }",
        );
        assert!(skipped.is_empty(), "{skipped:?}");
        let red = &doc["color"]["red"]["500"]["$value"];
        assert_eq!(red["colorSpace"], "oklch");
        assert_eq!(red["components"], json!([0.637, 0.237, 25.331]));
        assert_eq!(red["hex"], "#fb2c36");
        let p3 = &doc["color"]["p3"]["$value"];
        assert_eq!(p3["colorSpace"], "display-p3");
        assert_eq!(p3["alpha"], 0.5);
        assert_eq!(doc["color"]["rgb"]["$value"]["hex"], "#0055ff");
        let mut set = TokenSet::default();
        set.add_document(&doc, Path::new("tw.css")).unwrap();
        assert!(
            !set.space_color("color.p3")
                .unwrap()
                .in_gamut(ColorSpace::Srgb)
        );
    }

    #[test]
    fn figma_scopes_become_screens_scopes() {
        let mut doc = json!({
            "radius": { "$type": "dimension", "md": { "$value": { "value": 8, "unit": "px" },
                "$extensions": { "com.figma.scopes": ["CORNER_RADIUS"] } } },
            "gap": { "$type": "dimension", "md": { "$value": { "value": 8, "unit": "px" },
                "$extensions": { "com.figma": { "scopes": ["GAP"], "variableId": "v1" } } } },
            "any": { "$type": "color", "$value": "#000000",
                "$extensions": { "com.figma.scopes": ["ALL_SCOPES"] } },
            "hidden": { "$type": "color", "$value": "#000000",
                "$extensions": { "com.figma.scopes": [] } },
            "own": { "$type": "color", "$value": "#000000",
                "$extensions": { "com.figma.scopes": ["TEXT_FILL"], SCOPES_KEY: ["fill"] } }
        });
        figma_scopes(&mut doc);
        let mut set = TokenSet::default();
        set.add_document(&doc, Path::new("figma.tokens.json"))
            .unwrap();
        let scopes = |p: &str| set.get(p).unwrap().scopes.clone();
        assert_eq!(scopes("radius.md"), Some(vec!["radius".into()]));
        assert_eq!(scopes("gap.md"), Some(vec!["gap".into(), "padding".into()]));
        assert_eq!(scopes("any"), None);
        assert_eq!(scopes("hidden"), Some(vec![]));
        assert_eq!(scopes("own"), Some(vec!["fill".into()]));
        // Figma's own data is kept.
        assert_eq!(
            doc["gap"]["md"]["$extensions"]["com.figma"]["variableId"],
            "v1"
        );
    }

    #[test]
    fn tailwind_namespaces_become_scopes() {
        let (mut doc, _) = css_to_dtcg(
            "@theme { --radius-md: 0.375rem; --spacing-4: 1rem; --color-red-500: #f00; --text-brand: #00f; }",
        );
        tailwind_scopes(&mut doc);
        let mut set = TokenSet::default();
        set.add_document(&doc, Path::new("tw.css")).unwrap();
        assert_eq!(set.fields_for("radius.md"), ["radius"]);
        assert_eq!(
            set.fields_for("spacing.4"),
            ["layout.gap", "layout.padding", "width", "height"]
        );
        assert_eq!(set.get("color.red.500").unwrap().scopes, None);
        // Colors under `text` aren't font sizes.
        assert_eq!(set.get("text.brand").unwrap().scopes, None);
    }

    #[test]
    fn tailwind_breakpoints_become_breakpoint_tokens() {
        let (doc, _) = css_to_dtcg("@theme { --breakpoint-md: 48rem; --breakpoint-lg: 1024px; }");
        let mut set = TokenSet::default();
        set.add_document(&doc, Path::new("tw.css")).unwrap();
        assert_eq!(set.dimension("breakpoint.md").unwrap(), 768.0);
        assert_eq!(set.dimension("breakpoint.lg").unwrap(), 1024.0);
    }
}
