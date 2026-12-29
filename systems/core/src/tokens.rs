//! Design tokens in the W3C DTCG format (2025.10): groups, `$type` inheritance,
//! `{alias}` references and the color, dimension, fontWeight, fontFamily,
//! number, typography, duration, cubicBezier and transition types, and `file`
//! for images: DTCG names that type as one to come, and has not defined it yet.
//!
//! Scopes, which say which fields a token is offered for, are Screens' own
//! `$extensions` key ([`SCOPES_KEY`]): DTCG has no standard way to say it.

use crate::color::Color;
use crate::colorspace::{ColorSpace, SpaceColor};
use serde::Serialize;
use serde_json::{Map, Value as Json, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Returns the token path inside a `{token.path}` reference, if `s` is one.
pub fn token_ref(s: &str) -> Option<&str> {
    let inner = s.strip_prefix('{')?.strip_suffix('}')?;
    (!inner.is_empty() && !inner.contains(['{', '}'])).then_some(inner)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub path: String,
    pub kind: Option<String>,
    pub value: Json,
    pub description: Option<String>,
    /// The fields the token is meant for (see [`SCOPES`]), from its own
    /// [`SCOPES_KEY`] or its nearest group's. `None` means every field of its
    /// type; an empty list means none (an alias target only).
    pub scopes: Option<Vec<String>>,
    /// What the picture in a `file` token says to someone who can't see it,
    /// from its own [`LABEL_KEY`]. It goes with the file, so a mode that
    /// changes one gives both.
    pub label: Option<String>,
    /// How its value was worked out, when it was not read from the design
    /// system's source, such as "measured in a screenshot".
    pub inferred: Option<String>,
    pub file: PathBuf,
}

/// The name of a group's own token, for a group that has a value besides the
/// tokens in it. It is part of the path: `color.text.$root`.
pub const ROOT: &str = "$root";

/// The `$extensions` key that holds a token's or group's scopes. Reverse
/// domain notation, as DTCG recommends, after the app's bundle identifier.
pub const SCOPES_KEY: &str = "io.github.mikepaggi.screens.scopes";

/// The `$extensions` key for a `file` token's accessible name.
pub const LABEL_KEY: &str = "io.github.mikepaggi.screens.label";

/// The `$extensions` key for where tokens are from: on a file's top group what
/// it was imported from, and on a token that its value was `inferred`.
pub const SOURCE_KEY: &str = "io.github.mikepaggi.screens.source";

/// One kind of field a token can be scoped to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scope {
    pub name: &'static str,
    /// The `$type` a token needs to be offered here.
    pub kind: &'static str,
    /// The fields it covers, as the format names them.
    pub fields: &'static [&'static str],
    /// The Figma variable scopes that mean it, for `screens tokens import`.
    pub figma: &'static [&'static str],
}

/// Every scope, in the order the inspector shows the fields.
pub const SCOPES: &[Scope] = &[
    Scope {
        name: "fill",
        kind: "color",
        fields: &["fill"],
        figma: &["FRAME_FILL", "SHAPE_FILL", "ALL_FILLS"],
    },
    Scope {
        name: "stroke",
        kind: "color",
        fields: &["stroke", "outline.color"],
        figma: &["STROKE_COLOR"],
    },
    Scope {
        name: "text",
        kind: "color",
        fields: &["style.color"],
        figma: &["TEXT_FILL", "ALL_FILLS"],
    },
    Scope {
        name: "radius",
        kind: "dimension",
        fields: &["radius"],
        figma: &["CORNER_RADIUS"],
    },
    Scope {
        name: "strokeWidth",
        kind: "dimension",
        fields: &["strokeWidth", "outline.width"],
        figma: &["STROKE_FLOAT"],
    },
    Scope {
        name: "gap",
        kind: "dimension",
        fields: &["layout.gap"],
        figma: &["GAP"],
    },
    Scope {
        name: "padding",
        kind: "dimension",
        fields: &["layout.padding"],
        figma: &["GAP"],
    },
    Scope {
        name: "size",
        kind: "dimension",
        fields: &["width", "height"],
        figma: &["WIDTH_HEIGHT"],
    },
    Scope {
        name: "fontSize",
        kind: "dimension",
        fields: &["style.fontSize"],
        figma: &["FONT_SIZE"],
    },
    Scope {
        name: "lineHeight",
        kind: "number",
        fields: &["style.lineHeight"],
        figma: &["LINE_HEIGHT"],
    },
    Scope {
        name: "image",
        kind: "file",
        fields: &["src"],
        figma: &[],
    },
];

