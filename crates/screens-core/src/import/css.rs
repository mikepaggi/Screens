//! CSS custom properties as DTCG tokens, with the values they have in a dark
//! theme apart.

use super::dtcg_space_color;
use crate::colorspace::SpaceColor;
use crate::tokens::ROOT;
use serde_json::{Map, Value as Json, json};
use std::collections::{BTreeMap, BTreeSet};

/// What a file has, as tokens.
#[derive(Debug, Default)]
pub struct Converted {
    /// In the light theme, or in the only one there is.
    pub doc: Json,
    /// The tokens a dark theme changes, by the same paths.
    pub dark: Option<Json>,
    /// Where the dark values are from, such as `[data-theme=dark]`.
    pub dark_from: Vec<String>,
    /// The tokens that have the same value in the dark theme as in the light one,
    /// by path, with where that is from when `dark_from` doesn't have it. None
    /// when there is no dark theme.
    pub(super) same: BTreeMap<String, Option<String>>,
    /// What could not be converted, with the reason.
    pub skipped: Vec<String>,
    /// The paths that CSS variables would have had, if they weren't skipped.
    pub(super) gone: BTreeSet<String>,
}

/// What the blocks around a declaration say about when it applies.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Scope {
    /// To the whole page, whatever the theme.
    Page,
    Light,
    Dark,
    /// To one component, a wide screen, print…
    Part,
}

/// A value in the light theme and in the dark one, and where it is from.
struct Given<'a> {
    light: &'a str,
    dark: &'a str,
    from: String,
    /// Written as `light-dark()`.
    split: bool,
}

/// One property's first value in each scope.
#[derive(Default)]
struct Property<'a> {
    page: Option<Given<'a>>,
    light: Option<Given<'a>>,
    dark: Option<Given<'a>>,
    part: Option<Given<'a>>,
}

/// A property that can be a token: its name, the parts of its path, and its light
/// and dark tokens.
type Kept<'a> = (&'a str, Vec<&'a str>, Option<Json>, Option<Json>);

impl Property<'_> {
    /// Whether it says something about a dark theme. Beside a value for the light
    /// theme, the page's own is the dark one.
    fn has_dark(&self) -> bool {
        let mut given = [&self.page, &self.light, &self.part].into_iter().flatten();
        let beside_light = self.page.is_some() && self.light.is_some();
        self.dark.is_some() || beside_light || given.any(|g| g.split)
    }
}

/// `--color-brand-primary: #0055ff;` becomes `color.brand.primary`.
pub fn css_to_dtcg(css: &str) -> Converted {
    css_files_to_dtcg(&[css])
}

/// Like [`css_to_dtcg`], for the files of one design system. Where two have the
/// same variable, the first one counts.
pub(super) fn css_files_to_dtcg(files: &[&str]) -> Converted {
    let files: Vec<String> = files.iter().map(|css| strip_css_comments(css)).collect();
    let mut skipped = Vec::new();
    let mut order: Vec<&str> = Vec::new();
    let mut to_itself: Vec<&str> = Vec::new();
    let mut found: BTreeMap<&str, Property> = BTreeMap::new();
    for (blocks, decl) in files.iter().flat_map(|css| declarations(css)) {
        let Some((name, value)) = decl.strip_prefix("--").and_then(|d| d.split_once(':')) else {
            continue;
        };
        let (name, value) = (name.trim(), value.trim());
        if name.split('-').all(str::is_empty) {
            continue;
        }
        // An escaped name such as `--space-0\.5`. Refusing it later would
        // refuse the whole file.
        if name.contains(['{', '}', '.', '\\']) {
            skipped.push(format!("--{name}: {value} (unsupported name)"));
            continue;
        }
        // Tailwind's `@theme inline` often has these, with the real value in
        // another block, or set at run time. It must not hide a real value.
        if whole_reference(value) == Some(name) {
            skipped.push(format!("--{name}: {value} (refers to itself)"));
            to_itself.push(name);
            continue;
        }
        let scope = scope_of(&blocks);
        let property = found.entry(name).or_insert_with(|| {
            order.push(name);
            Property::default()
        });
        let slot = match scope {
            Scope::Page => &mut property.page,
            Scope::Light => &mut property.light,
            Scope::Dark => &mut property.dark,
            Scope::Part => &mut property.part,
        };
        let themes = light_dark(value);
        let (light, dark) = themes.unwrap_or((value, value));
        match slot {
            Some(first) if (first.light, first.dark) == (light, dark) => {}
            Some(_) if scope == Scope::Part => {
                skipped.push(format!(
                    "--{name}: {value} (only for `{}`)",
                    source(&blocks)
                ));
            }
            Some(_) => skipped.push(format!("--{name}: {value} (defined twice)")),
            None => {
                *slot = Some(Given {
                    light,
                    dark,
                    from: source(&blocks),
                    split: themes.is_some(),
                });
            }
        }
    }
    // A file for the dark theme alone has nothing to be the dark side of.
    let only_dark = found
        .values()
        .all(|p| p.page.is_none() && p.light.is_none());
    let mut converted = read(&order, &found, only_dark, skipped);
    let nowhere = to_itself.iter().filter(|name| !found.contains_key(*name));
    converted.gone.extend(nowhere.map(|name| path_of(name)));
    converted
}

