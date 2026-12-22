//! What tells setup about an app or its tokens. Each detector gets the text of
//! one file and says what it means; finding and reading files is `scan`'s job.

use super::{BreakpointWidth, Platform};
use crate::breakpoints::DEFAULT_GROUP;
use crate::import;
use crate::tokens::TokenSet;
use serde::Serialize;
use serde_json::Value as Json;
use std::collections::BTreeSet;
use std::path::Path;

/// An app, or a library made for one.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FoundApp {
    /// The file it was found in.
    pub file: String,
    /// The app's folder, `""` for the scanned one.
    pub folder: String,
    pub name: Option<String>,
    /// What it is built with, such as "Next.js" or "Xcode project".
    pub made_with: String,
    /// Empty when the file doesn't say, as when an Xcode project keeps its
    /// settings in other files.
    pub platforms: Vec<Platform>,
    /// Code that apps use rather than an app itself.
    pub library: bool,
}

/// A file with tokens that can be imported.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FoundTokens {
    pub file: String,
    pub kind: TokenKind,
    /// How many can be imported.
    pub count: usize,
    /// Declarations that can't be, with the reason.
    pub skipped: Vec<String>,
    /// The breakpoints among them, narrowest first.
    pub breakpoints: Vec<BreakpointWidth>,
    #[serde(skip)]
    pub(super) paths: BTreeSet<String>,
}

/// In order of preference: what says most about its tokens comes first.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum TokenKind {
    /// A `*.tokens.json` file.
    Dtcg,
    /// CSS with a Tailwind `@theme`.
    Tailwind,
    /// CSS custom properties on `:root`.
    Css,
}

/// Recognizes an app from one file.
pub(super) struct AppDetector {
    /// Whether to read a file, from its path.
    pub wants: fn(&str) -> bool,
    /// The app in the file's text, if it is one, or why it can't be read.
    pub read: fn(&str, &str) -> Result<Option<FoundApp>, String>,
}

/// Add a platform's detector here.
pub(super) const APPS: &[AppDetector] = &[
    AppDetector {
        wants: |path| file_name(path) == "package.json",
        read: web,
    },
    AppDetector {
        wants: |path| path.ends_with(".xcodeproj/project.pbxproj"),
        read: xcode,
    },
    AppDetector {
        wants: |path| file_name(path) == "Package.swift",
        read: swift_package,
    },
];

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

pub(super) fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// Packages that mean a web app, those built on others first.
const WEB_FRAMEWORKS: &[(&str, &str)] = &[
    ("next", "Next.js"),
    ("nuxt", "Nuxt"),
    ("@remix-run/react", "Remix"),
    ("gatsby", "Gatsby"),
    ("astro", "Astro"),
    ("@sveltejs/kit", "SvelteKit"),
    ("@angular/core", "Angular"),
    ("ember-source", "Ember"),
    ("@builder.io/qwik", "Qwik"),
    ("svelte", "Svelte"),
    ("vue", "Vue"),
    ("solid-js", "Solid"),
    ("preact", "Preact"),
    ("lit", "Lit"),
    // Not `react`, which React Native apps have too.
    ("react-dom", "React"),
];

fn web(path: &str, text: &str) -> Result<Option<FoundApp>, String> {
    let package: Json = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let has = |list: &str, name: &str| package[list].get(name).is_some();
    let Some((dependency, label)) = WEB_FRAMEWORKS
        .iter()
        .find(|(name, _)| has("dependencies", name) || has("devDependencies", name))
    else {
        return Ok(None);
    };
    Ok(Some(FoundApp {
        file: path.to_owned(),
        folder: parent(path).to_owned(),
        // `@acme/web` is Acme's `web`.
        name: package["name"]
            .as_str()
            .and_then(|n| n.rsplit('/').next())
            .filter(|n| !n.is_empty())
            .map(str::to_owned),
        made_with: (*label).to_owned(),
        platforms: vec![Platform::Web],
        // A library leaves the framework to the app that uses it.
        library: has("peerDependencies", dependency) || has("peerDependencies", "react"),
    }))
}

