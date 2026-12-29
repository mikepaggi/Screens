//! Finds the token for a value of a page. Only a sure one counts: the one token
//! that has the value, or of several, the one whose CSS variable the page's own
//! rules use there.

use super::dark::Seen;
use super::{Links, Unclear, css_color};
use crate::color::Color;
use crate::import;
use crate::model::{ColorValue, NumValue};
use crate::modes;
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
    /// The tokens as they are in the project's dark mode, if it has one.
    dark_tokens: Option<Arc<TokenSet>>,
    /// By layer, how many values refer to a token, and how many no token has.
    pub counts: BTreeMap<String, (usize, usize)>,
    /// What the page has in dark where a token is used.
    pub dark: Seen,
    /// By field, value and tokens.
    unclear: BTreeMap<(String, String, Vec<String>), Vec<String>>,
}

/// Where a value is.
pub(super) struct Place<'a> {
    pub layer: &'a str,
    pub field: &'static str,
    /// The CSS variables that rules for it use.
    pub variables: &'a [String],
    /// The same place in the page's dark appearance, if that was captured.
    pub dark: Option<InDark<'a>>,
}

/// A color as it is in the page's dark appearance.
#[derive(Clone, Copy)]
pub(super) struct InDark<'a> {
    /// None when it has no color there.
    pub color: Option<&'a str>,
    pub variables: &'a [String],
}

impl Linker {
    /// For a page of this width, as some tokens can change with it.
    pub fn new(project: &Project, width: f64) -> Linker {
        let modes = modes::at_width(project, width, None);
        let tokens = project.tokens_in(&modes);
        let dark_tokens = import::dark_mode(project).map(|(collection, mode)| {
            let mut modes = modes.clone();
            modes.insert(collection, mode);
            project.tokens_in(&modes)
        });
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
            dark_tokens,
            counts: BTreeMap::new(),
            dark: Seen::default(),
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
        let in_dark = place.dark.and_then(|d| Some(bytes(css_color(d.color?)?.1)));
        // Of several, the one that has the page's dark color too.
        let dark_tokens = self.dark_tokens.clone();
        let fits = |path: &str| {
            let value = dark_tokens.as_ref().and_then(|t| t.color(path).ok());
            in_dark.is_some() && value.map(bytes) == in_dark
        };
        let token = self.choose(found, &text, place, fits);
        if let Some(dark) = &place.dark {
            self.dark
                .note(token.as_deref(), wanted, dark, in_dark, place);
        }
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
        match self.choose(found, &value.to_string(), place, |_| false) {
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
            dark: None,
        };
        let size = look.font_size.unwrap_or_default();
        let family = look.font_family.as_deref().unwrap_or_default();
        self.choose(found, &format!("{family} {size}"), &place, |_| false)
    }

    /// The token for a value, of those that have it. `fits` says whether one is
    /// right in another way too, for when its name doesn't settle it.
    fn choose(
        &mut self,
        mut found: Vec<String>,
        value: &str,
        place: &Place,
        fits: impl Fn(&str) -> bool,
    ) -> Option<String> {
        if found.len() > 1 {
            let named = |path: &&String| place.variables.iter().any(|v| is_variable(path, v));
            let by_rule: Vec<String> = found.iter().filter(named).cloned().collect();
            let fitting: Vec<String> = found.iter().filter(|p| fits(p)).cloned().collect();
            if by_rule.len() == 1 {
                found = by_rule;
            } else if fitting.len() == 1 {
                found = fitting;
            }
        }
        let counts = self.counts.entry(place.layer.to_owned()).or_default();
        match found.as_slice() {
            [] => {
                counts.1 += 1;
                None
            }
            [path] => {
                counts.0 += 1;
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

pub(super) fn bytes(c: Color) -> [u8; 4] {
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
