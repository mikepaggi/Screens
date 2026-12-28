//! Screens from a running web app. [`SCRIPT`] runs in the page, in any browser,
//! and says what the browser worked out: where everything is, computed styles,
//! text, roles and labels. [`draw`] turns that into a screen with auto layout and
//! the project's tokens, and [`add`] puts it in the project.
//!
//! A capture comes from a page, so nothing in it is trusted: sizes are bounded,
//! names are cleaned, and it can only add files. What a screen can't show, and
//! values that several tokens have, are listed rather than guessed.

mod build;
mod layout;
mod link;
mod pictures;

use crate::color::Color;
use crate::diagnostic::Diagnostic;
use crate::edit::{self, EditError, SectionChange};
use crate::measured::Measured;
use crate::model::*;
use crate::project::Project;
use crate::resolve::TextMeasurer;
use crate::setup::{AppScreen, AppScreens, IMPORTED};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The body of an async JavaScript function that reads the page it runs in and
/// returns a [`Capture`] as JSON text.
pub const SCRIPT: &str = include_str!("capture/page.js");

/// The version of [`SCRIPT`]'s reply this reads.
const VERSION: u32 = 1;
/// Larger than any page, to keep the numbers in files sensible.
const MAX_SIZE: f64 = 100_000.0;
/// How wide to show a page when the project doesn't say.
const PHONE: Size = Size {
    width: 390.0,
    height: 844.0,
};

