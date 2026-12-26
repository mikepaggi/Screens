//! Turns what a scan found into a setup to confirm.

use super::detect::parent;
use super::lookalikes::{self, TokenHelp};
use super::themes::{is_variant, name_words};
use super::{
    BreakpointWidth, Content, Found, FoundApp, FoundTokens, Platform, Setup, SetupError, TokenKind,
    TokenSource, in_the_way,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

/// What a person already decided, which the rest of a suggestion follows. The
/// default leaves everything to the suggestion: one project for all apps found.
/// For a project per app or per platform, ask once for each.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Choices {
    /// The apps the project is for, by their `file`. Empty means all of them.
    pub apps: Vec<String>,
    /// The platforms to design for, the first one first. Empty means those of
    /// the apps.
    pub platforms: Vec<Platform>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub setup: Setup,
    /// False when the scan found no app and no tokens to go by, so the values
    /// are only defaults.
    pub recognized: bool,
    /// Why the setup has the values it has.
    pub reasons: Vec<Reason>,
    /// What [`super::create`] would refuse to replace in the setup's folder.
    pub in_the_way: Vec<String>,
    /// What `codeRoot` would be if it is wanted: the scanned folder, relative
    /// to the project. The setup leaves it out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code_root: Option<String>,
    /// When there are no tokens to import, but files that look like some.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token_help: Option<TokenHelp>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Reason {
    /// The setup's field, as in JSON.
    pub field: &'static str,
    pub message: String,
    /// The files it comes from, relative to the scanned folder.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
}

/// Suggests a setup for a project in `folder`. Writes nothing.
pub fn suggest(found: &Found, folder: &Path, choices: &Choices) -> Result<Suggestion, SetupError> {
    let folder = crate::modes::tidy(&std::path::absolute(folder).map_err(SetupError::at(folder))?);
    if let Some(unknown) = choices
        .apps
        .iter()
        .find(|file| !found.apps.iter().any(|a| a.file == **file))
    {
        return Err(SetupError::invalid(
            "apps",
            format!("no app was found in `{unknown}`"),
        ));
    }
    // A library's platforms count only when there is no app to go by.
    let has_app = found.apps.iter().any(|a| !a.library);
    let apps: Vec<&FoundApp> = found
        .apps
        .iter()
        .filter(|a| match choices.apps.is_empty() {
            true => !(has_app && a.library),
            false => choices.apps.contains(&a.file),
        })
        .collect();

    let mut reasons = Vec::new();
    let mut because = |field, message: String, files: Vec<String>| {
        reasons.push(Reason {
            field,
            message,
            files,
        });
    };

    let folder_name = found.root.file_name().map(|n| n.to_string_lossy());
    let name = match apps.as_slice() {
        [app] if app.name.is_some() => {
            because("name", "The app's name".into(), vec![app.file.clone()]);
            app.name.clone().unwrap_or_default()
        }
        _ => {
            because("name", "The name of the scanned folder".into(), Vec::new());
            folder_name.map_or_else(|| "Untitled".to_owned(), |n| n.into_owned())
        }
    };

    let platforms = if choices.platforms.is_empty() {
        let mut all: Vec<Platform> = apps.iter().flat_map(|a| a.platforms.clone()).collect();
        all.sort();
        all.dedup();
        all
    } else {
        let mut unique = Vec::new();
        for p in &choices.platforms {
            if !unique.contains(p) {
                unique.push(*p);
            }
        }
        unique
    };
    if !choices.platforms.is_empty() {
        because("platforms", "Chosen".into(), Vec::new());
    } else if apps.is_empty() {
        because(
            "platforms",
            "No app setup recognizes was found, so these are general defaults".into(),
            Vec::new(),
        );
    }
    if choices.platforms.is_empty() {
        for app in &apps {
            let labels: Vec<&str> = app.platforms.iter().map(|p| p.label()).collect();
            let message = match labels.is_empty() {
                true => format!("{}, which doesn't say its platforms", app.made_with),
                false => format!("{}: {}", app.made_with, labels.join(", ")),
            };
            because("platforms", message, vec![app.file.clone()]);
        }
    }

    // With nothing to go by, a phone-sized screen that also works on the web.
    let first = platforms.first().copied().unwrap_or(Platform::Web);
    let screen = first.profile().screen;
    let min_touch_target = platforms
        .iter()
        .map(|p| p.profile().touch_target)
        .reduce(f64::max)
        .unwrap_or(first.profile().touch_target);
    if !platforms.is_empty() {
        because(
            "screen",
            match first {
                // Else "Web first" reads as a desktop's width.
                Platform::Web => "Web is designed first, at phone width: wider layouts, such as a desktop's, are breakpoints".into(),
                _ => format!("{} is designed first", first.label()),
            },
            Vec::new(),
        );
        because(
            "minTouchTarget",
            "The largest that the platforms recommend".into(),
            Vec::new(),
        );
    }

    let used = match platforms.is_empty() {
        true => vec![first],
        false => platforms.clone(),
    };
    let (imported, dark) = tokens_for(found, &apps, &used);
    let files = |tokens: &[&FoundTokens]| tokens.iter().map(|t| t.file.clone()).collect();
    let mut breakpoints: Vec<BreakpointWidth> = imported
        .iter()
        .flat_map(|t| t.breakpoints.clone())
        .collect();
    if breakpoints.is_empty() {
        for (name, min_width) in used.iter().flat_map(|p| p.profile().breakpoints) {
            if *min_width > screen.width && !breakpoints.iter().any(|b| b.name == *name) {
                breakpoints.push(BreakpointWidth {
                    name: (*name).to_owned(),
                    min_width: *min_width,
                });
            }
        }
        let message = match breakpoints.is_empty() {
            true => "No wider layout is needed, so the format's defaults stay",
            false => "Where layouts for the wider screens start",
        };
        because("breakpoints", message.into(), Vec::new());
    } else {
        because(
            "breakpoints",
            "Already among the tokens".into(),
            files(&imported),
        );
    }
    breakpoints.sort_by(|a, b| a.min_width.total_cmp(&b.min_width));

    let token_help = match imported.is_empty() {
        true => lookalikes::help(&found.looks_like_tokens),
        false => None,
    };
    let (tokens, content) = if imported.is_empty() {
        because(
            "tokens",
            "No tokens to import were found".into(),
            Vec::new(),
        );
        (TokenSource::Starter, Content::Starter)
    } else {
        let count: usize = imported.iter().map(|t| t.count).sum();
        because(
            "tokens",
            format!("{count} tokens can be imported"),
            files(&imported),
        );
        if !dark.is_empty() {
            because(
                "tokens",
                "The dark theme becomes a mode".into(),
                files(&dark),
            );
        }
        because(
            "content",
            "The starter screens need the starter tokens".into(),
            Vec::new(),
        );
        let all = imported.iter().chain(&dark);
        let files = all.map(|t| found.root.join(&t.file)).collect();
        (TokenSource::Import { files }, Content::Blank)
    };
    if !found.projects.is_empty() {
        because(
            "folder",
            "There is already a Screens project here, which could be opened instead".into(),
            found
                .projects
                .iter()
                .map(|p| match p.as_str() {
                    "" => crate::project::MANIFEST_FILE.to_owned(),
                    p => format!("{p}/{}", crate::project::MANIFEST_FILE),
                })
                .collect(),
        );
    }

    Ok(Suggestion {
        recognized: !apps.is_empty() || !imported.is_empty(),
        reasons,
        in_the_way: in_the_way(&folder),
        code_root: code_root(&found.root, &folder),
        token_help,
        setup: Setup {
            name,
            folder,
            platforms,
            screen,
            breakpoints,
            min_touch_target,
            tokens,
            content,
            code_root: None,
        },
    })
}

