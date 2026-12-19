//! Design tokens in the W3C DTCG format (2025.10): groups, `$type` inheritance,
//! `{alias}` references and the color, dimension, fontWeight, fontFamily,
//! number and typography types.

use crate::color::Color;
use crate::model::token_ref;
use serde_json::{Map, Value as Json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub path: String,
    pub kind: Option<String>,
    pub value: Json,
    pub description: Option<String>,
    pub file: PathBuf,
}

#[derive(Clone, Debug, Default)]
pub struct TokenSet {
    pub tokens: BTreeMap<String, Token>,
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum TokenError {
    #[error("token `{0}` does not exist")]
    Missing(String),
    #[error("token `{0}` refers to itself through aliases")]
    Cycle(String),
    #[error("token `{path}` is a {found}, expected {expected}")]
    WrongType {
        path: String,
        expected: &'static str,
        found: String,
    },
    #[error("token `{path}` has an invalid value: {reason}")]
    Invalid { path: String, reason: String },
    #[error("{0}")]
    Parse(String),
}

/// Resolved DTCG typography composite. Missing parts stay `None`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Typography {
    pub font_family: Option<String>,
    pub font_size: Option<f64>,
    pub font_weight: Option<f64>,
    /// Multiplier of font size, as in DTCG.
    pub line_height: Option<f64>,
}

impl TokenSet {
    /// Adds every token in a DTCG document. Later files override earlier ones.
    pub fn add_document(&mut self, doc: &Json, file: &Path) -> Result<usize, TokenError> {
        let Json::Object(root) = doc else {
            return Err(TokenError::Parse(format!(
                "{}: top level must be an object",
                file.display()
            )));
        };
        let before = self.tokens.len();
        self.walk(root, "", None, file)?;
        Ok(self.tokens.len().saturating_sub(before))
    }

    pub fn load_file(&mut self, file: &Path) -> Result<usize, TokenError> {
        let text = std::fs::read_to_string(file)
            .map_err(|e| TokenError::Parse(format!("{}: {e}", file.display())))?;
        let doc: Json = serde_json::from_str(&text)
            .map_err(|e| TokenError::Parse(format!("{}: {e}", file.display())))?;
        self.add_document(&doc, file)
    }

    fn walk(
        &mut self,
        group: &Map<String, Json>,
        prefix: &str,
        inherited: Option<&str>,
        file: &Path,
    ) -> Result<(), TokenError> {
        let group_type = group.get("$type").and_then(Json::as_str).or(inherited);
        for (key, child) in group {
            if key.starts_with('$') {
                continue;
            }
            if key.contains(['{', '}', '.']) {
                return Err(TokenError::Parse(format!(
                    "{}: invalid token name `{key}`",
                    file.display()
                )));
            }
            let path = if prefix.is_empty() {
                key.clone()
            } else {
                format!("{prefix}.{key}")
            };
            let Json::Object(obj) = child else {
                return Err(TokenError::Parse(format!(
                    "{}: `{path}` must be a group or a token",
                    file.display()
                )));
            };
            if let Some(value) = obj.get("$value") {
                let kind = obj
                    .get("$type")
                    .and_then(Json::as_str)
                    .or(group_type)
                    .map(str::to_owned);
                let description = obj
                    .get("$description")
                    .and_then(Json::as_str)
                    .map(str::to_owned);
                self.tokens.insert(
                    path.clone(),
                    Token {
                        path,
                        kind,
                        value: value.clone(),
                        description,
                        file: file.to_path_buf(),
                    },
                );
            } else {
                self.walk(obj, &path, group_type, file)?;
            }
        }
        Ok(())
    }

    pub fn get(&self, path: &str) -> Option<&Token> {
        self.tokens.get(path)
    }

    /// Follows aliases until a concrete value, returning the final token and its value.
    pub fn resolve(&self, path: &str) -> Result<(&Token, &Json), TokenError> {
        let mut current = path;
        for _ in 0..32 {
            let token = self
                .get(current)
                .ok_or_else(|| TokenError::Missing(current.to_owned()))?;
            match token.value.as_str().and_then(token_ref) {
                Some(next) => current = next,
                None => return Ok((token, &token.value)),
            }
        }
        Err(TokenError::Cycle(path.to_owned()))
    }

    /// The effective `$type` of a token, following aliases when it has none.
    pub fn kind_of(&self, path: &str) -> Result<Option<String>, TokenError> {
        let token = self
            .get(path)
            .ok_or_else(|| TokenError::Missing(path.to_owned()))?;
        if token.kind.is_some() {
            return Ok(token.kind.clone());
        }
        Ok(self.resolve(path)?.0.kind.clone())
    }

