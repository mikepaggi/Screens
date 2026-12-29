//! What a page's dark appearance says about the project's tokens. A capture in
//! dark never changes the screen: where a token is used, the color the page has
//! there is the token's value in dark mode, if the project has none yet.

use super::link::{InDark, Place, bytes};
use super::{CaptureError, css_color};
use crate::edit::token_value_for;
use crate::import;
use crate::modes::aliases;
use crate::project::Project;
use serde::Serialize;
use serde_json::{Map, Value as Json, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// The name of the file for the dark values of captured pages.
const STEM: &str = "captured";

type Rgba = [u8; 4];

/// The colors a page has in dark, by the token that is used there.
#[derive(Clone, Debug, Default)]
pub(super) struct Seen {
    tokens: BTreeMap<String, Uses>,
    /// Layers with a color of no token, that is another one in dark.
    pub raw: BTreeSet<String>,
    /// Layers where the page's rules use another variable in dark.
    pub swapped: BTreeSet<String>,
}

#[derive(Clone, Debug, Default)]
struct Uses {
    light: Rgba,
    /// By color, as it is written, with the layers that have it.
    dark: BTreeMap<Rgba, (String, BTreeSet<String>)>,
}

impl Seen {
    /// Notes the color that a layer has in dark, where it has `light` and maybe
    /// a token (`{color.page}`) otherwise.
    pub fn note(
        &mut self,
        token: Option<&str>,
        light: Rgba,
        dark: &InDark,
        color: Option<Rgba>,
        place: &Place,
    ) {
        let layer = place.layer.to_owned();
        let differs = color != Some(light);
        let path = token.and_then(crate::model::token_ref);
        let (Some(path), Some(color)) = (path, color) else {
            if differs {
                self.raw.insert(layer);
            }
            return;
        };
        let names = |list: &[String]| list.iter().cloned().collect::<BTreeSet<_>>();
        if names(dark.variables) != names(place.variables) {
            // The rule takes another token there, so this one says nothing.
            if differs {
                self.swapped.insert(layer);
            }
            return;
        }
        let uses = self.tokens.entry(path.to_owned()).or_default();
        uses.light = light;
        let written = dark.color.and_then(css_color).map(|(text, _)| text);
        let (_, layers) = uses
            .dark
            .entry(color)
            .or_insert_with(|| (written.unwrap_or_default(), BTreeSet::new()));
        layers.insert(layer);
    }

    /// Adds what another width of the page, or another screen, has.
    pub fn add(&mut self, other: &Seen) {
        self.raw.extend(other.raw.iter().cloned());
        self.swapped.extend(other.swapped.iter().cloned());
        for (path, uses) in &other.tokens {
            let own = self.tokens.entry(path.clone()).or_default();
            own.light = uses.light;
            for (color, (text, layers)) in &uses.dark {
                let entry = own.dark.entry(*color);
                let (_, all) = entry.or_insert_with(|| (text.clone(), BTreeSet::new()));
                all.extend(layers.iter().cloned());
            }
        }
    }
}

/// A token whose value in dark mode was left as it is.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LeftInDark {
    pub token: String,
    /// `different` when the project has another value already, or `several` when
    /// the page has several colors where it is used.
    pub why: &'static str,
    /// What the page has.
    pub values: Vec<String>,
    /// What to tell a person.
    pub text: String,
}

/// What a page's dark appearance says about the tokens.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dark {
    /// The values to add in the dark mode, as CSS colors.
    pub set: BTreeMap<String, String>,
    pub left: Vec<LeftInDark>,
}