/// The token files to import: the best one, and those beside it that add to it.
/// A file that defines the same tokens again is another theme or a copy, which
/// would replace the first one's values. Then the files with the tokens that these
/// refer to, wherever they are. The files for the dark theme of those come apart,
/// and never in place of the light ones.
fn tokens_for<'a>(
    found: &'a Found,
    apps: &[&FoundApp],
    platforms: &[Platform],
) -> (Vec<&'a FoundTokens>, Vec<&'a FoundTokens>) {
    let inside = |folder: &str, file: &str| {
        folder.is_empty()
            || file
                .strip_prefix(folder)
                .is_some_and(|rest| rest.starts_with('/'))
    };
    // The app a file belongs to is the one with the deepest folder around it.
    let owner = |file: &str| {
        found
            .apps
            .iter()
            .filter(|a| inside(&a.folder, file))
            .map(|a| a.folder.as_str())
            .max_by_key(|folder| folder.len())
    };
    let selected = |folder: &str| apps.iter().any(|a| a.folder == folder);
    // Another app's tokens are its own. A library's are there to be shared.
    let mut usable: Vec<&FoundTokens> = found
        .tokens
        .iter()
        .filter(|t| {
            owner(&t.file).is_none_or(|folder| {
                selected(folder) || found.apps.iter().all(|a| a.folder != folder || a.library)
            })
        })
        .collect();
    let all = usable.clone();
    usable.sort_by_cached_key(|t| {
        let own = owner(&t.file).is_some_and(selected);
        // Such as a high contrast theme.
        let variant = all.iter().any(|of| {
            is_variant(&t.file, &of.file)
                && t.paths.intersection(&of.paths).count() * 2 >= t.paths.len()
        });
        let other = is_for_another(&t.file, platforms);
        (t.kind, !own, variant, other, std::cmp::Reverse(t.count))
    });
    let (dark, usable): (Vec<_>, Vec<_>) = usable.into_iter().partition(|t| t.dark_for.is_some());
    let Some(best) = usable.first().copied() else {
        return Default::default();
    };
    let mut chosen = vec![best];
    for t in &usable {
        if t.kind == best.kind
            && parent(&t.file) == parent(&best.file)
            && chosen.iter().all(|c| c.paths.is_disjoint(&t.paths))
        {
            chosen.push(t);
        }
    }
    let is_json = |t: &FoundTokens| matches!(t.kind, TokenKind::Dtcg | TokenKind::Json);
    loop {
        let is_chosen = |file: &String| chosen.iter().any(|c| c.file == *file);
        let dark: Vec<&FoundTokens> = dark
            .iter()
            .filter(|t| t.dark_for.as_ref().is_some_and(is_chosen))
            .copied()
            .collect();
        let every = || chosen.iter().chain(&dark);
        let missing: BTreeSet<&String> = every()
            .flat_map(|t| &t.missing)
            .filter(|to| !every().any(|t| t.paths.contains(*to)))
            .collect();
        let more = usable
            .iter()
            .filter(|t| !missing.is_empty() && is_json(best) && is_json(t) && !is_chosen(&t.file))
            .filter(|t| {
                // With most of the same tokens, it is another theme or a copy.
                let known = |path: &&String| chosen.iter().any(|c| c.paths.contains(*path));
                t.paths.iter().filter(known).count() * 2 < t.paths.len()
            })
            .map(|t| {
                let has = missing.iter().filter(|to| t.paths.contains(**to)).count();
                let folders = |file| parent(file).split('/');
                let near = folders(&t.file)
                    .zip(folders(&best.file))
                    .take_while(|(a, b)| a == b)
                    .count();
                (has, near, *t)
            })
            .filter(|(has, ..)| *has > 0)
            // The first of those that are as good.
            .reduce(|a, b| if (b.0, b.1) > (a.0, a.1) { b } else { a });
        match more {
            Some((.., t)) => chosen.push(t),
            None => return (chosen, dark),
        }
    }
}

