//! What a project's design system is made of, and everything about one of its
//! tokens: its value in each mode, the layers that use it and the tokens that
//! refer to it.

use crate::breakpoints::system_breakpoints;
use crate::model::{Component, Modes, Node, Screen, token_ref};
use crate::modes::tidy;
use crate::project::{Project, rel};
use crate::tokens::{Token, TokenError, TokenSet};
use crate::usages::COMPONENT_STATE;
use crate::usages::PlaceKind;
use serde::Serialize;
use serde_json::{Map, Value as Json};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Where a project's tokens come from.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DesignSystem {
    /// The `name` in the resolver file, if it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The resolver file, relative to the project root.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolver: Option<String>,
    /// The folder the project shares it from, if it does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub library: Option<LibraryUse>,
    pub files: Vec<TokenFile>,
    /// How many tokens there are. Less than the sum of `files` when modes give
    /// the same token other values.
    pub tokens: usize,
}

/// The library a project uses. Its files are read-only.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct LibraryUse {
    /// Its folder, relative to the project root.
    pub path: String,
    /// It is not there, or can't be used.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub missing: bool,
    /// The tokens the project gives a value of its own.
    pub overrides: BTreeSet<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct TokenFile {
    /// Relative to the project root.
    pub file: String,
    /// The tokens it gives a value. Without a resolver, one that a later file
    /// sets again counts there.
    pub tokens: usize,
    /// It is the library's, so read-only.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub library: bool,
}

pub fn design_system(project: &Project) -> DesignSystem {
    let mut files: Vec<TokenFile> = project
        .modes
        .sources
        .iter()
        .map(|file| TokenFile {
            file: file.clone(),
            tokens: 0,
            library: project.in_library(file),
        })
        .collect();
    // Each token once for each file: one file can be in several modes.
    let mut counted = BTreeSet::new();
    let mut paths = BTreeSet::new();
    for token in project.every_token() {
        paths.insert(&token.path);
        let file = token_file(project, token);
        if !counted.insert((file.clone(), &token.path)) {
            continue;
        }
        match files.iter_mut().find(|f| f.file == file) {
            Some(f) => f.tokens += 1,
            // Made since the project was read.
            None => files.push(TokenFile {
                library: project.in_library(&file),
                file,
                tokens: 1,
            }),
        }
    }
    DesignSystem {
        name: project.modes.name.clone(),
        description: project.modes.description.clone(),
        resolver: project.modes.file.clone(),
        library: project.library.as_ref().map(|l| LibraryUse {
            path: l.path.clone(),
            missing: project.library_missing(),
            overrides: l.overrides.clone(),
        }),
        files,
        tokens: paths.len(),
    }
}

fn token_file(project: &Project, token: &Token) -> String {
    rel(&tidy(&project.root), &tidy(&token.file))
}

/// A token as it is in one combination of modes.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TokenAt {
    /// The token it refers to, when it has no value of its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
    /// The file that gives it this value, relative to the project root.
    pub file: String,
    /// The value it comes to, as people read it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Why there is no value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// `None` when these modes don't have the token.
pub fn token_at(project: &Project, tokens: &TokenSet, path: &str) -> Option<TokenAt> {
    let token = tokens.get(path)?;
    let (text, problem) = match text(tokens, path) {
        Ok(text) => (Some(text), None),
        Err(e) => (None, Some(e.to_string())),
    };
    Some(TokenAt {
        alias: token.value.as_str().and_then(token_ref).map(str::to_owned),
        file: token_file(project, token),
        text,
        problem,
    })
}

/// A token's value in words: `#2563eb`, `16 pt`, `Inter, 17 pt, weight 600`,
/// `150 ms, curve 0, 0, 0.2, 1`.
pub fn text(tokens: &TokenSet, path: &str) -> Result<String, TokenError> {
    let points = |v: f64| format!("{} pt", short(v));
    let ms = |v: f64| format!("{} ms", short(v));
    let curve = |c: [f64; 4]| c.map(short).join(", ");
    Ok(match tokens.kind_of(path)?.as_deref() {
        Some("color") => tokens.space_color(path)?.to_css(),
        Some("dimension") => points(tokens.dimension(path)?),
        Some("number" | "fontWeight") => short(tokens.number(path)?),
        Some("fontFamily") => tokens.font_family(path)?,
        Some("file") => tokens.image(path)?.0,
        Some("typography") => {
            let t = tokens.typography(path)?;
            let parts = [
                t.font_family,
                t.font_size.map(points),
                t.font_weight.map(|v| format!("weight {}", short(v))),
                t.line_height.map(|v| format!("line height {}", short(v))),
            ];
            parts.into_iter().flatten().collect::<Vec<_>>().join(", ")
        }
        Some("duration") => ms(tokens.duration(path)?),
        Some("cubicBezier") => curve(tokens.cubic_bezier(path)?),
        Some("transition") => {
            let t = tokens.transition(path)?;
            let delay = (t.delay > 0.0).then(|| format!("after {}", ms(t.delay)));
            let easing = format!("curve {}", curve(t.timing_function));
            let parts = [Some(ms(t.duration)), delay, Some(easing)];
            parts.into_iter().flatten().collect::<Vec<_>>().join(", ")
        }
        _ => match tokens.resolve(path)?.1 {
            Json::String(s) => s.clone(),
            other => other.to_string(),
        },
    })
}