/// What [`SCRIPT`] read from a page.
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Capture {
    pub version: u32,
    /// Without what comes after `?` or `#`, which can be private.
    pub url: String,
    #[serde(default)]
    pub title: String,
    pub width: f64,
    pub height: f64,
    pub view_height: f64,
    pub fill: String,
    #[serde(default)]
    pub fill_links: Vec<String>,
    /// The fonts the page brought with it.
    #[serde(default)]
    pub web_fonts: Vec<String>,
    /// Each after the one around it.
    layers: Vec<Layer>,
    /// The files of pictures, as Base64, by the key their layers have.
    #[serde(default)]
    pub images: BTreeMap<String, String>,
    /// Pictures the page may not read itself, as they are another site's.
    /// Whoever runs the script can put them in `images`.
    #[serde(default)]
    pub missing: Vec<MissingImage>,
    /// What was left out, apart from what a layer says itself.
    #[serde(default)]
    lost: BTreeMap<String, usize>,
    /// The page has more layers than are read.
    #[serde(default)]
    cut: bool,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct MissingImage {
    pub key: String,
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum LayerKind {
    Box,
    Text,
    Picture,
    /// A control the browser draws, such as a checkbox.
    Control,
    /// A video, canvas or page in the page.
    Embed,
}

/// CSS variables that rules for an element use, by what they set.
type Links = BTreeMap<String, Vec<String>>;

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct Layer {
    kind: LayerKind,
    /// The index of the layer around it, or -1.
    parent: i64,
    /// From the page's top left corner: x, y, width and height.
    at: [f64; 4],
    #[serde(default)]
    tag: String,
    #[serde(default)]
    input: Option<String>,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    role: Option<String>,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    level: Option<f64>,
    #[serde(default)]
    hidden: bool,
    #[serde(default)]
    checked: bool,
    #[serde(default)]
    fill: Option<String>,
    /// Top, right, bottom and left, each with its width and color.
    #[serde(default)]
    borders: Option<[Option<(f64, String)>; 4]>,
    #[serde(default)]
    radii: Option<[f64; 4]>,
    #[serde(default)]
    opacity: Option<f64>,
    #[serde(default)]
    clip: bool,
    #[serde(default)]
    position: Option<String>,
    #[serde(default)]
    z: Option<f64>,
    #[serde(default)]
    flow: Option<Flow>,
    /// Padding and border together: top, right, bottom and left.
    #[serde(default)]
    inside: Option<[f64; 4]>,
    #[serde(default)]
    links: Links,
    #[serde(default)]
    lost: Vec<String>,
    // Pictures and controls.
    #[serde(default)]
    svg: Option<String>,
    #[serde(default)]
    color: Option<String>,
    #[serde(default)]
    image: Option<String>,
    #[serde(default)]
    fit: Option<String>,
    #[serde(default)]
    natural: Option<[f64; 2]>,
    #[serde(default)]
    accent: Option<String>,
    // Text.
    /// The width of the words themselves.
    #[serde(default)]
    ink: f64,
    #[serde(default)]
    lines: usize,
    #[serde(default)]
    line_height: f64,
    #[serde(default)]
    align: String,
    #[serde(default)]
    rtl: bool,
    #[serde(default)]
    runs: Vec<Run>,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct Flow {
    display: String,
    direction: String,
    wrap: bool,
    justify: String,
    align: String,
}

/// Words that look the same.
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct Run {
    text: String,
    color: String,
    family: String,
    size: f64,
    weight: f64,
    #[serde(default)]
    italic: bool,
    #[serde(default)]
    underline: bool,
    /// The same number for the words of one link.
    #[serde(default)]
    link: Option<u32>,
    #[serde(default)]
    links: Links,
    #[serde(default)]
    lost: Vec<String>,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

/// What to show the page in, so that it is captured as wide as the project's
/// screens: like the first one, or else as a phone. That is below the first
/// breakpoint, as the base design is the narrowest.
pub fn page_size(project: &Project) -> Size {
    let first = project.ordered_screens().into_iter().next();
    first.map_or(PHONE, |s| Size {
        width: s.doc.width.clamp(200.0, 2000.0),
        height: s.doc.height.clamp(400.0, 1200.0),
    })
}

/// Something of a page that its screen doesn't have.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Lost {
    /// A stable name, such as `shadow`.
    pub kind: String,
    pub text: String,
    /// How many times.
    pub count: usize,
    /// The layers it was on, as far as there are any.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<String>,
}

/// A value that several tokens have, so that it was left as it is.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Unclear {
    pub field: String,
    pub value: String,
    pub tokens: Vec<String>,
    pub layers: Vec<String>,
}

/// How a page came across.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub layers: usize,
    /// Frames with several layers in them, and how many of those use auto layout.
    pub frames: usize,
    pub auto_layout: usize,
    /// Layers more than 2 points from where the browser had them.
    pub moved: usize,
    /// Values that refer to a token.
    pub linked: usize,
    /// Values no token has, so that they were left as they are.
    pub raw: usize,
    pub unclear: Vec<Unclear>,
    pub lost: Vec<Lost>,
}

/// A page as a screen, that isn't in the project yet.
#[derive(Clone, Debug)]
pub struct Drawn {
    pub screen: Screen,
    /// Its pictures, by their path in the project.
    pub files: BTreeMap<String, Vec<u8>>,
    pub report: Report,
}

#[derive(Debug, thiserror::Error)]
pub enum CaptureError {
    #[error("this isn't a capture of a page: {0}")]
    Unreadable(String),
    #[error("the page has nothing on it to draw")]
    Empty,
    #[error("`{route}` is in the project already, as `{screen}`")]
    Drawn { route: String, screen: String },
    #[error("the page can't be drawn as a screen: {0}")]
    Invalid(String),
    #[error(transparent)]
    Edit(#[from] EditError),
}

impl Capture {
    /// Reads and checks what the script returned.
    pub fn read(json: serde_json::Value) -> Result<Capture, CaptureError> {
        let mut capture: Capture =
            serde_json::from_value(json).map_err(|e| CaptureError::Unreadable(e.to_string()))?;
        let bad = |why: String| Err(CaptureError::Unreadable(why));
        if capture.version != VERSION {
            return bad(format!("its version is {}", capture.version));
        }
        for size in [
            &mut capture.width,
            &mut capture.height,
            &mut capture.view_height,
        ] {
            if *size < 1.0 {
                return bad("the page has no size".into());
            }
            *size = size.min(MAX_SIZE).round();
        }
        for (i, layer) in capture.layers.iter_mut().enumerate() {
            if layer.parent >= i as i64 || layer.parent < -1 {
                return bad(format!("layer {i} is in a layer that comes after it"));
            }
            for n in &mut layer.at {
                *n = n.clamp(-MAX_SIZE, MAX_SIZE);
            }
        }
        Ok(capture)
    }

    /// The path the page was at, such as `/orders/12`.
    pub fn path(&self) -> &str {
        path_of(&self.url)
    }
}

/// The path in an address, without what comes after it.
pub fn path_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let path = rest.find('/').map_or("/", |i| &rest[i..]);
    let path = path.split(['?', '#']).next().unwrap_or("/");
    match path.trim_end_matches('/') {
        "" => "/",
        path => path,
    }
}

/// The app's page that a path shows, such as `/orders/[id]` for `/orders/12`. One
/// with fewer parameters comes first, as in the frameworks.
pub fn page_at<'a>(found: &'a AppScreens, path: &str) -> Option<&'a AppScreen> {
    let web = found.apps.iter().filter(|a| a.web);
    web.flat_map(|a| &a.screens)
        .filter(|s| shows(&s.route, path))
        .min_by_key(|s| (s.route.matches("...").count(), s.route.matches('[').count()))
}

