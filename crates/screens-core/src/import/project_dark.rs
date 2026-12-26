//! Dark values the project has already for tokens that an import brings.

use super::{Converted, DarkPlace, ImportError, stem, token_set};
use crate::modes;
use crate::project::Project;
use serde_json::{Map, Value as Json};
use std::collections::BTreeSet;
use std::path::Path;

/// The tokens that the project's dark mode changes, without what an earlier
/// import called `name` put there.
pub(super) fn project_dark(root: &Path, name: &str) -> Result<BTreeSet<String>, ImportError> {
    let project = Project::open(root).map_err(|e| ImportError::Invalid(e.to_string()))?;
    // With the modes of a library, the project's own tokens win in all of them.
    Ok(match DarkPlace::find(&project, stem(name)) {
        Ok(place) if !place.new => {
            modes::changed_without(&project, &place.collection, &place.mode, &place.file)
        }
        _ => BTreeSet::new(),
    })
}

/// Adds the values that are the same in both themes to the dark ones, for the
/// tokens in `has_dark`. Otherwise the project's dark value would stay.
pub(super) fn keep_same(
    converted: &mut Converted,
    has_dark: &BTreeSet<String>,
) -> Result<(), ImportError> {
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