/// At most three decimals, and none it doesn't need.
fn short(v: f64) -> String {
    format!("{}", (v * 1000.0).round() / 1000.0)
}

/// The collections that make a difference to a token, with the modes to compare
/// it in: `modes` with one collection changed at a time. Counts a token whose
/// alias, or a part of it, leads to one that changes.
pub fn token_modes(project: &Project, path: &str, modes: &Modes) -> Vec<(String, Vec<Modes>)> {
    let changed = project.modes.changed_by(path);
    let mut out = Vec::new();
    for c in &project.modes.collections {
        let each: Vec<Modes> = c
            .modes
            .iter()
            .map(|mode| {
                let mut modes = modes.clone();
                modes.insert(c.name.clone(), mode.clone());
                modes
            })
            .collect();
        let values: Vec<Option<Result<String, TokenError>>> = each
            .iter()
            .map(|modes| {
                let tokens = project.tokens_in(modes);
                tokens.get(path).map(|_| text(&tokens, path))
            })
            .collect();
        if changed.contains_key(c.name.as_str()) || values.windows(2).any(|v| v[0] != v[1]) {
            out.push((c.name.clone(), each));
        }
    }
    out
}

/// What a token is for, apart from the layers that use it.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TokenUsages {
    /// Screens in screen order, then components, then templates.
    pub uses: Vec<TokenPlace>,
    /// The tokens that refer to it in any mode, whole or for a part.
    pub tokens: Vec<String>,
    /// The breakpoint it is the width of.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub breakpoint: Option<String>,
}

/// A screen, component or template with layers that use a token.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct TokenPlace {
    #[serde(rename = "in")]
    pub kind: PlaceKind,
    pub id: String,
    pub name: String,
    /// In layer order. Never empty.
    pub layers: Vec<TokenUse>,
}

/// One field that is set to the token.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct TokenUse {
    /// The layer. `None` for the screen itself.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// As the format names it, such as `layout.padding.top`.
    pub field: String,
    /// Where the file sets it, when that is not in the base design (or a
    /// component's default props): breakpoints, or a component's prop values as
    /// `prop=value`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub at: Vec<String>,
}

/// Every place that names a token in its file. A layer that uses a token which
/// refers to this one is not listed: that token is, in `tokens`.
pub fn token_usages(project: &Project, path: &str) -> TokenUsages {
    let mut uses = Vec::new();
    let mut add = |kind, id: &str, name: &str, layers: Vec<TokenUse>| {
        if !layers.is_empty() {
            uses.push(TokenPlace {
                kind,
                id: id.to_owned(),
                name: name.to_owned(),
                layers,
            });
        }
    };
    let screens = project.ordered_screens().into_iter();
    for s in screens.chain(project.explorations()) {
        let layers = in_screen(&s.doc, path);
        add(PlaceKind::Screen, &s.doc.id, &s.doc.name, layers);
    }
    for c in project.components.values() {
        let layers = in_component(&c.doc, path);
        add(PlaceKind::Component, &c.doc.id, &c.doc.name, layers);
    }
    for t in project.templates.values() {
        let layers = in_screen(&t.doc, path);
        add(PlaceKind::Template, &t.doc.id, &t.doc.name, layers);
    }
    let tokens: BTreeSet<&String> = project
        .every_token()
        .filter(|t| names(&t.value, path))
        .map(|t| &t.path)
        .collect();
    let (breakpoints, _) = system_breakpoints(project);
    TokenUsages {
        uses,
        tokens: tokens.into_iter().cloned().collect(),
        breakpoint: breakpoints
            .into_iter()
            .find(|b| !b.default && b.token == path)
            .map(|b| b.name),
    }
}