fn xcode(path: &str, text: &str) -> Result<Option<FoundApp>, String> {
    // Build settings are lines like `SDKROOT = iphoneos;`, once for each target
    // and configuration. Any of them counts.
    let values = |key: &str| -> Vec<&str> {
        text.lines()
            .filter_map(|line| {
                line.trim()
                    .strip_prefix(key)?
                    .trim_start()
                    .strip_prefix('=')
            })
            .flat_map(|v| {
                v.trim()
                    .trim_end_matches(';')
                    .trim_matches('"')
                    .split([' ', ','])
            })
            .filter(|v| !v.is_empty())
            .collect()
    };
    let mut sdks = values("SDKROOT");
    sdks.extend(values("SUPPORTED_PLATFORMS"));
    sdks.retain(|s| *s != "auto");
    let families = values("TARGETED_DEVICE_FAMILY");
    let mut platforms = Vec::new();
    if sdks.contains(&"iphoneos") {
        let ipad = families.contains(&"2");
        // Without a device family, Xcode builds for iPhone.
        if families.contains(&"1") || !ipad {
            platforms.push(Platform::Ios);
        }
        if ipad {
            platforms.push(Platform::Ipados);
        }
    }
    if sdks.contains(&"macosx") || values("SUPPORTS_MACCATALYST").contains(&"YES") {
        platforms.push(Platform::Macos);
    }
    if platforms.is_empty() && !sdks.is_empty() {
        return Ok(None); // only for a TV, watch or headset
    }
    let project = parent(path);
    Ok(Some(FoundApp {
        file: path.to_owned(),
        folder: parent(project).to_owned(),
        name: file_name(project)
            .strip_suffix(".xcodeproj")
            .map(str::to_owned),
        made_with: "Xcode project".to_owned(),
        platforms,
        library: false,
    }))
}

fn swift_package(path: &str, text: &str) -> Result<Option<FoundApp>, String> {
    let text: String = import::strip_css_comments(text)
        .lines()
        .map(|line| line.split("//").next().unwrap_or_default())
        .collect::<Vec<_>>()
        .join("\n");
    // `platforms: [.iOS(.v17), .macOS(.v14)]`. A package without it runs
    // anywhere, so it is no sign of an app.
    let listed = text
        .split_once("platforms:")
        .and_then(|(_, rest)| rest.split_once(']'))
        .map_or("", |(list, _)| list);
    let mut platforms = Vec::new();
    // iPad is part of `.iOS`, and nothing says whether it is meant.
    if listed.contains(".iOS(") {
        platforms.push(Platform::Ios);
    }
    if listed.contains(".macOS(") || listed.contains(".macCatalyst(") {
        platforms.push(Platform::Macos);
    }
    if platforms.is_empty() {
        return Ok(None);
    }
    let name = text
        .split_once("name:")
        .and_then(|(_, rest)| rest.split('"').nth(1))
        .filter(|n| !n.is_empty());
    Ok(Some(FoundApp {
        file: path.to_owned(),
        folder: parent(path).to_owned(),
        name: name.map(str::to_owned),
        made_with: "Swift package".to_owned(),
        platforms,
        library: ![".executableTarget(", ".executable(", ".iOSApplication("]
            .iter()
            .any(|app| text.contains(app)),
    }))
}

pub(super) fn wants_tokens(path: &str) -> bool {
    path.ends_with(".tokens.json") || (path.ends_with(".css") && !path.ends_with(".min.css"))
}

pub(super) fn read_tokens(path: &str, text: &str) -> Result<Option<FoundTokens>, String> {
    let kind = if !path.ends_with(".css") {
        TokenKind::Dtcg
    } else if text.contains("@theme") {
        TokenKind::Tailwind
    } else if text.contains(":root") {
        TokenKind::Css
    } else {
        // Properties set elsewhere belong to one component.
        return Ok(None);
    };
    let (doc, skipped) = import::convert(file_name(path), text).map_err(|e| e.to_string())?;
    let mut set = TokenSet::default();
    set.add_document(&doc, Path::new(path))
        .map_err(|e| e.to_string())?;
    if set.tokens.is_empty() {
        return Ok(None);
    }
    let mut breakpoints: Vec<BreakpointWidth> = set
        .tokens
        .keys()
        .filter_map(|path| {
            let name = path.strip_prefix(DEFAULT_GROUP)?.strip_prefix('.')?;
            let min_width = set.dimension(path).ok()?;
            (!name.contains('.')).then(|| BreakpointWidth {
                name: name.to_owned(),
                min_width,
            })
        })
        .collect();
    breakpoints.sort_by(|a, b| a.min_width.total_cmp(&b.min_width));
    Ok(Some(FoundTokens {
        file: path.to_owned(),
        kind,
        count: set.tokens.len(),
        skipped,
        breakpoints,
        paths: set.tokens.into_keys().collect(),
    }))
}
