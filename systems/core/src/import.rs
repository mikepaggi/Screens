//! Convert CSS custom properties, DTCG and legacy Style Dictionary JSON
//! into token documents. Conversion never reads a project or writes files.
use crate::color::Color;
use crate::colorspace::{ColorSpace, SpaceColor};
use crate::modes::aliases;
use crate::tokens::{ROOT, SCOPES, SCOPES_KEY, TokenSet};
use serde_json::{Map, Value as Json, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

mod css;
mod dark_files;
mod missing;
mod older;
use css::css_files_to_dtcg;
pub use css::{Converted, css_to_dtcg, strip_css_comments};
pub use dark_files::{DarkValues, NO_CHANGE, dark_values};
pub use missing::{drop_missing, paths};
pub use older::looks_like_tokens;

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct ConversionError(pub String);

/// A file to import.
#[derive(Clone, Debug)]
pub struct Source {
    pub name: String,
    pub text: String,
    /// Where it is, unless someone gave only its text.
    pub path: Option<PathBuf>,
    /// Its values are those of the dark theme.
    pub dark: bool,
}

pub fn is_css(name: &str) -> bool {
    name.ends_with(".css")
}

/// Convert light sources and optional dark JSON sources in memory.
/// CSS references may point at tokens already present in the destination.
/// The source name selects the parser. Paths are only used for reporting.
pub fn convert_sources(
    sources: &[Source],
    known: &BTreeSet<String>,
) -> Result<Converted, ConversionError> {
    if sources.is_empty() {
        return Err(ConversionError("no file to import".into()));
    }
    let mut converted = if sources.iter().any(|s| s.dark) {
        let (dark, light): (Vec<_>, Vec<_>) = sources.iter().cloned().partition(|s| s.dark);
        convert_parts(&light, &dark)?
    } else {
        convert_parts(sources, &[])?
    };
    if is_css(&sources[0].name) {
        drop_missing(&mut [&mut converted], known);
    }
    Ok(converted)
}

/// Convert pre-grouped sources before checking references against a destination.
/// Call [drop_missing] once all CSS inputs and existing paths are known.
pub fn convert_parts(light: &[Source], dark: &[Source]) -> Result<Converted, ConversionError> {
    match (light, dark) {
        ([], _) => Err(ConversionError(
            "a dark theme needs the light files too, to change their values".into(),
        )),
        ([one], []) => convert(&one.name, &one.text),
        (several, []) => convert_together(several),
        _ => dark_files::convert_themes(light, dark),
    }
}

/// Adds the values that are the same in both themes to the dark ones, for the
/// tokens in `has_dark`. Otherwise the project's dark value would stay.
pub fn keep_same(
    converted: &mut Converted,
    has_dark: &BTreeSet<String>,
) -> Result<(), ConversionError> {
    let light = token_set(&converted.doc, "the light theme")?;
    for (path, from) in &converted.same {
        // Some of them can have been skipped since.
        let Some(token) = light.get(path).filter(|_| has_dark.contains(path)) else {
            continue;
        };
        let mut value = Map::new();
        if let Some(kind) = &token.kind {
            value.insert("$type".into(), kind.clone().into());
        }
        value.insert("$value".into(), token.value.clone());
        let empty = || Json::Object(Map::new());
        let mut at = converted.dark.get_or_insert_with(empty);
        for name in path.split('.') {
            let group = at.as_object_mut().expect("groups are objects");
            at = group.entry(name).or_insert_with(empty);
        }
        *at = value.into();
        if let Some(from) = from.as_ref().filter(|f| !converted.dark_from.contains(f)) {
            converted.dark_from.push(from.clone());
        }
    }
    Ok(())
}

/// The tokens in a file's text as a DTCG document, and what in it could not be
/// converted or used, with the reason. `name` tells CSS from DTCG JSON.
pub fn convert(name: &str, text: &str) -> Result<Converted, ConversionError> {
    if is_css(name) {
        return Ok(convert_css(&[text]));
    }
    let (doc, gone) = read_json(name, text)?;
    finish(doc, gone, name, "")
}

fn convert_css(files: &[&str]) -> Converted {
    let mut css = css_files_to_dtcg(files);
    if files.iter().any(|text| text.contains("@theme")) {
        tailwind_scopes(&mut css.doc);
    }
    css
}

/// A JSON file's tokens as DTCG, and those that could not be converted, with
/// the reason.
fn read_json(name: &str, text: &str) -> Result<(Json, Vec<(String, String)>), ConversionError> {
    let doc: Json =
        serde_json::from_str(text).map_err(|e| ConversionError(format!("{name}: {e}")))?;
    if has_key(&doc, "$value") {
        return Ok((doc, Vec::new()));
    }
    let (converted, gone) = older::to_dtcg(&doc);
    if converted == json!({}) && gone.is_empty() {
        return Err(ConversionError(format!(
            "{name}: this is not token JSON: nothing in it has a `$value`, or a `value` as in Style Dictionary's older format. See {GUIDE}"
        )));
    }
    Ok((converted, gone))
}

/// `theme` is for the reasons, such as ` (dark)`.
fn finish(
    mut doc: Json,
    gone: Vec<(String, String)>,
    name: &str,
    theme: &str,
) -> Result<Converted, ConversionError> {
    figma_scopes(&mut doc);
    let why = drop_unusable(&mut doc, gone, name)?;
    let skipped = why
        .iter()
        .map(|(path, reason)| format!("{path}{theme}: {reason}"));
    Ok(Converted {
        doc,
        skipped: skipped.collect(),
        gone: why.into_keys().collect(),
        ..Converted::default()
    })
}

/// Like [`convert`], for the files of one design system. Where two have the
/// same token, the first one counts.
pub fn convert_together(sources: &[Source]) -> Result<Converted, ConversionError> {
    if sources.iter().all(|s| is_css(&s.name)) {
        let files: Vec<&str> = sources.iter().map(|s| s.text.as_str()).collect();
        return Ok(convert_css(&files));
    }
    let (doc, gone, twice) = merged(sources)?;
    let mut converted = finish(doc, gone, "these files", "")?;
    converted.skipped.extend(twice);
    Ok(converted)
}

/// The tokens of JSON files in one document, those that could not be converted,
/// and what more than one file has.
#[allow(clippy::type_complexity)]
fn merged(
    sources: &[Source],
) -> Result<(Json, Vec<(String, String)>, Vec<String>), ConversionError> {
    let mut all = Map::new();
    let (mut gone, mut twice) = (Vec::new(), Vec::new());
    let mut clashed = Vec::new();
    for (i, Source { name, text, .. }) in sources.iter().enumerate() {
        if is_css(name) {
            return Err(ConversionError(format!(
                "{name}: CSS and JSON files can't be imported together"
            )));
        }
        let (mut doc, not_converted) = read_json(name, text)?;
        types_on_tokens(&mut doc, None);
        gone.extend(not_converted);
        if let Json::Object(doc) = doc {
            let before = twice.len();
            merge(&mut all, doc, "", name, &mut twice);
            if twice.len() > before {
                clashed.push(i);
            }
        }
    }
    if let Some(advice) = dark_files::advice(sources, &clashed) {
        twice.insert(0, advice);
    }
    Ok((Json::Object(all), gone, twice))
}

/// Parse a converted document for inspection or resolution.
pub fn token_set(doc: &Json, name: &str) -> Result<TokenSet, ConversionError> {
    let mut set = TokenSet::default();
    set.add_document(doc, Path::new(name))
        .map_err(|e| ConversionError(e.to_string()))?;
    Ok(set)
}

/// Moves a group's `$type` to its tokens, as another file can have the same
/// group with other types.
fn types_on_tokens(v: &mut Json, inherited: Option<&Json>) {
    let Json::Object(obj) = v else { return };
    if obj.contains_key("$value") {
        if let Some(kind) = inherited {
            obj.entry("$type").or_insert_with(|| kind.clone());
        }
        return;
    }
    let own = obj.shift_remove("$type");
    let kind = own.as_ref().or(inherited);
    for (_, child) in obj
        .iter_mut()
        .filter(|(k, _)| !k.starts_with('$') || *k == ROOT)
    {
        types_on_tokens(child, kind);
    }
}

fn merge(
    into: &mut Map<String, Json>,
    from: Map<String, Json>,
    prefix: &str,
    file: &str,
    skipped: &mut Vec<String>,
) {
    let is_token = |v: &Json| v.get("$value").is_some();
    for (key, new) in from {
        let path = format!("{prefix}{key}");
        match into.get_mut(&key) {
            None => {
                into.insert(key, new);
            }
            Some(there) if *there == new => {}
            Some(_) if key.starts_with('$') && key != ROOT => {}
            Some(Json::Object(there)) if !there.contains_key("$value") && !is_token(&new) => {
                if let Json::Object(new) = new {
                    merge(there, new, &format!("{path}."), file, skipped);
                }
            }
            Some(there) => skipped.push(match is_token(there) == is_token(&new) {
                true => format!("{path}: {file} has another value; the first file's is used"),
                false => format!("{path}: is both a token and a group; {file}'s is left out"),
            }),
        }
    }
}

/// What to do about a design system that has no file Screens can import.
pub const GUIDE: &str = "https://github.com/mikepaggi/Screens/blob/main/docs/importing-tokens.md";

/// Whether an object in a document, outside of lists, has a key.
fn has_key(doc: &Json, key: &str) -> bool {
    doc.as_object()
        .is_some_and(|o| o.contains_key(key) || o.values().any(|v| has_key(v, key)))
}

/// Takes out the tokens whose value Screens can't read, and those that refer to
/// one or to one that is `gone` already, and says why. Fails when none are left.
fn drop_unusable(
    doc: &mut Json,
    gone: Vec<(String, String)>,
    name: &str,
) -> Result<BTreeMap<String, String>, ConversionError> {
    let set = token_set(doc, name)?;
    let mut why: BTreeMap<String, String> = set
        .tokens
        .keys()
        .filter_map(|path| Some((path.clone(), set.unusable(path)?)))
        .collect();
    for (path, reason) in gone {
        if !set.tokens.contains_key(&path) {
            why.insert(path, reason);
        }
    }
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
    if let Some((first, reason)) = why.first_key_value()
        && set.tokens.keys().all(|path| why.contains_key(path))
    {
        return Err(ConversionError(format!(
            "{name}: none of its tokens can be used. The first is {first}: {reason}. See {GUIDE}"
        )));
    }
    for path in why.keys() {
        take_out(doc, path);
    }
    Ok(why)
}

/// Removes a token from a document.
fn take_out(doc: &mut Json, path: &str) {
    let (group, last) = path.rsplit_once('.').unwrap_or(("", path));
    let group = group
        .split('.')
        .filter(|g| !g.is_empty())
        .try_fold(doc, |v, name| v.get_mut(name));
    if let Some(Json::Object(group)) = group {
        group.shift_remove(last);
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn css_to_dtcg(css: &str) -> (Json, Vec<String>) {
        let css = super::css_to_dtcg(css);
        (css.doc, css.skipped)
    }

    fn convert(name: &str, text: &str) -> Result<(Json, Vec<String>), ConversionError> {
        super::convert(name, text).map(|c| (c.doc, c.skipped))
    }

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
        assert_eq!(skipped, ["--color-bg: #000 (defined twice)"]);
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
        for other in [
            json!({ "color-ink": "#111" }),
            json!({ "Button": { "global": ["colorText"] } }),
            json!({ "props": [{ "name": "blue", "value": "#00f" }] }),
            json!([]),
        ] {
            let e = import(other).unwrap_err();
            assert!(
                e.contains("not token JSON") && e.contains("importing-tokens.md"),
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
            "fast": { "$type": "duration", "$value": "zippy" },
            "enter": { "$type": "transition", "$value": { "duration": "{fast}", "timingFunction": "{ease}" } },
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
                "enter: refers to `fast`, which was skipped".into(),
                "fast: `zippy` is not a duration".into(),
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