/// Whether a route such as `/shop/[...parts]` is for a path.
fn shows(route: &str, path: &str) -> bool {
    fn go(route: &[&str], path: &[&str]) -> bool {
        let Some((first, rest)) = route.split_first() else {
            return path.is_empty();
        };
        if first.starts_with("[[") {
            let takes = if first.contains("...") { path.len() } else { 1 };
            return (0..=takes.min(path.len())).any(|n| go(rest, &path[n..]));
        }
        if first.starts_with("[...") {
            // SvelteKit's can be empty. Next.js has another page for that then,
            // which counts first.
            return (0..=path.len()).any(|n| go(rest, &path[n..]));
        }
        match path.split_first() {
            Some((part, after)) => (first.contains('[') || first == part) && go(rest, after),
            None => false,
        }
    }
    fn parts(path: &str) -> Vec<&str> {
        path.split('/').filter(|p| !p.is_empty()).collect()
    }
    go(&parts(route), &parts(path))
}

/// Turns a page into a screen of the project. `page` is what the app's files say
/// about it, if they do. It writes nothing.
pub fn draw(
    project: &Project,
    capture: &Capture,
    page: Option<&AppScreen>,
    measurer: &dyn TextMeasurer,
) -> Result<Drawn, CaptureError> {
    let route = page.map_or(capture.path(), |p| &p.route);
    let same = |s: &&crate::project::Loaded<Screen>| {
        let code = s.doc.code.as_ref();
        code.is_some_and(|c| c.route.as_deref() == Some(route))
    };
    let known = page.and_then(|p| p.screen.clone());
    let known = known.or_else(|| {
        project
            .screens
            .values()
            .find(same)
            .map(|s| s.doc.id.clone())
    });
    if let Some(screen) = known {
        return Err(CaptureError::Drawn {
            route: route.to_owned(),
            screen,
        });
    }
    let name = page.map_or_else(|| name_of(capture), |p| p.name.clone());
    let id = free_id(project, &build::slug(&name, "page"));
    let measurer = &Measured::new(measurer);
    let mut maker = build::Maker::new(project, capture, &id, measurer);
    let root = maker.page().ok_or(CaptureError::Empty)?;
    let mut screen = Screen {
        format: FORMAT_VERSION.into(),
        id,
        name,
        explores: None,
        explores_version: None,
        description: None,
        width: capture.width,
        height: capture.height,
        fill: Some(maker.page_fill()),
        modes: Modes::new(),
        code: Some(ScreenCode {
            route: Some(route.to_owned()),
            source: page.map(|p| p.source.clone()),
        }),
        children: Vec::new(),
        breakpoints: BTreeMap::new(),
        states: BTreeMap::new(),
        behavior: Behavior {
            notes: std::mem::take(&mut maker.notes),
            ..Default::default()
        },
        comments: Vec::new(),
    };
    let shape = layout::fit(project, &mut screen, root, &mut maker.linker, measurer);
    let (files, report) = maker.finish(&screen, shape);
    Ok(Drawn {
        screen,
        files,
        report,
    })
}