/// Whether a file's name says that it is for platforms other than these.
fn is_for_another(file: &str, platforms: &[Platform]) -> bool {
    let words = name_words(file);
    let named = |p: Platform| {
        let names: &[&str] = match p {
            Platform::Ios => &["ios", "iphone"],
            Platform::Ipados => &["ipados", "ipad", "ios"],
            Platform::Android => &["android"],
            Platform::Macos => &["macos", "mac"],
            Platform::Web => &["web"],
        };
        names.iter().any(|n| words.contains(*n))
    };
    let all = [
        Platform::Ios,
        Platform::Ipados,
        Platform::Android,
        Platform::Macos,
        Platform::Web,
    ];
    all.into_iter().any(named) && !platforms.first().copied().is_some_and(named)
}

/// [`suggest`], with the project where it goes by default: see
/// [`default_parent`].
pub fn suggest_in_default_folder(
    found: &Found,
    choices: &Choices,
) -> Result<Suggestion, SetupError> {
    let parent = default_parent(&found.root);
    // The name is part of the suggestion, and the folder follows the name.
    let name = suggest(found, &parent, choices)?.setup.name;
    suggest(found, &folder_in(&parent, &name), choices)
}

/// Where a new project's folder goes unless the person chooses another place:
/// the top of the git repository around the scanned folder, or the scanned
/// folder itself outside one. Only looks for `.git`; git is not run.
pub fn default_parent(root: &Path) -> PathBuf {
    let top = root.ancestors().find(|dir| dir.join(".git").exists());
    top.unwrap_or(root).to_owned()
}

/// The folder of a project with this name in `parent`: `<name>.screens`,
/// without the characters that some system doesn't allow in a file name.
pub fn folder_in(parent: &Path, name: &str) -> PathBuf {
    let safe: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
            c if c.is_control() => '-',
            c => c,
        })
        .collect();
    // A leading dot would hide the folder.
    let safe = safe.trim().trim_start_matches('.');
    parent.join(match safe.is_empty() {
        true => "Untitled.screens".to_owned(),
        false => format!("{safe}.screens"),
    })
}

/// The way from the project to the scanned folder, such as `..` or
/// `../apps/web`. None when it would lead out of the repository both should be
/// in, since it would then be wrong on other computers.
pub fn code_root(root: &Path, folder: &Path) -> Option<String> {
    let inside = default_parent(root);
    let folder: Vec<_> = folder.strip_prefix(&inside).ok()?.components().collect();
    let root: Vec<_> = root.strip_prefix(&inside).ok()?.components().collect();
    let shared = folder.iter().zip(&root).take_while(|(a, b)| a == b).count();
    let up = std::iter::repeat_n(Component::ParentDir, folder.len() - shared);
    let way: PathBuf = up.chain(root[shared..].iter().copied()).collect();
    (!way.as_os_str().is_empty()).then(|| way.to_string_lossy().replace('\\', "/"))
}