fn is_ref(value: &Json, path: &str) -> bool {
    value.as_str().and_then(token_ref) == Some(path)
}

fn names(value: &Json, path: &str) -> bool {
    match value {
        Json::Array(all) => all.iter().any(|v| names(v, path)),
        Json::Object(all) => all.values().any(|v| names(v, path)),
        _ => is_ref(value, path),
    }
}

fn in_screen(screen: &Screen, path: &str) -> Vec<TokenUse> {
    let mut found = Found::new(path);
    if let Some(fill) = &screen.fill {
        let fill = serde_json::to_value(fill).expect("values always serialize");
        if is_ref(&fill, path) {
            found.add(None, "fill", None);
        }
    }
    screen.children.iter().for_each(|node| found.node(node));
    for (name, at) in &screen.breakpoints {
        found.overrides(&at.overrides, name);
    }
    for (name, state) in &screen.states {
        found.overrides(&state.overrides, &format!("state={name}"));
    }
    found.done()
}

fn in_component(component: &Component, path: &str) -> Vec<TokenUse> {
    let mut found = Found::new(path);
    found.node(&component.root);
    for (prop, values) in &component.variants {
        for (value, overrides) in values {
            found.overrides(overrides, &format!("{prop}={value}"));
        }
    }
    for (name, state) in &component.states {
        let label = format!("{COMPONENT_STATE}{name}");
        found.overrides(&state.overrides, &label);
        for (prop, values) in &state.variants {
            for (value, overrides) in values {
                found.overrides(overrides, &format!("{label}, {prop}={value}"));
            }
        }
    }
    found.done()
}

/// The layer (`None` for the screen), and where it sets a field to the token
/// (`None` for the base design).
type SetAt = (Option<String>, Vec<Option<String>>);

/// The uses in one file, by the place of the layer in it and the field.
struct Found<'a> {
    path: &'a str,
    /// Each layer's place and name.
    layers: HashMap<String, (usize, Option<String>)>,
    uses: BTreeMap<(usize, String), SetAt>,
}

impl<'a> Found<'a> {
    fn new(path: &'a str) -> Self {
        Found {
            path,
            layers: HashMap::new(),
            uses: BTreeMap::new(),
        }
    }

    fn add(&mut self, layer: Option<&str>, field: &str, at: Option<&str>) {
        // The screen itself comes first.
        let place = match layer {
            None => 0,
            Some(id) => match self.layers.get(id) {
                Some((place, _)) => *place,
                // Overrides of a layer that is gone change nothing.
                None => return,
            },
        };
        let entry = self.uses.entry((place, field.to_owned()));
        let (_, all) = entry.or_insert_with(|| (layer.map(str::to_owned), Vec::new()));
        all.push(at.map(str::to_owned));
    }

    fn node(&mut self, node: &Node) {
        let place = self.layers.len() + 1;
        self.layers
            .insert(node.id.clone(), (place, node.name.clone()));
        let own = Node {
            children: Vec::new(),
            ..node.clone()
        };
        if let Json::Object(fields) = serde_json::to_value(own).expect("layers always serialize") {
            self.fields(&node.id, "", &fields, None);
        }
        node.children.iter().for_each(|child| self.node(child));
    }

    fn overrides(&mut self, overrides: &BTreeMap<String, Map<String, Json>>, at: &str) {
        for (id, fields) in overrides {
            self.fields(id, "", fields, Some(at));
        }
    }

    fn fields(&mut self, id: &str, prefix: &str, fields: &Map<String, Json>, at: Option<&str>) {
        for (key, value) in fields {
            // Words, which show braces as they are.
            if prefix.is_empty() && ["text", "name", "a11y"].contains(&key.as_str()) {
                continue;
            }
            let field = if prefix.is_empty() {
                key.clone()
            } else {
                format!("{prefix}.{key}")
            };
            match value {
                Json::Object(parts) => self.fields(id, &field, parts, at),
                _ if is_ref(value, self.path) => self.add(Some(id), &field, at),
                _ => {}
            }
        }
    }

    fn done(self) -> Vec<TokenUse> {
        let layers = &self.layers;
        self.uses
            .into_iter()
            .map(|((_, field), (id, at))| TokenUse {
                name: id.as_ref().and_then(|id| layers[id].1.clone()),
                id,
                field,
                at: if at.contains(&None) {
                    Vec::new()
                } else {
                    at.into_iter().flatten().collect()
                },
            })
            .collect()
    }
}
