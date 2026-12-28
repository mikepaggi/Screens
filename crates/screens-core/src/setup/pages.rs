//! Finds the screens an app has, from its files alone: in some frameworks each
//! page is a file, and the folders around it are its route. In SwiftUI apps they
//! are the views that something opens (`setup/swiftui.rs`). Other apps are
//! named with the reason their screens can't be found, so that nobody takes an
//! empty list for an app without any.

use super::detect::{FoundApp, file_name, parent};
use super::scan::{Limits, Skipped, page_files, read_text};
use super::swiftui;
use super::{Platform, SetupError};
use crate::model::Area;
use crate::modes::tidy;
use crate::project::Project;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The screens of the apps in a folder. Paths are relative to `root`, with
/// forward slashes.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AppScreens {
    pub root: PathBuf,
    pub apps: Vec<AppPages>,
    /// Files and folders that would have been read but could not be.
    pub skipped: Vec<Skipped>,
    /// The search stopped at one of its [`Limits`], so there may be more.
    pub truncated: bool,
}

/// One app and its screens.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AppPages {
    /// The file the app was found in.
    pub file: String,
    pub folder: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub made_with: String,
    /// A browser shows its screens, so they can be captured from it while it runs.
    pub web: bool,
    /// Whether Screens can find the screens of apps made this way.
    pub covered: bool,
    /// The screens were worked out from the source, so some can be missing, and
    /// some can be only a part of one.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub guessed: bool,
    /// Why there are no screens.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// In the order of their routes, or by how they open.
    pub screens: Vec<AppScreen>,
}

/// A page of the app.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AppScreen {
    /// A name to start with, made from the route.
    pub name: String,
    /// For the screen's `code.route`, such as `/orders/[id]`. In a SwiftUI app
    /// it is the view's type, such as `SettingsView`.
    pub route: String,
    /// For the screen's `code.source`.
    pub source: String,
    /// The parts of the route that need a value before the page can be opened.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<String>,
    /// What the app opens it in, where the source says so.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opens_as: Option<OpensAs>,
    /// The project's screen for it, if it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen: Option<String>,
}

/// How an app opens a screen. When it does so in several ways, the first counts.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum OpensAs {
    Window,
    Tab,
    /// On top of another, by navigation.
    Push,
    Sheet,
    /// A sheet that fills the screen.
    Cover,
    Settings,
}

#[derive(Debug, thiserror::Error)]
pub enum AppScreensError {
    #[error(
        "the project isn't linked to an app's code: set `codeRoot` in screens.json to the app's folder, such as \"..\""
    )]
    NotLinked,
    #[error(transparent)]
    Scan(#[from] SetupError),
}

/// The screens of the app a project is for, in its `codeRoot`, with the ones the
/// project has already.
pub fn app_screens(project: &Project) -> Result<AppScreens, AppScreensError> {
    let code = project.manifest.code_root.as_ref();
    let code = code.ok_or(AppScreensError::NotLinked)?;
    let mut found = find_app_screens(&project.root.join(code))?;
    let mut drawn: Vec<_> = project
        .screens
        .iter()
        .filter_map(|(id, s)| {
            let code = s.doc.code.as_ref()?;
            let source = tidy(&found.root.join(code.source.as_ref()?));
            Some((s.area() != Area::Production, id, source, &code.route))
        })
        .collect();
    // An exploration often has the same code as the screen it explores.
    drawn.sort();
    let mut sharing: HashMap<String, usize> = HashMap::new();
    for screen in found.apps.iter().flat_map(|a| &a.screens) {
        *sharing.entry(screen.source.clone()).or_default() += 1;
    }
    for screen in found.apps.iter_mut().flat_map(|a| &mut a.screens) {
        let file = tidy(&found.root.join(&screen.source));
        // A Swift file can have several, which only the route tells apart.
        let alone = sharing[&screen.source] == 1;
        let drawn = drawn.iter().find(|(_, _, source, route)| {
            *source == file && (alone || route.as_ref() == Some(&screen.route))
        });
        screen.screen = drawn.map(|(_, id, _, _)| (*id).clone());
    }
    Ok(found)
}

