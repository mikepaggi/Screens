//! First-time project setup, in three steps a front end runs in order:
//!
//! 1. [`scan`] reads a folder and reports the apps and tokens in it.
//! 2. [`suggest`] turns that into a [`Setup`] to show, with a reason for each
//!    value. A person can change any of them. [`plan`] does it with the answers
//!    already known.
//! 3. [`create`] writes the project once they confirm.
//!
//! Only `create` writes anything. The front end picks the folder to scan, and
//! the project's too, or takes the default of [`suggest_in_default_folder`].
//!
//! A project that exists is never set up again. [`plan_platform`] and
//! [`add_platform`] give it what another platform needs, and [`app_screens`]
//! lists the screens its app has, with those it doesn't have yet.

mod create;
mod detect;
mod import_request;
mod lookalikes;
mod pages;
mod plan;
mod platform;
mod scan;
pub mod starter;
mod suggest;
mod swiftui;
mod themes;

pub use create::{Created, create, create_with, in_the_way};
pub use detect::{FoundApp, FoundTokens, TokenKind};
pub use import_request::{IMPORTED, ImportRequestError, ScreenChoice, import_request};
pub use lookalikes::{Kind as LooksLikeKind, LooksLikeTokens, TokenHelp};
pub use pages::{
    AppPages, AppScreen, AppScreens, AppScreensError, OpensAs, app_screens, find_app_screens,
};
pub use plan::{Answers, Start, TokenChoice, plan};
pub use platform::{
    FileProblems, PlatformChange, PlatformPlan, TOUCH_TARGET, add_platform, plan_platform,
    platform_files,
};
pub use scan::{Found, Limits, Skipped, projects_near, scan, scan_with};
pub use suggest::{
    Choices, Reason, Suggestion, code_root, default_parent, folder_in, suggest,
    suggest_in_default_folder,
};

use crate::diagnostic::Diagnostic;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// A platform setup knows how to start a design for. To add one: a variant, its
/// [`Profile`], and a detector in `setup/detect.rs`.
///
/// In the order to design them by default when several are found: a screen's
/// base design is its narrowest layout, so narrow ones come first.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Ios,
    Web,
    /// Phones and tablets: an app's build files don't say which it is for.
    Android,
    Ipados,
    Macos,
}

/// What a platform suggests.
#[derive(Clone, Copy, Debug)]
pub struct Profile {
    pub label: &'static str,
    /// Size of a first screen.
    pub screen: Size,
    /// Recommended target size, in points.
    pub touch_target: f64,
    /// Widths its layouts change at. Those no wider than the first screen are
    /// not suggested.
    pub breakpoints: &'static [(&'static str, f64)],
}

impl Platform {
    pub fn profile(self) -> Profile {
        let (label, width, height, touch_target, breakpoints): (_, _, _, _, &'static [_]) =
            match self {
                Platform::Ios => ("iOS", 390.0, 844.0, 44.0, &[]),
                Platform::Web => ("Web", 390.0, 844.0, 44.0, &[("md", 768.0), ("lg", 1024.0)]),
                // Android's accessibility guidelines ask for at least 48 dp:
                // https://developer.android.com/guide/topics/ui/accessibility/apps
                // The widths are where its medium and expanded window size
                // classes start.
                Platform::Android => (
                    "Android",
                    412.0,
                    915.0,
                    48.0,
                    &[("md", 600.0), ("lg", 840.0)],
                ),
                Platform::Ipados => (
                    "iPadOS",
                    820.0,
                    1180.0,
                    44.0,
                    &[("md", 768.0), ("lg", 1024.0)],
                ),
                // Apple's guidelines give 28 pt as the default size of a control
                // on a Mac, where a pointer is used.
                Platform::Macos => ("macOS", 1280.0, 800.0, 28.0, &[("lg", 1024.0)]),
            };
        Profile {
            label,
            screen: Size { width, height },
            touch_target,
            breakpoints,
        }
    }

    pub fn label(self) -> &'static str {
        self.profile().label
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

/// A breakpoint of the design system: a name and where it starts, in points.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BreakpointWidth {
    pub name: String,
    pub min_width: f64,
}

/// Where the design system comes from.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", tag = "kind", deny_unknown_fields)]
pub enum TokenSource {
    /// The starter tokens, with the components and templates made for them.
    Starter,
    /// Tokens copied from CSS or DTCG files.
    Import { files: Vec<PathBuf> },
    /// No tokens yet.
    None,
}

/// What the project has in it to begin with.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", tag = "kind", deny_unknown_fields)]
pub enum Content {
    /// The starter screens. They need the starter tokens.
    Starter,
    /// One screen from a starter template, `form` or `list`. Needs the starter
    /// tokens too.
    Template { id: String },
    /// One empty screen.
    Blank,
}

/// Everything [`create`] needs. Get one from [`suggest`], or fill it in.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Setup {
    pub name: String,
    /// The project folder itself, such as `design/app.screens`.
    pub folder: PathBuf,
    /// The platforms the other values were suggested for, the one to design
    /// first in front. The file format has no field for them, so they are not
    /// saved.
    #[serde(default)]
    pub platforms: Vec<Platform>,
    /// Size of the first screen, and of the starter screens and templates.
    pub screen: Size,
    /// The design system's breakpoints. With none, the format's defaults apply.
    #[serde(default)]
    pub breakpoints: Vec<BreakpointWidth>,
    pub min_touch_target: f64,
    pub tokens: TokenSource,
    pub content: Content,
    /// The manifest's `codeRoot`. Left out unless the front end sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code_root: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum SetupError {
    /// A value of the [`Setup`] or [`Choices`]. `field` is its name as in JSON,
    /// so a form can show the reason next to it.
    #[error("{field}: {reason}")]
    Invalid { field: &'static str, reason: String },
    #[error("{0} is not a folder")]
    NotAFolder(PathBuf),
    /// Files or folders a new project would replace. Nothing was written.
    #[error("{} already has {}; choose another folder", folder.display(), names.join(", "))]
    InTheWay { folder: PathBuf, names: Vec<String> },
    /// The project would have had errors, so it was not created.
    #[error("the project would not be valid: {}", .0.iter().map(|d| d.message.as_str()).collect::<Vec<_>>().join("; "))]
    Check(Vec<Diagnostic>),
    #[error("{}: {source}", path.display())]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
}

impl SetupError {
    fn invalid(field: &'static str, reason: impl Into<String>) -> Self {
        SetupError::Invalid {
            field,
            reason: reason.into(),
        }
    }

    /// For `map_err`: an I/O error with the path it happened at.
    fn at(path: &std::path::Path) -> impl FnOnce(std::io::Error) -> Self {
        let path = path.to_owned();
        move |source| SetupError::Io { path, source }
    }
}
