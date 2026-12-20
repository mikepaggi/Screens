//! Importing an existing design system's tokens into a project.
//! DTCG JSON (Figma variables, Tokens Studio, Style Dictionary exports) is used
//! as-is; CSS custom properties are converted.

use crate::color::Color;
use crate::colorspace::{ColorSpace, SpaceColor};
use crate::project::{Project, rel, to_canonical_json};
use crate::tokens::TokenSet;
use serde_json::{Map, Value as Json, json};
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct ImportReport {
    pub written: PathBuf,
    pub tokens: usize,
    /// Declarations that could not be converted, with the reason.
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
    let stem = name
        .trim_end_matches(".json")
        .trim_end_matches(".tokens")
        .trim_end_matches(".css");
    let (doc, skipped) = if name.ends_with(".css") {
        css_to_dtcg(&text)
    } else {
        let doc: Json = serde_json::from_str(&text)
            .map_err(|e| ImportError::Invalid(format!("{name}: {e}")))?;
        (doc, Vec::new())
    };
    let mut set = TokenSet::default();
    let count = set
        .add_document(&doc, src)
        .map_err(|e| ImportError::Invalid(e.to_string()))?;
    let dir = project_root.join("tokens");
    std::fs::create_dir_all(&dir)?;
    let written = dir.join(format!("{stem}.tokens.json"));
    std::fs::write(&written, to_canonical_json(&doc))?;
    let listed_in = list_in_resolver(project_root, &written)?;
    Ok(ImportReport {
        written,
        tokens: count,
        skipped,
        listed_in,
    })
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

/// `--color-brand-primary: #0055ff;` becomes `color.brand.primary`.
pub fn css_to_dtcg(css: &str) -> (Json, Vec<String>) {
    let mut root = Map::new();
    let mut skipped = Vec::new();
    let without_comments = strip_css_comments(css);
    for decl in without_comments.split(';') {
        // Skip selectors and braces before the property: `:root { --a: 1`.
        let Some(start) = decl.find("--") else {
            continue;
        };
        let Some((name, value)) = decl[start + 2..].split_once(':') else {
            continue;
        };
        let name = name.trim();
        let value = value.trim().trim_end_matches('}').trim();
        let path: Vec<&str> = name.split('-').filter(|s| !s.is_empty()).collect();
        if path.is_empty() {
            continue;
        }
        let token = if let Some(alias) = value
            .strip_prefix("var(--")
            .and_then(|v| v.strip_suffix(')'))
        {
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
    (Json::Object(root), skipped)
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

fn insert_path(root: &mut Map<String, Json>, path: &[&str], token: Json) -> Result<(), String> {
    let (last, groups) = path.split_last().unwrap();
    let mut cur = root;
    for g in groups {
        let entry = cur
            .entry(g.to_string())
            .or_insert_with(|| Json::Object(Map::new()));
        match entry {
            Json::Object(obj) if !obj.contains_key("$value") => cur = obj,
            _ => return Err(format!("`{g}` is both a token and a group")),
        }
    }
    if cur.contains_key(*last) {
        return Err(format!("`{last}` is defined twice or is also a group"));
    }
    cur.insert(last.to_string(), token);
    Ok(())
}

fn strip_css_comments(s: &str) -> String {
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
    fn tailwind_breakpoints_become_breakpoint_tokens() {
        let (doc, _) = css_to_dtcg("@theme { --breakpoint-md: 48rem; --breakpoint-lg: 1024px; }");
        let mut set = TokenSet::default();
        set.add_document(&doc, Path::new("tw.css")).unwrap();
        assert_eq!(set.dimension("breakpoint.md").unwrap(), 768.0);
        assert_eq!(set.dimension("breakpoint.lg").unwrap(), 1024.0);
    }
}