fn read(
    order: &[&str],
    found: &BTreeMap<&str, Property>,
    only_dark: bool,
    mut skipped: Vec<String>,
) -> Converted {
    let mut dark_from: Vec<String> = Vec::new();
    // Every name, to see which of them are groups as well.
    let mut names = Map::new();
    let mut kept: Vec<Kept> = Vec::new();
    let mut stated: BTreeMap<&str, String> = BTreeMap::new();
    let has_dark = !only_dark && found.values().any(Property::has_dark);
    for name in order {
        let p = &found[name];
        let general = p.page.as_ref();
        if let (Some(_), Some(part)) = (general.or(p.light.as_ref()), &p.part) {
            skipped.push(format!(
                "--{name}: {} (only for `{}`)",
                part.light, part.from
            ));
        }
        let (light, dark) = match only_dark {
            true => (p.dark.as_ref().map(|g| (g.dark, g)), None),
            false => (
                p.light.as_ref().or(general).map(|g| (g.light, g)),
                p.dark.as_ref().or(general).map(|g| (g.dark, g)),
            ),
        };
        // A part's own property, when nothing more general has the name.
        let part = p.part.as_ref().filter(|_| light.is_none());
        let light = light.or(part.map(|g| (g.light, g)));
        let dark = dark.or(part.map(|g| (g.dark, g)));
        let mut convert = |value: &str, theme: &str| {
            let token = token(value);
            if token.is_none() {
                skipped.push(format!("--{name}{theme}: {value} (unsupported value)"));
            }
            token
        };
        let light_token = light.and_then(|(value, _)| convert(value, ""));
        let mut dark_token = match (light, dark) {
            // Without a light value to change, it isn't one theme's.
            (Some(_), _) if light_token.is_none() => None,
            (Some((l, _)), Some((d, _))) if l == d => None,
            (_, Some((d, _))) => convert(d, " (dark)"),
            _ => None,
        };
        let kind = |t: &Option<Json>| {
            let kind = t.as_ref()?.get("$type")?.as_str()?;
            Some(kind.to_owned())
        };
        if let (Some(l), Some(d)) = (kind(&light_token), kind(&dark_token))
            && l != d
        {
            skipped.push(format!(
                "--{name} (dark): is a {d}, and a {l} in the light theme"
            ));
            dark_token = None;
        }
        let same = match (light, dark) {
            (Some((l, _)), Some((d, _))) => l == d || dark_token == light_token,
            _ => false,
        };
        if dark_token == light_token {
            dark_token = None;
        }
        let Some(token) = light_token.as_ref().or(dark_token.as_ref()) else {
            continue;
        };
        let path: Vec<&str> = name.split('-').filter(|s| !s.is_empty()).collect();
        if let Err(conflict) = insert_path(&mut names, &path, token.clone()) {
            skipped.push(format!("--{name}: {conflict}"));
            continue;
        }
        if let Some((_, given)) = dark {
            let from = match given.split {
                true => "light-dark()",
                false => &given.from,
            };
            if dark_token.is_some() && !dark_from.iter().any(|f| f == from) {
                dark_from.push(from.to_owned());
            }
            if same && has_dark {
                stated.insert(name, from.to_owned());
            }
        }
        kept.push((name, path, light_token, dark_token));
    }
    let mut gone: BTreeSet<String> = found.keys().map(|name| path_of(name)).collect();
    for (_, path, ..) in &kept {
        gone.remove(&path.join("."));
    }
    let names = Json::Object(names);
    let (mut light, mut dark) = (Map::new(), Map::new());
    let mut same = BTreeMap::new();
    for (name, path, light_token, dark_token) in kept {
        if let Some(token) = light_token {
            let path = put(&mut light, &path, token, &names);
            if let Some(from) = stated.remove(name) {
                same.insert(path, Some(from));
            }
        }
        if let Some(token) = dark_token {
            put(&mut dark, &path, token, &names);
        }
    }
    Converted {
        doc: Json::Object(light),
        dark: (!dark.is_empty()).then_some(Json::Object(dark)),
        dark_from,
        same,
        skipped,
        gone,
    }
}