/// Its path in words, as [`AppScreen::name`] is, or for the start page the title.
fn name_of(capture: &Capture) -> String {
    let words = |part: &str| {
        let text = part.replace(['-', '_'], " ");
        let mut chars = text.chars();
        let first = chars.next().map(|c| c.to_uppercase().to_string());
        first.unwrap_or_default() + chars.as_str()
    };
    let parts: Vec<_> = capture
        .path()
        .split('/')
        .filter(|p| !p.is_empty())
        .collect();
    match parts.as_slice() {
        [] => "Home".to_owned(),
        parts => {
            let name = parts
                .iter()
                .map(|p| words(p))
                .collect::<Vec<_>>()
                .join(" / ");
            name.chars().filter(|c| !c.is_control()).take(60).collect()
        }
    }
}

fn free_id(project: &Project, base: &str) -> String {
    let taken = |id: &str| {
        let file = format!("{id}.json");
        project.screens.contains_key(id)
            || Area::ALL
                .iter()
                .any(|a| project.root.join(a.dir()).join(&file).exists())
    };
    let more = (2..).map(|n| format!("{base}-{n}"));
    let mut ids = std::iter::once(base.to_owned()).chain(more);
    ids.find(|id| !taken(id)).expect("numbers never run out")
}

/// Whether an imported screen may have a problem: one that the app has itself, or
/// a value with no token. Any other would be a mistake of the import.
pub fn is_the_apps(problem: &Diagnostic) -> bool {
    problem.code.starts_with("a11y-") || problem.code == "raw-value"
}

/// Adds the screen, its pictures and its place in the section "Imported", and
/// returns the files it wrote. A detached project writes none, and returns the
/// same ones.
pub fn add(project: &mut Project, drawn: &Drawn) -> Result<Vec<PathBuf>, CaptureError> {
    let mut written = Vec::new();
    for (path, bytes) in &drawn.files {
        let file = project.root.join(path);
        if !project.detached {
            let io = |e: std::io::Error| CaptureError::Invalid(format!("{path}: {e}"));
            std::fs::create_dir_all(file.parent().expect("in assets/")).map_err(io)?;
            std::fs::write(&file, bytes).map_err(io)?;
        }
        written.push(file);
    }
    let id = drawn.screen.id.clone();
    edit::write_new_screen(project, drawn.screen.clone(), Area::Production)?;
    written.push(project.root.join(&project.screens[&id].path));
    let section = project.sections.values().find(|s| s.doc.name == IMPORTED);
    let section = section.map(|s| s.doc.id.clone());
    let change = SectionChange {
        name: Some(IMPORTED.into()),
        add: vec![id],
        ..Default::default()
    };
    let section = match section {
        Some(id) => edit::set_section(project, &id, &change).map(|()| id)?,
        None => edit::new_section(project, None, &change)?,
    };
    written.push(project.root.join(&project.sections[&section].path));
    Ok(written)
}

/// A CSS color as it is written in a file: hex where that says all of it.
fn css_color(text: &str) -> Option<(String, Color)> {
    let mut color = crate::colorspace::SpaceColor::parse_css(text)?;
    // Browsers give an `oklch()` as `lab()`, which nobody wrote.
    if color.in_gamut(crate::colorspace::ColorSpace::Srgb) {
        color = color.convert(crate::colorspace::ColorSpace::Srgb);
    }
    Some((color.to_css(), color.to_color()))
}