/// The scope a field belongs to. Padding sides (`layout.padding.top`) count
/// as `layout.padding`, and a span's style (`spans.terms.style.color`) as the
/// layer's.
pub fn field_scope(field: &str) -> Option<&'static Scope> {
    let field = field
        .strip_prefix("spans.")
        .and_then(|f| Some(f.split_once('.')?.1))
        .unwrap_or(field);
    let field = field
        .strip_prefix("layout.padding.")
        .map_or(field, |_| "layout.padding");
    SCOPES.iter().find(|s| s.fields.contains(&field))
}

/// Reads [`SCOPES_KEY`] from a token's or group's `$extensions`.
fn read_scopes(obj: &Map<String, Json>) -> Result<Option<Vec<String>>, String> {
    let Some(value) = obj.get("$extensions").and_then(|e| e.get(SCOPES_KEY)) else {
        return Ok(None);
    };
    value
        .as_array()
        .and_then(|list| list.iter().map(|s| s.as_str().map(str::to_owned)).collect())
        .map(Some)
        .ok_or_else(|| format!("`{SCOPES_KEY}` must be a list of scope names"))
}

/// Reads [`LABEL_KEY`] from a token's `$extensions`.
fn read_label(obj: &Map<String, Json>) -> Result<Option<String>, String> {
    match obj.get("$extensions").and_then(|e| e.get(LABEL_KEY)) {
        None => Ok(None),
        Some(Json::String(label)) => Ok(Some(label.clone())),
        Some(_) => Err(format!("`{LABEL_KEY}` must be text")),
    }
}

/// Reads `inferred` from a token's [`SOURCE_KEY`]. A description that starts
/// with "Inferred from" says it too.
fn read_inferred(obj: &Map<String, Json>) -> Result<Option<String>, String> {
    let source = obj.get("$extensions").and_then(|e| e.get(SOURCE_KEY));
    match source.and_then(|s| s.get("inferred")) {
        Some(Json::String(how)) if !how.trim().is_empty() => Ok(Some(how.clone())),
        Some(_) => Err(format!(
            "`inferred` in `{SOURCE_KEY}` must say how the value was worked out"
        )),
        None => {
            let about = obj.get("$description").and_then(Json::as_str);
            let how = about.and_then(|d| d.trim().strip_prefix("Inferred "));
            Ok(how.filter(|h| h.starts_with("from ")).map(str::to_owned))
        }
    }
}

impl Token {
    /// Whether the token is meant for a field. Fields without a scope, such
    /// as `x`, take any token.
    pub fn fits(&self, field: &str) -> bool {
        match (&self.scopes, field_scope(field)) {
            (Some(scopes), Some(scope)) => scopes.iter().any(|s| s == scope.name),
            _ => true,
        }
    }
}

/// The keys of DTCG's own values that are objects. An object with none of them
/// isn't one value.
const VALUE_KEYS: &[&str] = &[
    // color, dimension and duration
    "colorSpace",
    "components",
    "alpha",
    "hex",
    "value",
    "unit",
    // typography
    "fontFamily",
    "fontSize",
    "fontWeight",
    "letterSpacing",
    "lineHeight",
    // shadow, border, strokeStyle, transition and gradient
    "color",
    "offsetX",
    "offsetY",
    "blur",
    "spread",
    "inset",
    "width",
    "style",
    "dashArray",
    "lineCap",
    "duration",
    "delay",
    "timingFunction",
    "position",
];

/// The types DTCG defines, and `file`. What another one looks like is up to
/// whoever made it.
pub const KINDS: &[&str] = &[
    "color",
    "dimension",
    "fontFamily",
    "fontWeight",
    "duration",
    "cubicBezier",
    "number",
    "strokeStyle",
    "border",
    "transition",
    "shadow",
    "gradient",
    "typography",
    "file",
];

