//! Finds the token for a value of a page. Only a sure one counts: the one token
//! that has the value, or of several, the one whose CSS variable the page's own
//! rules use there.

use super::{Links, Unclear, css_color};
use crate::color::Color;
use crate::model::{ColorValue, Modes, NumValue};
use crate::project::Project;
use crate::tokens::{ROOT, TokenSet, Typography};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

pub(super) struct Linker {
    tokens: Arc<TokenSet>,
    /// By field, the tokens a value of it can be linked to.
    colors: HashMap<&'static str, Vec<(String, [u8; 4])>>,
    sizes: HashMap<&'static str, Vec<(String, f64)>>,
    typography: Vec<(String, Typography)>,
    pub linked: usize,
    pub raw: usize,
    /// By field, value and tokens.
    unclear: BTreeMap<(String, String, Vec<String>), Vec<String>>,
}

/// Where a value is.
pub(super) struct Place<'a> {
    pub layer: &'a str,
    pub field: &'static str,
    /// The CSS variables that rules for it use.
    pub variables: &'a [String],
}

impl Linker {
    pub fn new(project: &Project) -> Linker {
        let tokens = project.tokens_in(&Modes::new());
        let mut colors = HashMap::new();
        for field in ["fill", "stroke", "style.color"] {
            let found = candidates(&tokens, field, |path| tokens.color(path).ok().map(bytes));
            colors.insert(field, found);
        }
        let mut sizes = HashMap::new();
        let fields = [
            "radius",
            "strokeWidth",
            "layout.gap",
            "layout.padding",
            "style.fontSize",
        ];
        for field in fields {
            let found = candidates(&tokens, field, |path| tokens.dimension(path).ok());
            sizes.insert(field, found);
        }
        let typography = tokens
            .tokens
            .keys()
            .filter_map(|path| Some((path.clone(), tokens.typography(path).ok()?)))
            .collect();
        Linker {
            tokens,
            colors,
            sizes,
            typography,
            linked: 0,
            raw: 0,
            unclear: BTreeMap::new(),
        }
    }

    pub fn tokens(&self) -> &TokenSet {
        &self.tokens
    }

    /// A color, or none when it can't be read.
    pub fn color(&mut self, css: &str, place: &Place) -> Option<ColorValue> {
        let (text, color) = css_color(css)?;
        let wanted = bytes(color);
        let all = self.colors.get(place.field).into_iter().flatten();
        let found: Vec<String> = all
            .filter(|(_, c)| *c == wanted)
            .map(|(p, _)| p.clone())
            .collect();
        let token = self.choose(found, &text, place);
        Some(ColorValue(token.unwrap_or(text)))
    }

    /// A size in points. Zero needs no token.
    pub fn size(&mut self, value: f64, place: &Place) -> NumValue {
        let value = tidy(value);
        if value == 0.0 {
            return NumValue::Num(0.0);
        }
        let all = self.sizes.get(place.field).into_iter().flatten();
        let found: Vec<String> = all
            .filter(|(_, v)| (v - value).abs() < 0.05)
            .map(|(p, _)| p.clone())
            .collect();
        match self.choose(found, &value.to_string(), place) {
            Some(token) => NumValue::Ref(token),
            None => NumValue::Num(value),
        }
    }

    /// The typography token that says all of a text's look.
    pub fn typography(&mut self, look: &Typography, layer: &str) -> Option<String> {
        let near = |a: Option<f64>, b: Option<f64>, by: f64| match (a, b) {
            (Some(a), Some(b)) => (a - b).abs() <= by,
            // It doesn't say, so it wouldn't look the same for sure.
            _ => false,
        };
        let family = |t: &Typography| t.font_family.as_deref().map(str::to_lowercase);
        let found: Vec<String> = self
            .typography
            .iter()
            .filter(|(_, t)| {
                family(t) == family(look)
                    && near(t.font_size, look.font_size, 0.05)
                    && near(t.font_weight, look.font_weight, 0.5)
                    && near(t.line_height, look.line_height, 0.02)
            })
            .map(|(p, _)| p.clone())
            .collect();
        if found.is_empty() {
            return None;
        }
        let place = Place {
            layer,
            field: "style.typography",
            variables: &[],
        };
        let size = look.font_size.unwrap_or_default();
        let family = look.font_family.as_deref().unwrap_or_default();
        self.choose(found, &format!("{family} {size}"), &place)
    }

    fn choose(&mut self, mut found: Vec<String>, value: &str, place: &Place) -> Option<String> {
        if found.len() > 1 {
            let named = |path: &&String| place.variables.iter().any(|v| is_variable(path, v));
            let by_rule: Vec<String> = found.iter().filter(named).cloned().collect();
            if by_rule.len() == 1 {
                found = by_rule;
            }
        }
        match found.as_slice() {
            [] => {
                self.raw += 1;
                None
            }
            [path] => {
                self.linked += 1;
                Some(format!("{{{path}}}"))
            }
            _ => {
                let key = (place.field.to_owned(), value.to_owned(), found);
                self.unclear
                    .entry(key)
                    .or_default()
                    .push(place.layer.to_owned());
                None
            }
        }
    }

    pub fn unclear(&self) -> Vec<Unclear> {
        let mut list: Vec<Unclear> = self
            .unclear
            .iter()
            .map(|((field, value, tokens), layers)| Unclear {
                field: field.clone(),
                value: value.clone(),
                tokens: tokens.clone(),
                layers: layers.clone(),
            })
            .collect();
        list.sort_by_key(|u| std::cmp::Reverse(u.layers.len()));
        list
    }
}

/// The tokens for a field, with their values. As in the app's pickers, those
/// scoped to the field are its scale, and others count when there are none.
fn candidates<T>(
    tokens: &TokenSet,
    field: &str,
    value: impl Fn(&str) -> Option<T>,
) -> Vec<(String, T)> {
    let all = tokens.for_field(field).unwrap_or_default();
    let scoped = all.iter().any(|t| t.scopes.is_some());
    all.into_iter()
        .filter(|t| !scoped || t.scopes.is_some())
        .filter_map(|t| Some((t.path.clone(), value(&t.path)?)))
        .collect()
}

/// Whether a token is for a CSS variable, such as `color.text.primary` for
/// `color-text-primary`, however either writes its words.
fn is_variable(path: &str, variable: &str) -> bool {
    let plain = |s: &str| -> String {
        let letters = s.chars().filter(|c| c.is_alphanumeric());
        letters.flat_map(char::to_lowercase).collect()
    };
    let path = path.strip_suffix(ROOT).unwrap_or(path);
    plain(path) == plain(variable)
}

fn bytes(c: Color) -> [u8; 4] {
    [c.r, c.g, c.b, c.a].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// Browsers give sizes such as 15.99, from fractions they add up.
pub(super) fn tidy(value: f64) -> f64 {
    let whole = value.round();
    if (value - whole).abs() < 0.13 {
        whole
    } else {
        (value * 100.0).round() / 100.0
    }
}

pub(super) fn variables<'a>(links: &'a Links, field: &str) -> &'a [String] {
    links.get(field).map_or(&[], Vec::as_slice)
}