/// The screens of the apps in a folder. Reads the names of files, what says how
/// each app is built, and Swift source. It writes nothing and runs nothing.
pub fn find_app_screens(root: &Path) -> Result<AppScreens, SetupError> {
    let limits = Limits {
        // Routes are folders in folders.
        depth: 16,
        ..Limits::default()
    };
    let (mut found, files) = page_files(root, &limits)?;
    let apps: Vec<_> = std::mem::take(&mut found.apps)
        .into_iter()
        .filter(|a| !a.library)
        .collect();
    let mut own: Vec<Vec<&str>> = vec![Vec::new(); apps.len()];
    for file in files.iter().filter(|f| may_be_page(f)) {
        // An app can have another in one of its folders.
        let app = (0..apps.len())
            .filter(|&i| within(&apps[i].folder, file).is_some())
            .max_by_key(|&i| apps[i].folder.len());
        if let Some(app) = app {
            own[app].push(file);
        }
    }
    let mut bytes_left = limits.total_bytes;
    let mut listed = Vec::new();
    for (app, files) in apps.into_iter().zip(own) {
        if !SWIFT.contains(&app.made_with.as_str()) {
            listed.push(pages(app, &files));
            continue;
        }
        let mut read = Vec::new();
        for file in files.into_iter().filter(|f| is_swift_source(f)) {
            if bytes_left == 0 {
                found.truncated = true;
                break;
            }
            match read_text(&found.root.join(file), limits.file_bytes) {
                Ok(text) => {
                    bytes_left = bytes_left.saturating_sub(text.len() as u64);
                    read.push((file, text));
                }
                Err(reason) => found.skipped.push(Skipped {
                    path: file.to_owned(),
                    reason,
                }),
            }
        }
        listed.push(views(app, &read));
    }
    Ok(AppScreens {
        root: found.root,
        apps: listed,
        skipped: found.skipped,
        truncated: found.truncated,
    })
}

/// What apps are made with that can be written in SwiftUI.
const SWIFT: &[&str] = &["Xcode project", "Swift package"];

/// Whether it could have a view of the app, and not a test of one.
fn is_swift_source(path: &str) -> bool {
    path.ends_with(".swift")
        && !stem(path).ends_with("Tests")
        && !folders(path).any(|f| f.ends_with("Tests"))
}

/// A SwiftUI app and the views it opens.
fn views(app: FoundApp, files: &[(&str, String)]) -> AppPages {
    let texts: Vec<&str> = files.iter().map(|(_, text)| text.as_str()).collect();
    let opened = swiftui::screens(&texts);
    let covered = opened.is_some();
    let screens: Vec<_> = opened
        .unwrap_or_default()
        .into_iter()
        .map(|o| AppScreen {
            name: swiftui::name(&o.view),
            route: o.view,
            source: files[o.file].0.to_owned(),
            needs: Vec::new(),
            opens_as: Some(o.opens_as),
            screen: None,
        })
        .collect();
    let note = match (covered, screens.is_empty()) {
        (false, _) => {
            Some("Screens finds the screens in this kind of app only when it uses SwiftUI")
        }
        (true, true) => Some("none of its SwiftUI views is opened in a way Screens can follow"),
        _ => None,
    };
    AppPages {
        web: app.platforms.contains(&Platform::Web),
        file: app.file,
        folder: app.folder,
        name: app.name,
        made_with: app.made_with,
        covered,
        guessed: covered,
        note: note.map(str::to_owned),
        screens,
    }
}