/// The types for motion. No field takes them yet.
pub const MOTION_KINDS: &[&str] = &["duration", "cubicBezier", "transition"];

impl Token {
    /// The modes in a value such as `{"light": …, "dark": …}`, which some
    /// design systems write. DTCG has one value for each token.
    pub fn modes_in_value(&self) -> Option<Vec<&str>> {
        let known = self.kind.as_deref().is_none_or(|k| KINDS.contains(&k));
        let value = self.value.as_object().filter(|v| known && !v.is_empty())?;
        let keys: Vec<&str> = value.keys().map(String::as_str).collect();
        (!keys.iter().any(|k| VALUE_KEYS.contains(k))).then_some(keys)
    }
}

/// Sizes closer than this, in points, are the same step.
const SAME_SIZE: f64 = 0.001;

#[derive(Clone, Debug, Default, PartialEq)]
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

/// A value on a field's scale: what a drag or a keyboard step can land on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step<'a> {
    /// `None` is zero with no token, which leaves the field out.
    pub token: Option<&'a Token>,
    /// In points.
    pub value: f64,
}

/// Resolved DTCG transition composite.
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Transition {
    /// In milliseconds.
    pub duration: f64,
    /// In milliseconds; 0 when the token has none.
    pub delay: f64,
    /// The x and y of a cubic Bézier curve's two control points.
    pub timing_function: [f64; 4],
}

