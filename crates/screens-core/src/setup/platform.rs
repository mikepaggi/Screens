//! Adds a platform to a project that exists: the breakpoints and the smallest
//! touch target setup would have given it. It only adds breakpoints and raises
//! the target. People's own values, and every screen, stay as they are.

use super::{Platform, Profile, SetupError};
use crate::breakpoints::{self, system_breakpoints};
use crate::diagnostic::Diagnostic;
use crate::edit;
use crate::model::Area;
use crate::project::{MANIFEST_FILE, Project};
use crate::resolve::TextMeasurer;
use crate::validate::validate_project_in_source;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The [`PlatformChange::id`] of a larger touch target. A breakpoint's is the
/// path of its token.
pub const TOUCH_TARGET: &str = "minTouchTarget";

/// What adding a platform would do, to show before [`add_platform`] does it.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PlatformPlan {
    pub platform: Platform,
    pub label: &'static str,
    /// Each can be left out. With none, the project already suits the platform.
    pub changes: Vec<PlatformChange>,
    /// What stays as it is although the platform suggests something else, and
    /// what follows from the changes.
    pub notes: Vec<String>,
    /// Problems the included changes bring that weren't there before, by file.
    pub problems: Vec<FileProblems>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlatformChange {
    /// Names the change when choosing some: `breakpoint.md` or [`TOUCH_TARGET`].
    pub id: String,
    /// The change in words.
    pub message: String,
    /// The value now. None for a new breakpoint.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<f64>,
    pub to: f64,
    /// False when it was left out.
    pub included: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FileProblems {
    pub file: String,
    /// The name of the screen or component, or else the file.
    pub name: String,
    /// The screen's id, when it is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen: Option<String>,
    pub diagnostics: Vec<Diagnostic>,
}

/// What would change, before any is left out.
struct Differences {
    /// New breakpoints: token path, name and width.
    breakpoints: Vec<(String, String, f64)>,
    /// Built-in breakpoints that screens use. The first token replaces all the
    /// built-in ones, so these are written with it.
    keep: Vec<(String, f64)>,
    /// From and to.
    target: Option<(f64, f64)>,
    notes: Vec<String>,
    /// Says which built-in breakpoints go away with the first token.
    replaced: Option<String>,
}

/// Works out what adding `platform` would change. `only` lists the changes to
/// include, by id; None includes them all. Writes nothing.
pub fn plan_platform(
    project: &Project,
    platform: Platform,
    only: Option<&[String]>,
    measurer: &dyn TextMeasurer,
) -> Result<PlatformPlan, SetupError> {
    let found = differences(project, platform);
    check_ids(&found, platform, only)?;
    let included = |id: &str| only.is_none_or(|only| only.iter().any(|o| o == id));
    let mut changes: Vec<PlatformChange> = found
        .breakpoints
        .iter()
        .map(|(id, name, width)| PlatformChange {
            id: id.clone(),
            message: format!("Add the breakpoint {name}, from {width} points wide"),
            from: None,
            to: *width,
            included: included(id),
        })
        .collect();
    if let Some((from, to)) = found.target {
        changes.push(PlatformChange {
            id: TOUCH_TARGET.to_owned(),
            message: format!("Raise the smallest touch target from {from} to {to} points"),
            from: Some(from),
            to,
            included: included(TOUCH_TARGET),
        });
    }
    let mut notes = found.notes;
    if changes.iter().any(|c| c.included && c.id != TOUCH_TARGET) {
        notes.extend(found.replaced);
    }
    let problems = match changes.iter().any(|c| c.included) {
        true => {
            let mut after = project.detached();
            add_platform(&mut after, platform, only)?;
            new_problems(project, &after, measurer)
        }
        false => Vec::new(),
    };
    Ok(PlatformPlan {
        platform,
        label: platform.label(),
        changes,
        notes,
        problems,
    })
}

/// Makes the changes [`plan_platform`] shows for the same `only`.
pub fn add_platform(
    project: &mut Project,
    platform: Platform,
    only: Option<&[String]>,
) -> Result<(), SetupError> {
    let found = differences(project, platform);
    check_ids(&found, platform, only)?;
    let included = |id: &str| only.is_none_or(|only| only.iter().any(|o| o == id));
    let group = breakpoints::group(project).to_owned();
    let new: Vec<(String, f64)> = found
        .breakpoints
        .into_iter()
        .filter(|(id, ..)| included(id))
        .map(|(id, _, width)| (id, width))
        .collect();
    if !new.is_empty() {
        let kept = found.keep.into_iter();
        let mut tokens: Vec<_> = kept
            .map(|(name, width)| (format!("{group}.{name}"), width))
            .chain(new)
            .collect();
        tokens.sort_by(|a, b| a.1.total_cmp(&b.1));
        for (path, width) in tokens {
            edit::add_token(project, &path, "dimension", super::create::dimension(width))
                .map_err(|e| SetupError::invalid("breakpoints", e.to_string()))?;
        }
    }
    if let Some((_, to)) = found.target
        && included(TOUCH_TARGET)
    {
        project.manifest.rules.min_touch_target = to;
        project
            .save_manifest()
            .map_err(|e| SetupError::invalid(TOUCH_TARGET, e.to_string()))?;
    }
    Ok(())
}

/// The files [`add_platform`] can write, for a front end that puts them back
/// when the edit fails or is undone.
pub fn platform_files(project: &Project) -> Vec<PathBuf> {
    // The breakpoints share a group, so they all go into one file.
    let token = format!("{}.md", breakpoints::group(project));
    vec![
        project.root.join(MANIFEST_FILE),
        edit::token_file_for(project, &token),
    ]
}

/// Refuses a change that isn't there, such as one made since it was shown.
fn check_ids(
    found: &Differences,
    platform: Platform,
    only: Option<&[String]>,
) -> Result<(), SetupError> {
    let known = |id: &str| match id {
        TOUCH_TARGET => found.target.is_some(),
        id => found.breakpoints.iter().any(|(path, ..)| path == id),
    };
    match only.unwrap_or_default().iter().find(|id| !known(id)) {
        Some(id) => Err(SetupError::invalid(
            "changes",
            format!(
                "`{id}` is not a change that adding {} makes; look at what would change again",
                platform.label()
            ),
        )),
        None => Ok(()),
    }
}

fn differences(project: &Project, platform: Platform) -> Differences {
    let Profile {
        label,
        screen,
        touch_target,
        breakpoints: suggested,
    } = platform.profile();
    let mut notes = Vec::new();
    let group = breakpoints::group(project);

    let (system, _) = system_breakpoints(project);
    let built_in = system.iter().any(|b| b.default);
    // The built-in ones stand in until a project has its own, so only those a
    // screen uses count as the project's.
    let mut used: BTreeMap<&str, &str> = BTreeMap::new();
    for loaded in project.screens.values().chain(project.templates.values()) {
        for name in loaded.doc.breakpoints.keys() {
            used.entry(name).or_insert(&loaded.doc.name);
        }
    }
    let (existing, unused): (Vec<_>, Vec<_>) = system
        .iter()
        .partition(|b| !b.default || used.contains_key(b.name.as_str()));

    // A screen's base design is its narrowest layout, so a breakpoint only
    // matters above it.
    let narrowest = project
        .screens
        .values()
        .filter(|s| s.area() == Area::Production)
        .map(|s| s.doc.width)
        .reduce(f64::min);
    if let Some(width) = narrowest
        && screen.width < width
    {
        notes.push(format!(
            "The narrowest screen is {width} points wide, and {label} screens start at about {}. Adding a platform doesn't change screens: design the narrower layouts as screens of their own.",
            screen.width
        ));
    }

    let mut breakpoints = Vec::new();
    for (name, width) in suggested {
        if narrowest.is_some_and(|narrowest| *width <= narrowest) {
            continue;
        }
        let path = format!("{group}.{name}");
        if let Some(b) = existing.iter().find(|b| b.name == *name) {
            if b.min_width != *width {
                notes.push(format!(
                    "The breakpoint {name} stays at {} points. {label} suggests {width}.",
                    b.min_width
                ));
            }
        } else if let Some(b) = existing.iter().find(|b| b.min_width == *width) {
            notes.push(format!(
                "The breakpoint {} already starts at {width} points, where {label} suggests one.",
                b.name
            ));
        } else if project.tokens.get(&path).is_some() {
            // It has no usable width, which validation reports.
            notes.push(format!(
                "The token {path} is already there, but isn't a width. {label} suggests {width} points."
            ));
        } else {
            breakpoints.push((path, (*name).to_owned(), *width));
        }
    }

    let keep: Vec<(String, f64)> = match built_in {
        true => existing
            .iter()
            .map(|b| (b.name.clone(), b.min_width))
            .collect(),
        false => Vec::new(),
    };
    let gone: Vec<&str> = unused
        .iter()
        .map(|b| b.name.as_str())
        .filter(|name| !breakpoints.iter().any(|(_, new, _)| new == name))
        .collect();
    let mut replaced = Vec::new();
    if built_in && !gone.is_empty() {
        replaced.push(format!(
            "The project uses the built-in breakpoints, which its own replace. No screen uses {}, so {} away.",
            list(&gone, "or"),
            if gone.len() == 1 { "it goes" } else { "they go" }
        ));
    }
    for (name, width) in &keep {
        let screen = used.get(name.as_str()).copied().unwrap_or_default();
        replaced.push(format!(
            "The built-in breakpoint {name}, from {width} points, is kept as a token, since {screen} uses it."
        ));
    }

    // Some projects can't be given a token, such as one whose resolver file
    // has no set for it. That mustn't get in the way of the touch target.
    if !breakpoints.is_empty() {
        let mut trial = project.detached();
        let (path, _, width) = &breakpoints[0];
        if let Err(e) = edit::add_token(
            &mut trial,
            path,
            "dimension",
            super::create::dimension(*width),
        ) {
            notes.push(format!("No breakpoint can be added: {e}."));
            breakpoints.clear();
        }
    }

    let now = project.manifest.rules.min_touch_target;
    let target = (touch_target > now).then_some((now, touch_target));
    if touch_target < now {
        notes.push(format!(
            "The smallest touch target stays {now} points. {label} asks for {touch_target}."
        ));
    }
    Differences {
        breakpoints,
        keep,
        target,
        notes,
        replaced: (!replaced.is_empty()).then(|| replaced.join(" ")),
    }
}

/// `a, b or c`.
fn list(names: &[&str], or: &str) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [first @ .., last] => format!("{} {or} {last}", first.join(", ")),
    }
}