/// The path of a variable's token: `color.ink` for `color-ink`.
fn path_of(name: &str) -> String {
    let parts: Vec<&str> = name.split('-').filter(|s| !s.is_empty()).collect();
    parts.join(".")
}

/// A value as a token, or none when it can't be one.
fn token(value: &str) -> Option<Json> {
    let number = |unit: &str| value.strip_suffix(unit)?.trim().parse::<f64>().ok();
    Some(if let Some(alias) = whole_reference(value) {
        json!({ "$value": format!("{{{}}}", path_of(alias)) })
    } else if let Some(c) = SpaceColor::parse_css(value) {
        json!({ "$type": "color", "$value": dtcg_space_color(&c) })
    } else if let Some(px) = number("px") {
        json!({ "$type": "dimension", "$value": { "value": px, "unit": "px" } })
    } else if let Some(rem) = number("rem") {
        json!({ "$type": "dimension", "$value": { "value": rem, "unit": "rem" } })
    } else {
        json!({ "$type": "number", "$value": value.parse::<f64>().ok()? })
    })
}

/// The declarations in every block of a stylesheet, trimmed, with what comes
/// before each `{` around it. A block's last one may leave out its `;`, as
/// minified CSS does. Strings and parentheses, as in
/// `url(data:image/png;base64,…)`, don't end a declaration.
fn declarations(css: &str) -> Vec<(Vec<&str>, &str)> {
    let bytes = css.as_bytes();
    let mut out = Vec::new();
    let mut blocks = Vec::new();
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
                let text = css[start..i].trim();
                if b == b'{' {
                    blocks.push(text);
                } else {
                    if text.starts_with("--") {
                        out.push((blocks.clone(), text));
                    }
                    if b == b'}' {
                        blocks.pop();
                    }
                }
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    let text = css[start.min(css.len())..].trim();
    if text.starts_with("--") {
        out.push((blocks, text));
    }
    out
}

/// Two scopes that both have to be so.
fn both(a: Scope, b: Scope) -> Scope {
    match (a, b) {
        (Scope::Page, other) | (other, Scope::Page) => other,
        (a, b) if a == b => a,
        _ => Scope::Part,
    }
}

fn scope_of(blocks: &[&str]) -> Scope {
    let scopes = blocks.iter().map(|b| match b.strip_prefix('@') {
        Some(rule) => rule_scope(rule),
        None => list_scope(b),
    });
    scopes.fold(Scope::Page, both)
}

/// The scope of an at-rule such as `@media (prefers-color-scheme: dark)`.
fn rule_scope(rule: &str) -> Scope {
    let end = rule.find(|c: char| c.is_whitespace() || c == '(');
    let (name, rest) = rule.split_at(end.unwrap_or(rule.len()));
    let rest: String = rest
        .split_whitespace()
        .collect::<String>()
        .to_ascii_lowercase();
    match name {
        "layer" | "theme" => Scope::Page,
        "media" => match prefers(&rest) {
            Some("dark") => Scope::Dark,
            Some("light") => Scope::Light,
            _ => Scope::Part,
        },
        // Tailwind's.
        "variant" if rest == "dark" => Scope::Dark,
        _ => Scope::Part,
    }
}

/// The theme of a media query, without spaces, that asks for nothing else.
fn prefers(query: &str) -> Option<&str> {
    let query = query
        .strip_prefix("screenand")
        .or(query.strip_prefix("alland"))
        .unwrap_or(query);
    query
        .strip_prefix("(prefers-color-scheme:")?
        .strip_suffix(')')
}

