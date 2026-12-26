//! What tells setup about an app or its tokens. Each detector gets the text of
//! one file and says what it means; finding and reading files is `scan`'s job.

use super::themes::{name_words, words};
use super::{BreakpointWidth, Platform};
use crate::breakpoints::DEFAULT_GROUP;
use crate::import;
use crate::modes::aliases;
use crate::tokens::{ROOT, TokenSet};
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
    /// The selectors and the like whose values become the dark mode.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dark_from: Vec<String>,
    /// The file whose dark theme this is. Importing both makes a mode of it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dark_for: Option<String>,
    /// The breakpoints among them, narrowest first.
    pub breakpoints: Vec<BreakpointWidth>,
    #[serde(skip)]
    pub(super) paths: BTreeSet<String>,
    /// The tokens they refer to that must come from another file.
    #[serde(skip)]
    pub(super) missing: BTreeSet<String>,
}

/// In order of preference: what says most about its tokens comes first.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum TokenKind {
    /// A `*.tokens.json` file.
    Dtcg,
    /// Another JSON file with tokens in it, in DTCG or the older format of Style
    /// Dictionary.
    Json,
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
        read: package_json,
    },
    AppDetector {
        wants: |path| path.ends_with(".xcodeproj/project.pbxproj"),
        read: xcode,
    },
    AppDetector {
        wants: |path| file_name(path) == "Package.swift",
        read: swift_package,
    },
    AppDetector {
        wants: |path| matches!(file_name(path), "build.gradle" | "build.gradle.kts"),
        read: gradle,
    },
    AppDetector {
        wants: |path| file_name(path) == "AndroidManifest.xml",
        read: android_manifest,
    },
    AppDetector {
        wants: |path| file_name(path) == "pubspec.yaml",
        read: flutter,
    },
    AppDetector {
        wants: |path| path.ends_with("web/index.html"),
        read: flutter_web,
    },
];