/// What is wrong in `after` and wasn't in `before`. A problem that is only
/// worded otherwise, such as with another recommended size, isn't new.
fn new_problems(
    before: &Project,
    after: &Project,
    measurer: &dyn TextMeasurer,
) -> Vec<FileProblems> {
    let old = validate_project_in_source(before, measurer);
    let same = |a: &Diagnostic, b: &Diagnostic| {
        a.code == b.code
            && a.severity == b.severity
            && a.file == b.file
            && a.node == b.node
            && a.breakpoint == b.breakpoint
            && a.modes == b.modes
    };
    let mut files: BTreeMap<String, Vec<Diagnostic>> = BTreeMap::new();
    for d in validate_project_in_source(after, measurer) {
        if !old.iter().any(|o| same(o, &d)) {
            let file = d.file.clone().unwrap_or_else(|| MANIFEST_FILE.to_owned());
            files.entry(file).or_default().push(d);
        }
    }
    files
        .into_iter()
        .map(|(file, diagnostics)| {
            let screen = after.screens.values().find(|s| s.path == file);
            let component = after.components.values().find(|c| c.path == file);
            let name = screen
                .map(|s| s.doc.name.clone())
                .or_else(|| component.map(|c| c.doc.name.clone()));
            FileProblems {
                name: name.unwrap_or_else(|| file.clone()),
                screen: screen.map(|s| s.doc.id.clone()),
                file,
                diagnostics,
            }
        })
        .collect()
}
