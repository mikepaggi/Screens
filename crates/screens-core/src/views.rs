//! Screens that are the same view on different platforms, such as the main
//! window on a Mac and on an iPad: each names the view and its platform.

use crate::diagnostic::Diagnostic;
use crate::model::{Area, Screen};
use crate::project::{Loaded, Project};
use serde::Serialize;

/// The token collection whose modes are platforms, when a project has one.
const PLATFORM_COLLECTION: &str = "platform";

/// The view a screen is a version of, and the platform it is for.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Version<'a> {
    pub view: &'a str,
    pub platform: &'a str,
}

/// Another screen of the same view.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct OtherPlatform<'a> {
    pub platform: &'a str,
    pub screen: &'a str,
}

fn own(screen: &Screen) -> Option<Version<'_>> {
    Some(Version {
        view: screen.view.as_deref()?,
        platform: screen.platform.as_deref()?,
    })
}

impl Project {
    /// The view and platform of a screen, if it says both. An exploration of a
    /// production screen has that screen's.
    pub fn version_of(&self, id: &str) -> Option<Version<'_>> {
        let loaded = self.screen(id)?;
        match &loaded.doc.explores {
            Some(explored) if loaded.area() == Area::Exploration => self
                .is_production(explored)
                .then(|| own(&self.screens[explored].doc))?,
            _ => own(&loaded.doc),
        }
    }

    /// The production screens of a production screen's view, one for each
    /// platform, in display order. None for a screen in no view, or a second
    /// one for its platform.
    pub fn platforms_of(&self, id: &str) -> Vec<OtherPlatform<'_>> {
        let Some(this) = self.version_of(id) else {
            return Vec::new();
        };
        let mut all: Vec<OtherPlatform> = Vec::new();
        for screen in self.ordered_screens() {
            if let Some(v) = own(&screen.doc)
                && v.view == this.view
                && all.iter().all(|o| o.platform != v.platform)
            {
                all.push(OtherPlatform {
                    platform: v.platform,
                    screen: &screen.doc.id,
                });
            }
        }
        if all.iter().all(|o| o.screen != id) {
            all.clear();
        }
        all
    }

    /// The production screens of the same view for other platforms, in display
    /// order. For an exploration, those of the screen it explores.
    pub fn other_platforms(&self, id: &str) -> Vec<OtherPlatform<'_>> {
        let Some(this) = self.version_of(id) else {
            return Vec::new();
        };
        self.ordered_screens()
            .into_iter()
            .filter_map(|s| Some((s.doc.id.as_str(), own(&s.doc)?)))
            .filter(|(_, v)| v.view == this.view && v.platform != this.platform)
            .map(|(screen, v)| OtherPlatform {
                platform: v.platform,
                screen,
            })
            .collect()
    }
}

/// Problems with the view and platform a screen names.
pub(crate) fn check(project: &Project, loaded: &Loaded<Screen>) -> Vec<Diagnostic> {
    let screen = &loaded.doc;
    let file = loaded.path.as_str();
    let mut diags = Vec::new();
    let fields = [("view", &screen.view), ("platform", &screen.platform)];
    for (field, value) in fields {
        if let Some(value) = value
            && !crate::edit::is_plain_id(value)
        {
            let message = format!("`{field}` is `{value}`: use letters, digits, `-` and `_`");
            diags.push(Diagnostic::error("bad-id", message).in_file(file));
        }
    }
    let exploration = loaded.area() == Area::Exploration;
    if exploration && let Some(explored) = &screen.explores {
        if fields.iter().any(|(_, value)| value.is_some()) {
            let message = format!(
                "`view` and `platform` are ignored here: an exploration has those of `{explored}`, the screen it explores"
            );
            diags.push(Diagnostic::warning("view", message).in_file(file));
        }
    } else if let Some((has, needs)) = match fields.map(|(_, value)| value.is_some()) {
        [true, false] => Some(("view", "platform")),
        [false, true] => Some(("platform", "view")),
        _ => None,
    } {
        let message = format!(
            "`{has}` needs `{needs}` too: without both, the screen is not linked to its other platforms"
        );
        diags.push(Diagnostic::warning("view", message).in_file(file));
    }
    let Some(version) = project.version_of(&screen.id) else {
        return diags;
    };
    if !exploration {
        for other in project.ordered_screens() {
            if other.doc.id != screen.id && own(&other.doc) == Some(version) {
                let message = format!(
                    "`{}` is already the view `{}` for `{}`: a view has one production screen for each platform",
                    other.doc.id, version.view, version.platform
                );
                diags.push(Diagnostic::error("view-duplicate", message).in_file(file));
            }
        }
    }
    // The platform never picks the mode, so say when they don't agree.
    let system = &project.modes;
    if system
        .problem(PLATFORM_COLLECTION, version.platform)
        .is_none()
    {
        let used = crate::modes::screen_modes(project, screen, None);
        if let Some(mode) = used.get(PLATFORM_COLLECTION)
            && mode != version.platform
        {
            let message = format!(
                "the screen is for `{}` but uses the mode `{mode}` of the collection `{PLATFORM_COLLECTION}`: set that mode to `{}`",
                version.platform, version.platform
            );
            diags.push(Diagnostic::warning("platform-mode", message).in_file(file));
        }
    }
    diags
}