/// How a framework turns files into pages.
struct Router {
    made_with: &'static str,
    /// The folders with pages. Of each group, the first one with any counts, as
    /// the framework doesn't look at the others then.
    folders: &'static [&'static [&'static str]],
    /// A file one of the folders must have, by its name without the ending, and
    /// what an app without it doesn't use. Its folders then mean nothing.
    needs: Option<(&'static str, &'static str)>,
    /// The route's parts, from the path in that folder. None if it isn't a page.
    route: fn(folder: &str, path: &str) -> Option<Vec<String>>,
}

/// Add a framework's here.
const ROUTERS: &[Router] = &[
    Router {
        made_with: "Next.js",
        folders: &[&["app", "pages"], &["src/app", "src/pages"]],
        needs: None,
        route: next,
    },
    Router {
        made_with: "SvelteKit",
        folders: &[&["src/routes"]],
        needs: None,
        route: sveltekit,
    },
    Router {
        made_with: "Nuxt",
        folders: &[&["app/pages"], &["pages"], &["src/pages"]],
        needs: None,
        route: nuxt,
    },
    Router {
        made_with: "Astro",
        folders: &[&["src/pages"]],
        needs: None,
        route: astro,
    },
    Router {
        made_with: "Expo",
        folders: &[&["app"], &["src/app"]],
        needs: Some(("_layout", "Expo Router")),
        route: expo,
    },
];

/// Folders whose files can be pages, so that what is in them is looked at
/// whatever it is called.
pub(super) fn in_page_folder(path: &str) -> bool {
    path.split('/')
        .any(|dir| matches!(dir, "app" | "pages" | "routes"))
}

/// Whether a file could be a page in one of the [`ROUTERS`].
pub(super) fn may_be_page(path: &str) -> bool {
    let name = file_name(path);
    if name.ends_with(".swift") {
        return true;
    }
    let page = name.rsplit_once('.').is_some_and(|(_, end)| {
        matches!(
            end,
            "tsx" | "ts" | "jsx" | "js" | "mdx" | "md" | "svelte" | "vue" | "astro" | "html"
        )
    });
    let beside = [".test.", ".spec.", ".stories.", ".d."];
    page && !beside.iter().any(|b| name.contains(b)) && in_page_folder(parent(path))
}

fn pages(app: FoundApp, files: &[&str]) -> AppPages {
    let router = ROUTERS.iter().find(|r| r.made_with == app.made_with);
    let mut screens = router.map_or_else(Vec::new, |r| r.screens(&app.folder, files));
    screens.sort_by(|a, b| a.route.cmp(&b.route));
    let missing = router.and_then(|r| r.missing(&app.folder, files));
    let note = match (router, missing) {
        (None, _) => Some("Screens can't find the screens in this kind of app yet".to_owned()),
        (_, Some(what)) => Some(format!(
            "Screens finds the screens in this kind of app only when it uses {what}"
        )),
        (Some(r), _) if screens.is_empty() => {
            let folders: Vec<_> = r.folders.concat();
            Some(format!("no pages in {}", folders.join(", ")))
        }
        _ => None,
    };
    AppPages {
        web: app.platforms.contains(&Platform::Web),
        file: app.file,
        folder: app.folder,
        name: app.name,
        made_with: app.made_with,
        covered: router.is_some() && missing.is_none(),
        guessed: false,
        note,
        screens,
    }
}

impl Router {
    /// What the app would have to use for its files to be pages.
    fn missing(&self, app: &str, files: &[&str]) -> Option<&'static str> {
        let (needed, what) = self.needs?;
        let mut folders = self.folders.iter().copied().flatten();
        let has = folders.any(|folder| {
            files.iter().any(|file| {
                let path = within(app, file).and_then(|f| within(folder, f));
                path.is_some_and(|p| parent(p).is_empty() && stem(p) == needed)
            })
        });
        (!has).then_some(what)
    }

    fn screens(&self, app: &str, files: &[&str]) -> Vec<AppScreen> {
        if self.missing(app, files).is_some() {
            return Vec::new();
        }
        for group in self.folders {
            let mut screens: Vec<AppScreen> = Vec::new();
            for &file in files {
                let page = group.iter().find_map(|folder| {
                    let path = within(folder, within(app, file)?)?;
                    (self.route)(folder, path)
                });
                let Some(parts) = page else { continue };
                let screen = screen(file, &parts);
                // In Nuxt `users.vue` goes around the pages in `users/`, whose
                // index is the page itself.
                match screens.iter_mut().find(|s| s.route == screen.route) {
                    Some(other) if stem(file) == "index" => *other = screen,
                    Some(_) => {}
                    None => screens.push(screen),
                }
            }
            if !screens.is_empty() {
                return screens;
            }
        }
        Vec::new()
    }
}

fn screen(file: &str, parts: &[String]) -> AppScreen {
    let words = |part: &String| {
        if part.contains('[') {
            return part.clone();
        }
        let text = part.replace(['-', '_'], " ");
        let mut chars = text.chars();
        let first = chars.next().map(|c| c.to_uppercase().to_string());
        first.unwrap_or_default() + chars.as_str()
    };
    AppScreen {
        name: match parts {
            [] => "Home".to_owned(),
            _ => parts.iter().map(words).collect::<Vec<_>>().join(" / "),
        },
        route: format!("/{}", parts.join("/")),
        source: file.to_owned(),
        needs: parts.iter().flat_map(|p| needs(p)).collect(),
        opens_as: None,
        screen: None,
    }
}