/// Works out which values the dark mode lacks. One that is there is kept.
pub(super) fn values(project: &Project, seen: &Seen) -> Dark {
    let mode = import::dark_mode(project);
    let modes = mode.iter().cloned().collect();
    let tokens = project.tokens_in(&modes);
    let has_own = |path: &str| {
        mode.as_ref().is_some_and(|(collection, mode)| {
            let varies = project.modes.varies_with(path);
            let with = varies.get(collection.as_str());
            with.is_some_and(|all| all.contains(&mode.as_str()))
        })
    };
    let mut out = Dark::default();
    // Those that are the same in dark, as the page shows them.
    let mut same = Vec::new();
    for (path, uses) in &seen.tokens {
        let texts = || uses.dark.values().map(|(text, _)| text.clone()).collect();
        let mut left = |why, text: String| {
            out.left.push(LeftInDark {
                token: path.clone(),
                why,
                values: texts(),
                text,
            });
        };
        let [(color, (text, _))] = &uses.dark.iter().collect::<Vec<_>>()[..] else {
            let all = texts().join(" and ");
            left("several", format!("{path} is {all} on the page in dark"));
            continue;
        };
        if has_own(path) {
            let own = tokens.color(path).ok();
            if own.map(bytes) != Some(**color) {
                let own = own.map_or("another color".into(), |c| c.to_hex());
                left(
                    "different",
                    format!("{path} is {text} on the page in dark, and stays {own}"),
                );
            }
        } else if **color == uses.light {
            same.push((path, text));
        } else {
            out.set.insert(path.clone(), text.clone());
        }
    }
    // One that refers to a token which changes would change with it.
    loop {
        let follows = |path: &str| {
            let mut paths = vec![path.to_owned()];
            let mut next = 0;
            while let Some(at) = paths.get(next).cloned() {
                next += 1;
                let to = tokens.get(&at).map(|t| aliases(&t.value));
                for to in to.unwrap_or_default() {
                    if out.set.contains_key(to) {
                        return true;
                    }
                    if !paths.iter().any(|p| p == to) {
                        paths.push(to.to_owned());
                    }
                }
            }
            false
        };
        let Some(i) = same.iter().position(|(path, _)| follows(path)) else {
            return out;
        };
        let (path, text) = same.remove(i);
        out.set.insert(path.clone(), text.clone());
    }
}

/// The files that [`set_dark`] can write. Absolute.
pub fn dark_files(project: &Project) -> Vec<PathBuf> {
    import::imported_files(project, STEM)
}

/// The dark mode that values were added to.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct DarkPlace {
    pub collection: String,
    pub mode: String,
}

/// The project's dark mode, if it has one.
pub fn dark_place(project: &Project) -> Option<DarkPlace> {
    let (collection, mode) = import::dark_mode(project)?;
    Some(DarkPlace { collection, mode })
}

/// Adds values to the project's dark mode, in a file of their own. A project
/// without one gets it. The inner error says why it can't have them.
pub fn set_dark(
    project: &mut Project,
    values: &BTreeMap<String, String>,
) -> Result<Result<DarkPlace, String>, CaptureError> {
    let invalid = |e: String| CaptureError::Invalid(e);
    let file = match import::dark_file(project, STEM) {
        Ok(file) => file,
        Err(why) => return Ok(Err(why.to_owned())),
    };
    // What earlier pages added stays.
    let mut doc: Json = match std::fs::read_to_string(&file) {
        Ok(text) => {
            serde_json::from_str(&text).map_err(|e| invalid(format!("{}: {e}", file.display())))?
        }
        Err(_) => json!({}),
    };
    for (path, css) in values {
        let (kind, value) = token_value_for("fill", &Json::from(css.as_str()))?;
        let mut at = &mut doc;
        for part in path.split('.') {
            let group = at
                .as_object_mut()
                .ok_or_else(|| invalid(format!("{}: `{path}` has no place", file.display())))?;
            at = group
                .entry(part)
                .or_insert_with(|| Json::Object(Map::new()));
        }
        at["$type"] = Json::from(kind);
        at["$value"] = value;
    }
    let added = import::add_dark(&project.root, STEM, &doc, Vec::new(), true)
        .map_err(|e| invalid(e.to_string()))?;
    let place = match added {
        Ok(mode) => DarkPlace {
            collection: mode.collection,
            mode: mode.mode,
        },
        Err(why) => return Ok(Err(why)),
    };
    let root = project.root.clone();
    *project = Project::open(root).map_err(|e| invalid(e.to_string()))?;
    Ok(Ok(place))
}