    fn expect_kind(&self, path: &str, expected: &'static str) -> Result<(), TokenError> {
        match self.kind_of(path)? {
            Some(k) if k == expected => Ok(()),
            None => Ok(()), // untyped tokens are accepted and parsed by shape
            Some(found) => Err(TokenError::WrongType {
                path: path.to_owned(),
                expected,
                found,
            }),
        }
    }

    pub fn color(&self, path: &str) -> Result<Color, TokenError> {
        self.expect_kind(path, "color")?;
        let (_, value) = self.resolve(path)?;
        parse_color_value(value).map_err(|reason| TokenError::Invalid {
            path: path.to_owned(),
            reason,
        })
    }

    /// A dimension in points. `rem` is converted at 16pt.
    pub fn dimension(&self, path: &str) -> Result<f64, TokenError> {
        let (_, value) = self.resolve(path)?;
        match self.kind_of(path)?.as_deref() {
            None | Some("dimension") | Some("number") => {}
            Some(found) => {
                return Err(TokenError::WrongType {
                    path: path.to_owned(),
                    expected: "dimension",
                    found: found.to_owned(),
                });
            }
        }
        parse_dimension(value).map_err(|reason| TokenError::Invalid {
            path: path.to_owned(),
            reason,
        })
    }

    pub fn number(&self, path: &str) -> Result<f64, TokenError> {
        let (_, value) = self.resolve(path)?;
        match self.kind_of(path)?.as_deref() {
            Some("fontWeight") => parse_font_weight(value),
            _ => value.as_f64().ok_or_else(|| "expected a number".to_owned()),
        }
        .map_err(|reason| TokenError::Invalid {
            path: path.to_owned(),
            reason,
        })
    }

    pub fn font_family(&self, path: &str) -> Result<String, TokenError> {
        self.expect_kind(path, "fontFamily")?;
        let (_, value) = self.resolve(path)?;
        parse_font_family(value).map_err(|reason| TokenError::Invalid {
            path: path.to_owned(),
            reason,
        })
    }

    pub fn typography(&self, path: &str) -> Result<Typography, TokenError> {
        self.expect_kind(path, "typography")?;
        let (_, value) = self.resolve(path)?;
        let Json::Object(obj) = value else {
            return Err(TokenError::Invalid {
                path: path.to_owned(),
                reason: "typography must be an object".into(),
            });
        };
        let invalid = |reason: String| TokenError::Invalid {
            path: path.to_owned(),
            reason,
        };
        // Each part may itself be an alias to another token.
        let part = |key: &str| -> Option<Result<Json, TokenError>> {
            let v = obj.get(key)?;
            Some(match v.as_str().and_then(token_ref) {
                Some(alias) => self.resolve(alias).map(|(_, v)| v.clone()),
                None => Ok(v.clone()),
            })
        };
        let mut t = Typography::default();
        if let Some(v) = part("fontFamily") {
            t.font_family = Some(parse_font_family(&v?).map_err(invalid)?);
        }
        if let Some(v) = part("fontSize") {
            t.font_size = Some(parse_dimension(&v?).map_err(invalid)?);
        }
        if let Some(v) = part("fontWeight") {
            t.font_weight = Some(parse_font_weight(&v?).map_err(invalid)?);
        }
        if let Some(v) = part("lineHeight") {
            t.line_height = Some(
                v?.as_f64()
                    .ok_or_else(|| invalid("lineHeight must be a number".into()))?,
            );
        }
        Ok(t)
    }
}

/// DTCG 2025.10 colors are objects (`colorSpace`, `components`, `alpha`, `hex`).
/// Hex strings, common in older exports, are accepted too.
pub fn parse_color_value(value: &Json) -> Result<Color, String> {
    match value {
        Json::String(s) => Color::parse_hex(s).ok_or_else(|| format!("`{s}` is not a hex color")),
        Json::Object(obj) => {
            let alpha = obj.get("alpha").and_then(Json::as_f64).unwrap_or(1.0) as f32;
            let space = obj
                .get("colorSpace")
                .and_then(Json::as_str)
                .unwrap_or("srgb");
            let comps: Option<Vec<f32>> = obj
                .get("components")
                .and_then(Json::as_array)
                .map(|a| a.iter().map(|c| c.as_f64().unwrap_or(0.0) as f32).collect());
            if space == "srgb"
                && let Some(c) = comps.filter(|c| c.len() == 3)
            {
                return Ok(Color {
                    r: c[0],
                    g: c[1],
                    b: c[2],
                    a: alpha,
                });
            }
            // Other color spaces fall back to the sRGB `hex` the spec allows alongside them.
            if let Some(hex) = obj.get("hex").and_then(Json::as_str) {
                let c =
                    Color::parse_hex(hex).ok_or_else(|| format!("`{hex}` is not a hex color"))?;
                return Ok(Color { a: alpha, ..c });
            }
            Err(format!(
                "color space `{space}` needs a `hex` fallback in format v0"
            ))
        }
        _ => Err("expected a color object or hex string".into()),
    }
}