/// The parameters in a part of a route, without the optional ones in `[[ ]]`.
fn needs(part: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut rest = part;
    while let Some((_, after)) = rest.split_once('[') {
        let optional = after.starts_with('[');
        let Some((name, after)) = after.split_once(']') else {
            break;
        };
        if !optional {
            names.push(name.trim_start_matches("...").to_owned());
        }
        rest = after;
    }
    names
}

/// The path inside a folder, `""` being the root.
fn within<'a>(folder: &str, path: &'a str) -> Option<&'a str> {
    if folder.is_empty() {
        return Some(path);
    }
    path.strip_prefix(folder)?.strip_prefix('/')
}

fn stem(path: &str) -> &str {
    let name = file_name(path);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

fn ends_in(path: &str, ends: &[&str]) -> bool {
    path.rsplit_once('.')
        .is_some_and(|(_, end)| ends.contains(&end))
}

fn folders(path: &str) -> impl Iterator<Item = &str> {
    parent(path).split('/').filter(|p| !p.is_empty())
}

/// `(shop)` groups files and isn't part of the route.
fn is_group(part: &str) -> bool {
    part.starts_with('(') && part.ends_with(')')
}

/// The route of a page that is named by its file, with `index` for its folder.
fn by_file(path: &str) -> Vec<String> {
    let name = Some(stem(path)).filter(|s| *s != "index");
    folders(path).chain(name).map(str::to_owned).collect()
}

fn next(folder: &str, path: &str) -> Option<Vec<String>> {
    if !ends_in(path, &["tsx", "ts", "jsx", "js", "mdx", "md"]) {
        return None;
    }
    if folder.ends_with("pages") {
        // `_app` and `_document` go around every page, and `api` has none.
        let parts = by_file(path);
        let page = !stem(path).starts_with('_') && parts.first().is_none_or(|p| p != "api");
        return page.then_some(parts);
    }
    if stem(path) != "page" {
        return None;
    }
    let mut parts = Vec::new();
    for part in folders(path) {
        // Private folders, and pages shown inside another one: a slot, or a
        // route that is intercepted, as in `(.)photo`.
        if part.starts_with(['_', '@']) || part.starts_with("(.") {
            return None;
        }
        if !is_group(part) {
            parts.push(part.to_owned());
        }
    }
    Some(parts)
}

fn sveltekit(_: &str, path: &str) -> Option<Vec<String>> {
    // `+page@.svelte` is a page with another layout.
    let stem = file_name(path).strip_suffix(".svelte")?;
    if stem != "+page" && !stem.starts_with("+page@") {
        return None;
    }
    let parts = folders(path).filter(|p| !is_group(p));
    Some(parts.map(without_matchers).collect())
}

/// `[id=integer]` is the parameter `id`, with a check of its value.
fn without_matchers(part: &str) -> String {
    let mut out = String::new();
    let mut in_matcher = false;
    for c in part.chars() {
        match c {
            '=' if out.contains('[') => in_matcher = true,
            ']' => in_matcher = false,
            _ => {}
        }
        if !in_matcher {
            out.push(c);
        }
    }
    out
}

fn nuxt(_: &str, path: &str) -> Option<Vec<String>> {
    let page = ends_in(path, &["vue", "tsx", "jsx"]);
    page.then(|| by_file(path).into_iter().filter(|p| !is_group(p)).collect())
}

fn astro(_: &str, path: &str) -> Option<Vec<String>> {
    // Scripts there answer requests. A name with `_` in front is left out.
    let page = ends_in(path, &["astro", "md", "mdx", "html"])
        && !path.split('/').any(|p| p.starts_with('_'));
    page.then(|| by_file(path))
}

fn expo(_: &str, path: &str) -> Option<Vec<String>> {
    // `_layout` goes around pages, `+not-found` and `orders+api` are special, and
    // `index.web` is another version of `index` for one platform.
    let stem = stem(path);
    let page = ends_in(path, &["tsx", "ts", "jsx", "js"])
        && !stem.starts_with('_')
        && !stem.contains('+')
        && ![".web", ".ios", ".android", ".native"]
            .iter()
            .any(|platform| stem.ends_with(platform));
    page.then(|| by_file(path).into_iter().filter(|p| !is_group(p)).collect())
}