/// Resolved DTCG typography composite. Missing parts stay `None`.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Typography {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_weight: Option<f64>,
    /// Multiplier of font size, as in DTCG.
    #[serde(skip_serializing_if = "Option::is_none")]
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
        self.walk(root, "", None, None, file)?;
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
        inherited_scopes: Option<&Vec<String>>,
        file: &Path,
    ) -> Result<(), TokenError> {
        let group_type = group.get("$type").and_then(Json::as_str).or(inherited);
        let bad = |path: &str, e: String| {
            let at = if path.is_empty() {
                String::new()
            } else {
                format!(" `{path}`:")
            };
            TokenError::Parse(format!("{}:{at} {e}", file.display()))
        };
        let own_scopes = read_scopes(group).map_err(|e| bad(prefix, e))?;
        let group_scopes = own_scopes.as_ref().or(inherited_scopes);
        for (key, child) in group {
            if key.starts_with('$') && key != ROOT {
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
            if key == ROOT && child.get("$value").is_none() {
                return Err(TokenError::Parse(format!(
                    "{}: `{path}` must be a token, with a `$value`",
                    file.display()
                )));
            }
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
                let scopes = read_scopes(obj)
                    .map_err(|e| bad(&path, e))?
                    .or_else(|| group_scopes.cloned());
                let label = read_label(obj).map_err(|e| bad(&path, e))?;
                let inferred = read_inferred(obj).map_err(|e| bad(&path, e))?;
                self.tokens.insert(
                    path.clone(),
                    Token {
                        path,
                        kind,
                        value: value.clone(),
                        description,
                        scopes,
                        label,
                        inferred,
                        file: file.to_path_buf(),
                    },
                );
            } else {
                self.walk(obj, &path, group_type, group_scopes, file)?;
            }
        }
        Ok(())
    }

    /// Puts another set's tokens over this one's. A token that leaves out its
    /// type or description keeps the one it had. Scopes always stay as they
    /// were where the token was first defined: a mode can't change them.
    pub fn overlay(&mut self, other: &TokenSet) {
        for (path, token) in &other.tokens {
            let mut token = token.clone();
            if let Some(under) = self.tokens.remove(path) {
                token.kind = token.kind.or(under.kind);
                token.description = token.description.or(under.description);
                token.scopes = under.scopes;
            }
            self.tokens.insert(path.clone(), token);
        }
    }

    pub fn get(&self, path: &str) -> Option<&Token> {
        self.tokens.get(path)
    }

    /// The fields a token is offered for: those of its type that its scopes
    /// allow, in [`SCOPES`] order. Untyped tokens fit no field.
    pub fn fields_for(&self, path: &str) -> Vec<&'static str> {
        let (Some(token), Ok(Some(kind))) = (self.get(path), self.kind_of(path)) else {
            return Vec::new();
        };
        SCOPES
            .iter()
            .filter(|s| s.kind == kind)
            .flat_map(|s| s.fields.iter().copied())
            .filter(|f| token.fits(f))
            .collect()
    }

    /// The tokens a picker for `field` offers, in path order with those
    /// scoped to it first. `None` when the field takes no tokens by scope
    /// (layout geometry like `x`).
    pub fn for_field(&self, field: &str) -> Option<Vec<&Token>> {
        let scope = field_scope(field)?;
        let mut found: Vec<&Token> = self
            .tokens
            .values()
            .filter(|t| t.fits(field))
            .filter(|t| self.kind_of(&t.path).ok().flatten().as_deref() == Some(scope.kind))
            .collect();
        found.sort_by_key(|t| t.scopes.is_none());
        Some(found)
    }

    /// The sizes a dimension field such as `layout.gap` snaps to, smallest
    /// first, one for each size. Tokens scoped to the field are its scale;
    /// those with no scopes count only when nothing is scoped to it. `none`
    /// adds zero, for fields that can be left out, unless a token is zero.
    /// Empty when the design system has no token for the field.
    pub fn steps(&self, field: &str, none: bool) -> Vec<Step<'_>> {
        let tokens = self.for_field(field).unwrap_or_default();
        let scoped = tokens.iter().any(|t| t.scopes.is_some());
        let mut steps: Vec<Step> = tokens
            .into_iter()
            .filter(|t| t.scopes.is_some() || !scoped)
            .filter_map(|t| {
                let value = self.dimension(&t.path).ok()?;
                (value.is_finite() && value >= 0.0).then_some(Step {
                    token: Some(t),
                    value,
                })
            })
            .collect();
        if none && !steps.is_empty() {
            steps.push(Step {
                token: None,
                value: 0.0,
            });
        }
        // Stable, so the first of several tokens of one size stays first.
        steps.sort_by(|a, b| a.value.total_cmp(&b.value));
        steps.dedup_by(|b, a| (a.value - b.value).abs() < SAME_SIZE);
        steps
    }

    /// The step closest to a raw size; the smaller of two equally close ones.
    pub fn nearest_step(&self, field: &str, value: f64, none: bool) -> Option<Step<'_>> {
        self.steps(field, none)
            .into_iter()
            .min_by(|a, b| (a.value - value).abs().total_cmp(&(b.value - value).abs()))
    }

    /// For fields that may hold raw sizes too: the closest step when it is
    /// nearer than `reach`, else `value` as a whole number with no token. A
    /// step never holds more than a quarter of the way to the next one, so
    /// there are raw sizes to land on between any two that are apart.
    pub fn sticky_step(&self, field: &str, value: f64, none: bool, reach: f64) -> Step<'_> {
        let raw = Step {
            token: None,
            value: value.round().max(0.0),
        };
        let Some(near) = self.nearest_step(field, value, none) else {
            return raw;
        };
        let next = self.next_step(field, near.value, value > near.value, none);
        let reach = next.map_or(reach, |n| reach.min((n.value - near.value).abs() / 4.0));
        let off = (value - near.value).abs();
        // The same size is always the token, not a raw copy of it.
        if off < reach || (raw.value - near.value).abs() < SAME_SIZE {
            near
        } else {
            raw
        }
    }

    /// The next step above a size (`up`) or below it, `None` past the end.
    pub fn next_step(&self, field: &str, value: f64, up: bool, none: bool) -> Option<Step<'_>> {
        let mut steps = self.steps(field, none).into_iter();
        if up {
            steps.find(|s| s.value > value + SAME_SIZE)
        } else {
            steps.rfind(|s| s.value < value - SAME_SIZE)
        }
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

    /// How a token's value was worked out, when it wasn't read from the source:
    /// its own, or that of the token it refers to.
    pub fn inferred(&self, path: &str) -> Option<&str> {
        let mut token = self.get(path)?;
        for _ in 0..32 {
            if let Some(how) = &token.inferred {
                return Some(how);
            }
            token = self.get(token.value.as_str().and_then(token_ref)?)?;
        }
        None
    }

    /// Why a token's own value can't be used, whatever refers to it. `None` for
    /// an alias, and for types Screens doesn't use, such as shadows.
    pub fn unusable(&self, path: &str) -> Option<String> {
        let token = self.get(path)?;
        let value = &token.value;
        if value.as_str().and_then(token_ref).is_some() {
            return None;
        }
        if let Some(modes) = token.modes_in_value() {
            return Some(format!(
                "has a value for each of {}, and a token has one; put each mode's in a file of its own",
                modes.join(", ")
            ));
        }
        match token.kind.as_deref()? {
            "color" => parse_space_color(value).err(),
            "dimension" => parse_dimension(value).err(),
            "number" => value.as_f64().is_none().then(|| "expected a number".into()),
            "fontWeight" => parse_font_weight(value).err(),
            "fontFamily" => parse_font_family(value).err(),
            "file" | "typography" => {
                let read = match token.kind.as_deref() {
                    Some("file") => self.image(path).err(),
                    _ => self.typography(path).err(),
                };
                match read {
                    Some(TokenError::Invalid { reason, .. }) => Some(reason),
                    _ => None,
                }
            }
            _ => self.motion_problem(path),
        }
    }

    /// Why a motion token can't be used, for the token whose value or type is
    /// wrong and not for those that only refer to it. `None` when what it refers
    /// to doesn't exist, which is a problem of its own, and for other types.
    pub fn motion_problem(&self, path: &str) -> Option<String> {
        let token = self.get(path)?;
        let kind = self.kind_of(path).ok()??;
        if !MOTION_KINDS.contains(&kind.as_str()) || token.modes_in_value().is_some() {
            return None;
        }
        if let Some(target) = token.value.as_str().and_then(token_ref)
            && let Some(found) = self.kind_of(target).ok()?
        {
            // An alias with no type of its own has its target's.
            return (token.kind.is_some() && found != kind)
                .then(|| format!("refers to `{target}`, which is a {found}"));
        }
        match self.motion(path).err()? {
            TokenError::Invalid { path: at, reason } => {
                // A token with no type is only wrong where it is used.
                let own = at == path || self.kind_of(&at).ok().flatten().is_none();
                own.then_some(reason)
            }
            TokenError::WrongType {
                path: at,
                expected,
                found,
            } => Some(format!("needs a {expected}, and `{at}` is a {found}")),
            _ => None,
        }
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
        self.space_color(path).map(|c| c.to_color())
    }

    /// The color in the space it was authored in, such as OKLCH.
    pub fn space_color(&self, path: &str) -> Result<SpaceColor, TokenError> {
        self.expect_kind(path, "color")?;
        let (_, value) = self.resolve(path)?;
        parse_space_color(value).map_err(|reason| TokenError::Invalid {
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

    /// An image file, as a path from the project root, and its accessible name.
    /// Through aliases, the first token with a name gives it.
    pub fn image(&self, path: &str) -> Result<(String, Option<String>), TokenError> {
        self.expect_kind(path, "file")?;
        let (_, value) = self.resolve(path)?;
        let file = value
            .as_str()
            .filter(|f| !f.trim().is_empty())
            .ok_or_else(|| TokenError::Invalid {
                path: path.to_owned(),
                reason: "expected the path of a file".into(),
            })?;
        let mut label = None;
        let mut next = Some(path);
        while let Some(token) = next.filter(|_| label.is_none()).and_then(|p| self.get(p)) {
            label = token.label.clone();
            next = token.value.as_str().and_then(token_ref);
        }
        Ok((file.to_owned(), label))
    }

    /// A duration in milliseconds.
    pub fn duration(&self, path: &str) -> Result<f64, TokenError> {
        self.expect_kind(path, "duration")?;
        parse_duration(self.resolve(path)?.1).map_err(|reason| TokenError::Invalid {
            path: path.to_owned(),
            reason,
        })
    }

    /// An easing, as the x and y of a cubic Bézier curve's two control points.
    pub fn cubic_bezier(&self, path: &str) -> Result<[f64; 4], TokenError> {
        self.expect_kind(path, "cubicBezier")?;
        parse_cubic_bezier(self.resolve(path)?.1).map_err(|reason| TokenError::Invalid {
            path: path.to_owned(),
            reason,
        })
    }

    pub fn transition(&self, path: &str) -> Result<Transition, TokenError> {
        self.expect_kind(path, "transition")?;
        let invalid = |reason: String| TokenError::Invalid {
            path: path.to_owned(),
            reason,
        };
        let (_, value) = self.resolve(path)?;
        let obj = value
            .as_object()
            .ok_or_else(|| invalid("a transition must be an object".into()))?;
        let time = |key: &str| -> Result<Option<f64>, TokenError> {
            let Some(v) = obj.get(key) else {
                return Ok(None);
            };
            match v.as_str().and_then(token_ref) {
                Some(alias) => self.duration(alias),
                None => parse_duration(v).map_err(|e| invalid(format!("`{key}`: {e}"))),
            }
            .map(Some)
        };
        let needs = |key: &str| invalid(format!("a transition needs a `{key}`"));
        let duration = time("duration")?.ok_or_else(|| needs("duration"))?;
        let delay = time("delay")?.unwrap_or(0.0);
        let easing = obj
            .get("timingFunction")
            .ok_or_else(|| needs("timingFunction"))?;
        let timing_function = match easing.as_str().and_then(token_ref) {
            Some(alias) => self.cubic_bezier(alias)?,
            None => {
                parse_cubic_bezier(easing).map_err(|e| invalid(format!("`timingFunction`: {e}")))?
            }
        };
        Ok(Transition {
            duration,
            delay,
            timing_function,
        })
    }

    /// The value of a token of one of the [`MOTION_KINDS`], with times in
    /// milliseconds and aliases followed. `None` for other types.
    pub fn motion(&self, path: &str) -> Result<Option<Json>, TokenError> {
        Ok(match self.kind_of(path)?.as_deref() {
            Some("duration") => Some(json!(self.duration(path)?)),
            Some("cubicBezier") => Some(json!(self.cubic_bezier(path)?)),
            Some("transition") => Some(json!(self.transition(path)?)),
            _ => None,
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

/// DTCG 2025.10 colors are objects (`colorSpace`, `components`, `alpha`,
/// `hex`) in any of the module's 14 color spaces. CSS color strings (hex,
/// `oklch(…)`, `color(display-p3 …)`…), common in older exports, are accepted too.
pub fn parse_color_value(value: &Json) -> Result<Color, String> {
    parse_space_color(value).map(|c| c.to_color())
}

/// Like [`parse_color_value`], but keeps the space the color was written in.
pub fn parse_space_color(value: &Json) -> Result<SpaceColor, String> {
    match value {
        Json::String(s) => {
            SpaceColor::parse_css(s).ok_or_else(|| format!("`{s}` is not a CSS color"))
        }
        Json::Object(obj) => {
            let alpha = match obj.get("alpha") {
                None => 1.0,
                Some(a) => a
                    .as_f64()
                    .filter(|a| (0.0..=1.0).contains(a))
                    .ok_or("`alpha` must be a number from 0 to 1")?,
            };
            let space_id = obj
                .get("colorSpace")
                .and_then(Json::as_str)
                .unwrap_or("srgb");
            let Some(space) = ColorSpace::from_id(space_id) else {
                // An unknown space can still be shown through its sRGB `hex` fallback.
                if let Some(hex) = obj.get("hex").and_then(Json::as_str) {
                    let c = Color::parse_hex(hex)
                        .ok_or_else(|| format!("`{hex}` is not a hex color"))?;
                    return Ok(SpaceColor::from_color(
                        Color {
                            a: alpha as f32,
                            ..c
                        },
                        ColorSpace::Srgb,
                    ));
                }
                return Err(format!("unknown color space `{space_id}`"));
            };
            let comps = obj
                .get("components")
                .and_then(Json::as_array)
                .filter(|a| a.len() == 3)
                .ok_or("`components` must be a list of 3 numbers")?;
            let mut components = [0.0; 3];
            for (slot, c) in components.iter_mut().zip(comps) {
                *slot = match c {
                    Json::Number(n) => n.as_f64().unwrap_or(0.0),
                    // DTCG `none`: the component is missing; it renders as 0.
                    Json::String(s) if s == "none" => 0.0,
                    other => return Err(format!("`{other}` is not a color component")),
                };
            }
            Ok(SpaceColor::new(space, components, alpha))
        }
        _ => Err("expected a color object or CSS color string".into()),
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

/// Milliseconds. DTCG durations are objects; text such as `150ms`, common in
/// older files, is accepted too.
pub fn parse_duration(value: &Json) -> Result<f64, String> {
    let (n, unit) = match value {
        Json::Object(obj) => {
            let n = obj.get("value").and_then(Json::as_f64);
            let unit = obj.get("unit").and_then(Json::as_str);
            (
                n.ok_or("a duration needs a numeric `value`")?,
                unit.ok_or("a duration needs a `unit`, `ms` or `s`")?,
            )
        }
        Json::String(s) => {
            let s = s.trim();
            // `ms` ends in `s` too.
            ["ms", "s"]
                .into_iter()
                .find_map(|unit| Some((s.strip_suffix(unit)?.trim().parse().ok()?, unit)))
                .ok_or_else(|| format!("`{s}` is not a duration"))?
        }
        _ => {
            return Err("expected a duration, such as { \"value\": 150, \"unit\": \"ms\" }".into());
        }
    };
    let ms = match unit {
        "ms" => n,
        "s" => n * 1000.0,
        other => return Err(format!("unsupported unit `{other}`; use `ms` or `s`")),
    };
    if !ms.is_finite() || ms < 0.0 {
        return Err("a duration can't be less than 0".into());
    }
    Ok(ms)
}

/// The x and y of a cubic Bézier curve's two control points.
pub fn parse_cubic_bezier(value: &Json) -> Result<[f64; 4], String> {
    let numbers: Option<Vec<f64>> = value
        .as_array()
        .and_then(|list| list.iter().map(Json::as_f64).collect());
    let curve: [f64; 4] = numbers
        .and_then(|n| n.try_into().ok())
        .ok_or("expected an easing curve as four numbers, [x1, y1, x2, y2]")?;
    if [curve[0], curve[2]]
        .iter()
        .any(|x| !(0.0..=1.0).contains(x))
    {
        return Err(
            "both x values of an easing curve, the first and third numbers, must be from 0 to 1"
                .into(),
        );
    }
    Ok(curve)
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
    fn colors_in_any_dtcg_space() {
        let s = set(json!({ "color": { "$type": "color",
            "oklch": { "$value": { "colorSpace": "oklch", "components": [0.62796, 0.25768, 29.2339] } },
            "p3": { "$value": { "colorSpace": "display-p3", "components": [1, 0, 0], "alpha": 0.5 } },
            "grey": { "$value": { "colorSpace": "hsl", "components": ["none", 0, 50] } },
            "css": { "$value": "oklch(0.7 0.1 200)" },
            "future": { "$value": { "colorSpace": "cmyk", "components": [0, 1, 1], "hex": "#ff0000" } },
            "bad": { "$value": { "colorSpace": "cmyk", "components": [0, 1, 1] } },
            "short": { "$value": { "colorSpace": "oklch", "components": [0.5, 0.1] } }
        } }));
        assert_eq!(s.color("color.oklch").unwrap().to_hex(), "#ff0000");
        let p3 = s.space_color("color.p3").unwrap();
        assert_eq!(p3.space, ColorSpace::DisplayP3);
        assert!(!p3.in_gamut(ColorSpace::Srgb));
        assert_eq!(s.color("color.p3").unwrap().a, 0.5);
        assert_eq!(s.color("color.grey").unwrap().to_hex(), "#808080");
        assert_eq!(s.space_color("color.css").unwrap().space, ColorSpace::Oklch);
        assert_eq!(s.color("color.future").unwrap().to_hex(), "#ff0000");
        assert!(s.color("color.bad").is_err());
        assert!(s.color("color.short").is_err());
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