pub(super) fn file_name(path: &str) -> &str {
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

const REACT_NATIVE: &str = "React Native";
const EXPO: &str = "Expo";
const FLUTTER: &str = "Flutter";
const FLUTTER_WEB: &str = "Flutter web";
const ANDROID: &str = "Android project";

fn package_json(path: &str, text: &str) -> Result<Option<FoundApp>, String> {
    let package: Json = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let has = |list: &str, name: &str| package[list].get(name).is_some();
    let uses = |name: &str| has("dependencies", name) || has("devDependencies", name);
    let web = WEB_FRAMEWORKS.iter().find(|(name, _)| uses(name));
    let native = [("expo", EXPO), ("react-native", REACT_NATIVE)]
        .into_iter()
        .find(|(name, _)| uses(name))
        // A Next.js app can share React Native code and still be a web app.
        .filter(|_| web.is_none_or(|(name, _)| *name == "react-dom"));
    let (dependency, label, platforms) = match (native, web) {
        (Some((name, label)), _) => {
            let mut platforms = vec![Platform::Ios, Platform::Android];
            // As a development dependency, `react-dom` may only be for tests.
            if uses("react-native-web") || has("dependencies", "react-dom") {
                platforms.push(Platform::Web);
            }
            (name, label, platforms)
        }
        (None, Some((name, label))) => (*name, *label, vec![Platform::Web]),
        (None, None) => return Ok(None),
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
        made_with: label.to_owned(),
        platforms,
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

/// A module of a Gradle build that makes an Android app or library.
fn gradle(path: &str, text: &str) -> Result<Option<FoundApp>, String> {
    let text = import::strip_css_comments(text);
    // Statements that apply a plugin, such as `id("com.android.application")`,
    // `alias(libs.plugins.android.application)` from a version catalog, or
    // `apply plugin: 'com.android.application'`. A project's own plugins are
    // usually named after the Android one they apply.
    let plugins: Vec<String> = text
        .lines()
        .map(|line| line.split("//").next().unwrap_or_default())
        .flat_map(|line| line.split(['{', '}', ';']))
        .map(|s| s.replace(char::is_whitespace, "").to_lowercase())
        .filter(|s| {
            [
                "id(",
                "id'",
                "id\"",
                "alias(",
                "applyplugin:",
                "apply(plugin",
            ]
            .iter()
            .any(|start| s.starts_with(start))
        })
        // The top build file only names the version for its modules.
        .filter(|s| !s.contains("applyfalse") && !s.contains("apply(false)"))
        .collect();
    let applies = |kind: &str| {
        plugins.iter().any(|p| {
            p.contains(&format!("android.{kind}")) || p.contains(&format!("android{kind}"))
        })
    };
    let app = applies("application");
    if !app && !applies("library") {
        return Ok(None);
    }
    Ok(Some(android(path, parent(path), !app)))
}

/// Says that a module is an app when its build file doesn't, as with a build
/// other than Gradle.
fn android_manifest(path: &str, text: &str) -> Result<Option<FoundApp>, String> {
    // Libraries have a manifest too, but nothing to open from the home screen.
    let opens = text
        .split("<!--")
        .enumerate()
        .map(|(n, part)| match n {
            0 => part,
            _ => part.split_once("-->").map_or("", |(_, rest)| rest),
        })
        .any(|part| part.contains("\"android.intent.category.LAUNCHER\""));
    if !opens {
        return Ok(None);
    }
    // In a Gradle module it is `src/main/AndroidManifest.xml`.
    let dir = parent(path);
    let module = match file_name(parent(dir)) {
        "src" => parent(parent(dir)),
        _ => dir,
    };
    Ok(Some(android(path, module, false)))
}

fn android(path: &str, folder: &str, library: bool) -> FoundApp {
    FoundApp {
        file: path.to_owned(),
        folder: folder.to_owned(),
        // Modules are mostly called `app`, and the real name is in another file.
        name: None,
        made_with: ANDROID.to_owned(),
        platforms: vec![Platform::Android],
        library,
    }
}

fn flutter(path: &str, text: &str) -> Result<Option<FoundApp>, String> {
    // Only two plain keys matter, which doesn't take a YAML parser.
    let mut name = None;
    let mut section = "";
    let mut uses_flutter = false;
    for line in text.lines() {
        let line = line.split(" #").next().unwrap_or_default().trim_end();
        if line.is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        if !key.starts_with([' ', '\t']) {
            section = key;
            if key == "name" {
                name = Some(value.trim().trim_matches(['"', '\'']).to_owned());
            }
        } else if section == "dependencies" && key.trim() == "flutter" {
            uses_flutter = true;
        }
    }
    if !uses_flutter {
        return Ok(None);
    }
    Ok(Some(FoundApp {
        file: path.to_owned(),
        folder: parent(path).to_owned(),
        name: name.filter(|n| !n.is_empty()),
        made_with: FLUTTER.to_owned(),
        platforms: vec![Platform::Ios, Platform::Android],
        // An app has a native project for each platform: see `whole_apps`.
        library: true,
    }))
}

/// The page a Flutter app starts from on the web, when that is set up.
fn flutter_web(path: &str, text: &str) -> Result<Option<FoundApp>, String> {
    let starts = ["flutter_bootstrap.js", "flutter.js", "main.dart.js"]
        .iter()
        .any(|script| text.contains(script));
    Ok(starts.then(|| FoundApp {
        file: path.to_owned(),
        folder: parent(path).to_owned(),
        name: None,
        made_with: FLUTTER_WEB.to_owned(),
        platforms: vec![Platform::Web],
        library: false,
    }))
}

/// Whether a file or folder is in a folder, or is that folder.
pub(super) fn inside(folder: &str, path: &str) -> bool {
    folder.is_empty()
        || path
            .strip_prefix(folder)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// Leaves out what is only a part of another app that was found:
///
/// - the native projects in a React Native or Flutter app
/// - the manifest of an Android module, and the libraries built with an app
pub(super) fn whole_apps(found: Vec<FoundApp>) -> Vec<FoundApp> {
    // Numbered, to keep the order they were found in.
    let (mut apps, mut native): (Vec<_>, Vec<_>) = found
        .into_iter()
        .enumerate()
        .partition(|(_, a)| [REACT_NATIVE, EXPO, FLUTTER].contains(&a.made_with.as_str()));
    native.retain(|(_, part)| {
        let Some(app) = apps
            .iter_mut()
            .map(|(_, a)| a)
            .filter(|a| {
                ["ios", "android", "macos", "web"].iter().any(|dir| {
                    let own = match a.folder.as_str() {
                        "" => (*dir).to_owned(),
                        folder => format!("{folder}/{dir}"),
                    };
                    inside(&own, &part.folder)
                })
            })
            .max_by_key(|a| a.folder.len())
        else {
            return true;
        };
        // Its `web` folder can have a web app of its own.
        let is_part = part.file.ends_with(".pbxproj")
            || [ANDROID, FLUTTER_WEB].contains(&part.made_with.as_str());
        if !is_part {
            return true;
        }
        if app.made_with == FLUTTER && !part.library {
            app.library = false;
        }
        // Not iPadOS: new projects are set to run there, whether or not anyone
        // designs for it.
        for platform in [Platform::Web, Platform::Macos] {
            if part.platforms.contains(&platform) && !app.platforms.contains(&platform) {
                app.platforms.push(platform);
            }
        }
        false
    });

    // The folders of Android modules, and of the builds that make an app.
    let mut modules: Vec<String> = Vec::new();
    let mut builds: Vec<String> = Vec::new();
    for (_, app) in native.iter().filter(|(_, a)| a.made_with == ANDROID) {
        if !app.file.ends_with(".xml") {
            modules.push(app.folder.clone());
        }
        if !app.library {
            builds.push(parent(&app.folder).to_owned());
        }
    }
    native.retain(|(_, app)| {
        if app.made_with != ANDROID {
            true
        } else if app.library {
            !builds.iter().any(|build| inside(build, &app.folder))
        } else if app.file.ends_with(".xml") {
            // One for each module, though builds for testing can have their own.
            let new = !modules.contains(&app.folder);
            modules.push(app.folder.clone());
            new
        } else {
            true
        }
    });

    apps.extend(native);
    apps.sort_by_key(|(n, _)| *n);
    apps.into_iter().map(|(_, app)| app).collect()
}

pub(super) fn wants_tokens(path: &str) -> bool {
    path.ends_with(".tokens.json") || (path.ends_with(".css") && !path.ends_with(".min.css"))
}

/// Words in the name of a JSON file that can have tokens.
const TOKEN_NAMES: &[&str] = &[
    "token",
    "tokens",
    "color",
    "colors",
    "colour",
    "colours",
    "palette",
    "palettes",
    "theme",
    "themes",
    "typography",
    "spacing",
    "primitive",
    "primitives",
    "semantic",
    "semantics",
];

/// Folders whose files are only for tests.
const TEST_FOLDERS: &[&str] = &[
    "test",
    "tests",
    "__tests__",
    "__mocks__",
    "fixtures",
    "__fixtures__",
];

pub(super) fn is_token_folder(name: &str) -> bool {
    let words = words(name);
    ["token", "tokens"].iter().any(|w| words.contains(*w))
}

/// Whether a JSON file could have tokens, by its name and folders. An app has
/// many that don't, so only these are read, and [`guess_tokens`] looks at what is
/// in them. `in_tokens` says that the scanned folder is one for tokens itself.
pub(super) fn may_have_tokens(path: &str, in_tokens: bool) -> bool {
    let name = file_name(path);
    // Tokens Studio's `$themes.json` and `$metadata.json` have none.
    if !name.ends_with(".json") || wants_tokens(path) || name.starts_with(['$', '.']) {
        return false;
    }
    let folders = || parent(path).split('/');
    if folders().any(|f| TEST_FOLDERS.contains(&f)) || name == "package.json" {
        return false;
    }
    let words = name_words(path);
    in_tokens || TOKEN_NAMES.iter().any(|w| words.contains(*w)) || folders().any(is_token_folder)
}

/// The tokens in such a file, if that is what it has.
pub(super) fn guess_tokens(path: &str, text: &str) -> Option<FoundTokens> {
    // Most files need no more than this.
    if !["\"value\"", "\"$value\""].iter().any(|k| text.contains(k)) {
        return None;
    }
    let doc = serde_json::from_str(text).ok()?;
    if !import::looks_like_tokens(&doc) {
        return None;
    }
    read_tokens(path, text).ok()?
}

pub(super) fn read_tokens(path: &str, text: &str) -> Result<Option<FoundTokens>, String> {
    let kind = if path.ends_with(".tokens.json") {
        TokenKind::Dtcg
    } else if path.ends_with(".json") {
        TokenKind::Json
    } else if text.contains("@theme") {
        TokenKind::Tailwind
    } else if text.contains(":root") {
        TokenKind::Css
    } else {
        // Properties set elsewhere belong to one component.
        return Ok(None);
    };
    let found = import::convert(file_name(path), text).map_err(|e| e.to_string())?;
    let mut set = TokenSet::default();
    set.add_document(&found.doc, Path::new(path))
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
            (!name.contains('.') && name != ROOT).then(|| BreakpointWidth {
                name: name.to_owned(),
                min_width,
            })
        })
        .collect();
    breakpoints.sort_by(|a, b| a.min_width.total_cmp(&b.min_width));
    let refers = set.tokens.values().flat_map(|t| aliases(&t.value));
    let missing = refers
        .filter(|to| !set.tokens.contains_key(*to))
        .map(str::to_owned)
        .collect();
    Ok(Some(FoundTokens {
        file: path.to_owned(),
        kind,
        count: set.tokens.len(),
        skipped: found.skipped,
        dark_from: found.dark_from,
        dark_for: None,
        breakpoints,
        missing,
        paths: set.tokens.into_keys().collect(),
    }))
}