/// The scope of a list of selectors. One for the whole page is enough.
fn list_scope(list: &str) -> Scope {
    let scopes: Vec<Scope> = split_commas(list).into_iter().map(selector_scope).collect();
    let has = |s| scopes.contains(&s);
    match (has(Scope::Light), has(Scope::Dark)) {
        _ if has(Scope::Page) => Scope::Page,
        (true, true) => Scope::Page,
        (true, false) => Scope::Light,
        (false, true) => Scope::Dark,
        _ => Scope::Part,
    }
}

/// The scope of one selector: `:root`, `.dark`, `:root[data-theme="dark"]`…
/// Anything it can't tell is a part of the page.
fn selector_scope(selector: &str) -> Scope {
    let mut rest = selector.trim();
    if rest.is_empty() {
        return Scope::Part;
    }
    let mut scope = Scope::Page;
    while let Some(first) = rest.chars().next() {
        let name_end = |s: &str| {
            let end = s.find(|c: char| !(c.is_alphanumeric() || "-_".contains(c)));
            end.unwrap_or(s.len())
        };
        let found = match first {
            '.' => {
                let end = 1 + name_end(&rest[1..]);
                let class = &rest[1..end];
                rest = &rest[end..];
                class_scope(class)
            }
            '[' => {
                let Some(end) = rest.find(']') else {
                    return Scope::Part;
                };
                let attribute = &rest[1..end];
                rest = &rest[end + 1..];
                attribute_scope(attribute)
            }
            ':' => {
                let end = 1 + name_end(&rest[1..]);
                let name = &rest[1..end];
                rest = &rest[end..];
                let inside = match rest.starts_with('(').then(|| closing(rest)) {
                    Some(None) => return Scope::Part,
                    Some(Some(end)) => {
                        let inside = &rest[1..end];
                        rest = &rest[end + 1..];
                        Some(inside)
                    }
                    None => None,
                };
                match (name, inside) {
                    ("root" | "host", None) | ("not", Some(_)) => Scope::Page,
                    ("host" | "is" | "where", Some(list)) => list_scope(list),
                    _ => Scope::Part,
                }
            }
            _ => {
                let end = name_end(rest);
                let tag = &rest[..end];
                rest = &rest[end..];
                match tag {
                    "html" | "body" => Scope::Page,
                    // Also `>`, a space and the like: something inside.
                    _ => return Scope::Part,
                }
            }
        };
        scope = both(scope, found);
    }
    scope
}

/// `.dark`, `.dark-theme`, `.acme-theme-dark` and the like.
fn class_scope(class: &str) -> Scope {
    let class = class.to_ascii_lowercase().replace('_', "-");
    let class = class.replace("--", "-");
    let is = |theme: &str| {
        let after = ["theme", "mode", "scheme"].map(|w| format!("{w}-{theme}"));
        let before = ["theme", "mode", "scheme"].map(|w| format!("{theme}-{w}"));
        let mut names = after.iter().chain(&before);
        class == theme
            || names.any(|n| {
                class
                    .strip_suffix(n)
                    .is_some_and(|rest| rest.is_empty() || rest.ends_with('-'))
            })
    };
    match (is("light"), is("dark")) {
        (true, false) => Scope::Light,
        (false, true) => Scope::Dark,
        _ => Scope::Part,
    }
}

/// `data-theme="dark"`, `data-bs-theme=dark`, `data-color-mode="dark"`…
fn attribute_scope(attribute: &str) -> Scope {
    let (name, value) = attribute.split_once('=').unwrap_or((attribute, ""));
    let name = name.trim().to_ascii_lowercase();
    if !["theme", "mode", "scheme", "appearance"]
        .iter()
        .any(|w| name.ends_with(w))
    {
        return Scope::Part;
    }
    match value.trim().trim_matches(['"', '\'']) {
        "dark" => Scope::Dark,
        "light" => Scope::Light,
        "" | "auto" | "system" => Scope::Page,
        _ => Scope::Part,
    }
}

/// Where a declaration is, as the report names it.
fn source(blocks: &[&str]) -> String {
    let dark = |b: &&&str| b.starts_with('@') && rule_scope(&b[1..]) == Scope::Dark;
    let selector = blocks.iter().rev().find(|b| !b.starts_with('@'));
    let Some(block) = blocks.iter().find(dark).or(selector).or(blocks.last()) else {
        return String::new();
    };
    let text = block.split_whitespace().collect::<Vec<_>>().join(" ");
    match text.char_indices().nth(80) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text,
    }
}