pub fn parse_dimension(value: &Json) -> Result<f64, String> {
    match value {
        Json::Number(n) => n.as_f64().ok_or_else(|| "bad number".into()),
        Json::Object(obj) => {
            let v = obj
                .get("value")
                .and_then(Json::as_f64)
                .ok_or("dimension needs a numeric `value`")?;
            match obj.get("unit").and_then(Json::as_str).unwrap_or("px") {
                "px" => Ok(v),
                "rem" => Ok(v * 16.0),
                other => Err(format!("unsupported unit `{other}`")),
            }
        }
        Json::String(s) => {
            let s = s.trim();
            if let Some(n) = s.strip_suffix("px") {
                n.trim()
                    .parse()
                    .map_err(|_| format!("`{s}` is not a dimension"))
            } else if let Some(n) = s.strip_suffix("rem") {
                n.trim()
                    .parse::<f64>()
                    .map(|v| v * 16.0)
                    .map_err(|_| format!("`{s}` is not a dimension"))
            } else {
                s.parse().map_err(|_| format!("`{s}` is not a dimension"))
            }
        }
        _ => Err("expected a dimension".into()),
    }
}

pub fn parse_font_weight(value: &Json) -> Result<f64, String> {
    if let Some(n) = value.as_f64() {
        return Ok(n);
    }
    let name = value.as_str().ok_or("expected a font weight")?;
    Ok(
        match name
            .to_ascii_lowercase()
            .replace(['-', '_', ' '], "")
            .as_str()
        {
            "thin" | "hairline" => 100.0,
            "extralight" | "ultralight" => 200.0,
            "light" => 300.0,
            "normal" | "regular" | "book" => 400.0,
            "medium" => 500.0,
            "semibold" | "demibold" => 600.0,
            "bold" => 700.0,
            "extrabold" | "ultrabold" => 800.0,
            "black" | "heavy" => 900.0,
            "extrablack" | "ultrablack" => 950.0,
            _ => return Err(format!("unknown font weight `{name}`")),
        },
    )
}

pub fn parse_font_family(value: &Json) -> Result<String, String> {
    match value {
        Json::String(s) => Ok(s.clone()),
        Json::Array(list) => list
            .first()
            .and_then(Json::as_str)
            .map(str::to_owned)
            .ok_or_else(|| "font family list is empty".into()),
        _ => Err("expected a font family".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn set(doc: Json) -> TokenSet {
        let mut s = TokenSet::default();
        s.add_document(&doc, Path::new("t.tokens.json")).unwrap();
        s
    }

    #[test]
    fn group_types_inherit_and_aliases_resolve() {
        let s = set(json!({
            "color": {
                "$type": "color",
                "blue": { "500": { "$value": { "colorSpace": "srgb", "components": [0, 0, 1] } } },
                "brand": { "$value": "{color.blue.500}" }
            },
            "space": { "md": { "$type": "dimension", "$value": { "value": 1, "unit": "rem" } } }
        }));
        assert_eq!(s.color("color.brand").unwrap(), Color::rgb(0.0, 0.0, 1.0));
        assert_eq!(s.dimension("space.md").unwrap(), 16.0);
        assert!(matches!(
            s.color("space.md"),
            Err(TokenError::WrongType { .. })
        ));
        assert!(matches!(s.color("color.nope"), Err(TokenError::Missing(_))));
    }

    #[test]
    fn detects_alias_cycles() {
        let s = set(json!({ "a": { "$value": "{b}" }, "b": { "$value": "{a}" } }));
        assert!(matches!(s.resolve("a"), Err(TokenError::Cycle(_))));
    }

    #[test]
    fn typography_parts_can_be_aliases() {
        let s = set(json!({
            "font": { "size": { "lg": { "$type": "dimension", "$value": { "value": 24, "unit": "px" } } } },
            "type": { "title": { "$type": "typography", "$value": {
                "fontFamily": ["Inter", "sans-serif"], "fontSize": "{font.size.lg}", "fontWeight": "bold", "lineHeight": 1.2
            } } }
        }));
        let t = s.typography("type.title").unwrap();
        assert_eq!(t.font_family.as_deref(), Some("Inter"));
        assert_eq!(t.font_size, Some(24.0));
        assert_eq!(t.font_weight, Some(700.0));
        assert_eq!(t.line_height, Some(1.2));
    }
}
