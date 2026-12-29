//! Dark values the project has already for tokens that an import brings.

use super::{DarkPlace, ImportError, stem};
use crate::modes;
use crate::project::Project;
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