/// The light and dark values of `light-dark(a, b)`.
fn light_dark(value: &str) -> Option<(&str, &str)> {
    let inside = value.strip_prefix("light-dark")?;
    if closing(inside)? != inside.len() - 1 {
        return None;
    }
    match split_commas(&inside[1..inside.len() - 1])[..] {
        [light, dark] => Some((light.trim(), dark.trim())),
        _ => None,
    }
}

/// Where the `)` of the `(` that a text starts with is.
fn closing(text: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (i, c) in text.char_indices() {
        match c {
            '(' => depth += 1,
            ')' if depth <= 1 => return (depth == 1).then_some(i),
            ')' => depth -= 1,
            _ if depth == 0 => return None,
            _ => {}
        }
    }
    None
}

/// The parts between commas that are not inside parentheses.
fn split_commas(text: &str) -> Vec<&str> {
    let mut depth = 0usize;
    text.split(|c| {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
        c == ',' && depth == 0
    })
    .collect()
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

/// Whether the token called `path` is its group's own, among all the names.
fn is_group(names: &Json, path: &[&str]) -> bool {
    let there = path.iter().try_fold(names, |v, name| v.get(*name));
    there.is_some_and(|t| t.get(ROOT).is_some())
}

/// Adds a token where it is among all the names, which one theme may have only
/// some of, and points its alias at where that one is. Returns its whole path.
fn put(doc: &mut Map<String, Json>, path: &[&str], mut token: Json, names: &Json) -> String {
    if let Some(alias) = token["$value"].as_str() {
        let to = alias.trim_matches(['{', '}']);
        if is_group(names, &to.split('.').collect::<Vec<_>>()) {
            token["$value"] = json!(format!("{{{to}.{ROOT}}}"));
        }
    }
    let mut path = path.to_vec();
    if is_group(names, &path) {
        path.push(ROOT);
    }
    let (last, groups) = path.split_last().expect("a name has a part");
    let mut cur = doc;
    for g in groups {
        cur = cur
            .entry(g.to_string())
            .or_insert_with(|| Json::Object(Map::new()))
            .as_object_mut()
            .expect("names has no token there");
    }
    cur.insert(last.to_string(), token);
    path.join(".")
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
    fn selectors_say_which_theme_they_are_for() {
        for (blocks, scope) in [
            (&[":root"][..], Scope::Page),
            (&["@layer base", ":root, :host"], Scope::Page),
            (&["@theme inline"], Scope::Page),
            (&[":where(html)"], Scope::Page),
            (&[":root, .light, .dark"], Scope::Page),
            (&[".light, .dark"], Scope::Page),
            (&[":root:not(.dark)"], Scope::Page),
            (
                &["@media (prefers-color-scheme: dark)", ":root"],
                Scope::Dark,
            ),
            (
                &[
                    "@media screen and (prefers-color-scheme:dark)",
                    ":root:not([data-theme=light])",
                ],
                Scope::Dark,
            ),
            (
                &[":root", "@media (prefers-color-scheme: dark)"],
                Scope::Dark,
            ),
            (&[".dark, .dark-theme"], Scope::Dark),
            (&["html.acme-theme--dark"], Scope::Dark),
            (&["[data-bs-theme=dark]"], Scope::Dark),
            (
                &[":root[data-color-scheme='dark'], :host([data-color-scheme='dark'])"],
                Scope::Dark,
            ),
            (
                &["[data-color-mode=\"light\"][data-light-theme=\"light\"]"],
                Scope::Light,
            ),
            (&["@media print", ":root"], Scope::Part),
            (
                &[
                    "@media (prefers-color-scheme: dark) and (min-width: 1px)",
                    ":root",
                ],
                Scope::Part,
            ),
            (&["@supports (color: red)", ".dark"], Scope::Part),
            (
                &["@media (prefers-color-scheme: dark)", ".light"],
                Scope::Part,
            ),
            (&[".dark .card"], Scope::Part),
            (&[".card.dark"], Scope::Part),
            (&[".darker"], Scope::Part),
            (&[".theme-dark-dimmed"], Scope::Part),
            (&["[data-theme=cupcake]"], Scope::Part),
            (&["[data-color=dark]"], Scope::Part),
            (&[":root:has(input:checked)"], Scope::Part),
            (&["#dark"], Scope::Part),
            (&["*, ::before"], Scope::Part),
        ] {
            assert_eq!(scope_of(blocks), scope, "{blocks:?}");
        }
    }
}
