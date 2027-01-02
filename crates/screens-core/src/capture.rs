//! Screens from a running web app. [`SCRIPT`] runs in the page, in any browser,
//! and says what the browser worked out: where everything is, computed styles,
//! text, roles and labels. [`draw`] turns that into a screen with auto layout and
//! the project's tokens, and [`add`] puts it in the project. [`draw_all`] does so
//! for one page captured at several widths, which become one screen, and in dark,
//! which gives tokens their values in dark mode.
//!
//! A capture comes from a page, so nothing in it is trusted: sizes are bounded,
//! names are cleaned, and it can only add files. What a screen can't show, and
//! values that several tokens have, are listed rather than guessed.

mod align;
mod build;
mod dark;
mod layout;
mod link;
mod merge;
mod pictures;

use crate::breakpoints::system_breakpoints;
use crate::color::Color;
use crate::diagnostic::Diagnostic;
use crate::edit::{self, EditError, SectionChange};
use crate::measured::Measured;
use crate::model::*;
use crate::project::{Loaded, Project};
use crate::resolve::{TextMeasurer, View, resolve_view};
use crate::setup::{AppScreen, AppScreens, IMPORTED};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

pub use dark::{Dark, DarkPlace, LeftInDark, dark_files, dark_place, set_dark};

/// The body of an async JavaScript function that reads the page it runs in and
/// returns a [`Capture`] as JSON text.
pub const SCRIPT: &str = include_str!("capture/page.js");
/// Runs before a page's own scripts, and tells when what it asked for has come.
pub const WATCH: &str = concat!(
    include_str!("capture/watch.js"),
    include_str!("capture/same-window.js")
);
/// Hosts that handle new windows themselves must preserve the page's opener.
pub const WATCH_WITH_POPUPS: &str = include_str!("capture/watch.js");

/// The version of [`SCRIPT`]'s reply this reads.
const VERSION: u32 = 1;
/// Larger than any page, to keep the numbers in files sensible.
const MAX_SIZE: f64 = 100_000.0;
/// The least of a wider page that has to be in the narrower one, of the smaller
/// of the two, for them to be one screen.
const ALIKE: f64 = 0.5;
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
    /// It is the page's dark appearance.
    #[serde(default)]
    pub dark: bool,
    /// The fill in the page's dark appearance, and its variables.
    #[serde(skip)]
    in_dark: Option<(String, Vec<String>)>,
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
    /// Where its element is in the one of the layer around it.
    #[serde(default)]
    dom: Option<String>,
    /// How many nodes its element has in it.
    #[serde(default)]
    nodes: Option<u32>,
    /// Which part of the page it is, the same at every width.
    #[serde(skip)]
    number: usize,
    /// The same layer in the page's dark appearance.
    #[serde(skip)]
    in_dark: Option<Box<Layer>>,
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
    /// The color in the page's dark appearance, and its variables.
    #[serde(skip)]
    in_dark: Option<(String, Links)>,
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

/// A size to show a page in, and the breakpoint it is for.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct PageSize {
    /// None for the base design.
    pub breakpoint: Option<String>,
    #[serde(flatten)]
    pub size: Size,
}

/// The sizes to capture a page in for a screen with each of the project's
/// breakpoints, narrowest first. The first is [`page_size`].
pub fn page_sizes(project: &Project) -> Vec<PageSize> {
    let base = page_size(project);
    let first = project.ordered_screens().into_iter().next();
    let (system, _) = system_breakpoints(project);
    let mut all = vec![PageSize {
        breakpoint: None,
        size: base,
    }];
    let wider: Vec<_> = system.iter().filter(|b| b.min_width > base.width).collect();
    for (i, b) in wider.iter().enumerate() {
        // As the project's screens are there, unless that is the next one's.
        let entry = first.and_then(|s| s.doc.breakpoints.get(&b.name));
        let end = wider.get(i + 1).map_or(MAX_SIZE, |next| next.min_width);
        let width = entry.and_then(|e| e.width);
        let width = width.filter(|w| *w >= b.min_width && *w < end);
        let height = entry.and_then(|e| e.height).unwrap_or(base.height);
        all.push(PageSize {
            breakpoint: Some(b.name.clone()),
            size: Size {
                width: width.unwrap_or(b.min_width),
                height: height.clamp(400.0, 1200.0),
            },
        });
    }
    all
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
    /// Each width it was captured at, narrowest first. `frames` and `auto_layout`
    /// above are the first one's.
    pub widths: Vec<Width>,
}

/// How a page came across at one width.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Width {
    pub width: f64,
    /// None for the base design.
    pub breakpoint: Option<String>,
    pub frames: usize,
    pub auto_layout: usize,
    pub moved: usize,
}

/// A page as a screen, that isn't in the project yet.
#[derive(Clone, Debug)]
pub struct Drawn {
    pub screen: Screen,
    /// Its pictures, by their path in the project.
    pub files: BTreeMap<String, Vec<u8>>,
    pub report: Report,
}

/// What the captures of one page became.
#[derive(Clone, Debug)]
pub struct Page {
    /// One screen, or more when the page is too different at some widths. Those
    /// after the first are for the widths that aren't in the one before.
    pub screens: Vec<Drawn>,
    /// What its dark appearance says about the tokens, if it was captured.
    pub dark: Option<Dark>,
}

#[derive(Debug, thiserror::Error)]
pub enum CaptureError {
    #[error("this isn't a capture of a page: {0}")]
    Unreadable(String),
    #[error("the page has nothing on it to draw")]
    Empty,
    #[error("`{route}` is in the project already, as `{screen}`")]
    Drawn { route: String, screen: String },
    #[error("these captures can't go together: {0}")]
    Apart(String),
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
    let mut all = draw_all(project, vec![capture.clone()], page, measurer)?;
    Ok(all.screens.remove(0))
}

/// Turns the captures of one page into a screen of the project: the narrowest is
/// its base design, and wider ones what is different at their breakpoints. A
/// width that has too little of the others gets a screen of its own. Those in
/// dark only say what the values of tokens are there. It writes nothing.
pub fn draw_all(
    project: &Project,
    captures: Vec<Capture>,
    page: Option<&AppScreen>,
    measurer: &dyn TextMeasurer,
) -> Result<Page, CaptureError> {
    let captures = in_order(captures)?;
    let has_dark = captures.iter().any(|c| c.in_dark.is_some());
    let first = &captures[0];
    let route = page.map_or(first.path(), |p| &p.route).to_owned();
    let same = |s: &&Loaded<Screen>| {
        let code = s.doc.code.as_ref();
        code.is_some_and(|c| c.route.as_deref() == Some(&route))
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
        return Err(CaptureError::Drawn { route, screen });
    }
    let name = page.map_or_else(|| name_of(first), |p| p.name.clone());
    let code = ScreenCode {
        route: Some(route),
        source: page.map(|p| p.source.clone()),
    };
    let mut screens: Vec<Drawn> = Vec::new();
    let mut seen = dark::Seen::default();
    let mut rest = captures;
    while !rest.is_empty() {
        let (mut group, apart) = alike(rest);
        rest = apart;
        let name = match screens.is_empty() {
            true => name.clone(),
            false => format!("{name}, {} wide", group[0].width),
        };
        let id = free_id(project, &build::slug(&name, "page"));
        let drawn = draw_group(project, &mut group, id, name, code.clone(), measurer)?;
        seen.add(&drawn.1);
        screens.push(drawn.0);
    }
    Ok(Page {
        screens,
        dark: has_dark.then(|| dark::values(project, &seen)),
    })
}

/// The captures in light from narrow to wide, each with what it has in dark.
fn in_order(captures: Vec<Capture>) -> Result<Vec<Capture>, CaptureError> {
    let apart = |why: String| Err(CaptureError::Apart(why));
    let (dark, mut light): (Vec<_>, Vec<_>) = captures.into_iter().partition(|c| c.dark);
    // An app that is always dark has no other appearance.
    let dark = match light.is_empty() {
        true => {
            light = dark;
            Vec::new()
        }
        false => dark,
    };
    light.sort_by(|a, b| a.width.total_cmp(&b.width));
    let Some(first) = light.first() else {
        return Err(CaptureError::Empty);
    };
    if let Some(other) = light.iter().chain(&dark).find(|c| c.path() != first.path()) {
        return apart(format!(
            "one is of `{}` and another of `{}`",
            first.path(),
            other.path()
        ));
    }
    if let Some(two) = light.windows(2).find(|two| two[0].width == two[1].width) {
        return apart(format!("two have the width {}", two[0].width));
    }
    let mut done = Vec::new();
    for dark in &dark {
        let width = dark.width;
        if done.contains(&width) {
            return apart(format!("two in dark have the width {width}"));
        }
        done.push(width);
        let Some(light) = light.iter_mut().find(|c| c.width == width) else {
            return apart(format!(
                "one in dark has the width {width}, and none in light does"
            ));
        };
        add_dark(light, dark);
    }
    Ok(light)
}

/// Notes on each layer what it is like in dark.
fn add_dark(light: &mut Capture, dark: &Capture) {
    light.in_dark = Some((dark.fill.clone(), dark.fill_links.clone()));
    let mut union = align::Union::default();
    let numbers = union.add(light);
    let found = union.find(dark);
    let index: HashMap<usize, usize> = found.into_iter().map(|(i, n)| (n, i)).collect();
    for (layer, number) in light.layers.iter_mut().zip(numbers) {
        let Some(other) = index.get(&number).map(|&i| &dark.layers[i]) else {
            continue;
        };
        if layer.runs.len() == other.runs.len() {
            for (run, other) in layer.runs.iter_mut().zip(&other.runs) {
                run.in_dark = Some((other.color.clone(), other.links.clone()));
            }
        }
        layer.in_dark = Some(Box::new(other.clone()));
    }
}

/// The captures that have enough in common with the narrowest to be one screen,
/// with their layers numbered, and the others.
fn alike(captures: Vec<Capture>) -> (Vec<Capture>, Vec<Capture>) {
    let mut union = align::Union::default();
    let (mut group, mut apart) = (Vec::new(), Vec::new());
    let mut least = 0;
    for mut capture in captures {
        if !group.is_empty() && align::shared(&union, least, &capture) < ALIKE {
            apart.push(capture);
            continue;
        }
        least = capture.layers.len();
        let numbers = union.add(&capture);
        for (layer, number) in capture.layers.iter_mut().zip(numbers) {
            layer.number = number;
        }
        group.push(capture);
    }
    (group, apart)
}

fn draw_group(
    project: &Project,
    captures: &mut [Capture],
    id: String,
    name: String,
    code: ScreenCode,
    measurer: &dyn TextMeasurer,
) -> Result<(Drawn, dark::Seen), CaptureError> {
    let widths: Vec<f64> = captures.iter().map(|c| c.width).collect();
    let (system, _) = system_breakpoints(project);
    let breakpoints = merge::breakpoints(&system, &widths).map_err(CaptureError::Apart)?;
    let measurer = &Measured::new(measurer);
    let mut shared = build::Shared::default();
    // A box can be needed at one width only, and then it is there at each. That
    // can need another, so this goes on until nothing is new.
    if captures.len() > 1 {
        let mut known = 0;
        loop {
            for capture in &*captures {
                let mut maker = build::Maker::new(project, capture, &id, measurer, shared);
                maker.page();
                shared = maker.finish().1;
            }
            let now = shared.again();
            if now == known {
                break;
            }
            known = now;
        }
    }
    let mut drawn = Vec::new();
    let mut made: Option<build::Made> = None;
    let mut base_fill: Option<ColorValue> = None;
    for (i, capture) in captures.iter().enumerate() {
        let mut maker = build::Maker::new(project, capture, &id, measurer, shared);
        let mut plan = maker.page().ok_or(CaptureError::Empty)?;
        let fill = maker.page_fill();
        let mut screen = Screen {
            format: FORMAT_VERSION.into(),
            id: id.clone(),
            name: name.clone(),
            explores: None,
            explores_version: None,
            view: None,
            platform: None,
            description: None,
            width: capture.width,
            height: capture.height,
            fill: Some(fill.clone()),
            modes: Modes::new(),
            code: Some(code.clone()),
            children: Vec::new(),
            breakpoints: BTreeMap::new(),
            states: BTreeMap::new(),
            behavior: Behavior::default(),
            comments: Vec::new(),
        };
        // A screen has one fill, so the frame around everything has another.
        match &base_fill {
            Some(base) if *base != fill => plan.node.fill = Some(fill),
            Some(_) => {}
            None => base_fill = Some(fill),
        }
        let shape = layout::fit(project, &mut screen, &mut plan, &mut maker.linker, measurer);
        let (of_this, next) = maker.finish();
        shared = next;
        match &mut made {
            Some(made) => made.add(of_this),
            None => made = Some(of_this),
        }
        let width = Width {
            width: capture.width,
            breakpoint: breakpoints.get(&i).map(|(name, _)| name.clone()),
            frames: shape.frames,
            auto_layout: shape.auto_layout,
            moved: shape.moved,
        };
        drawn.push((screen, plan, width));
    }
    let mut made = made.ok_or(CaptureError::Empty)?;
    let mut drawn = drawn.into_iter();
    let (mut screen, _, width) = drawn.next().ok_or(CaptureError::Empty)?;
    let (mut widths, mut plans, mut wider) = (vec![width], Vec::new(), Vec::new());
    for (i, (screen, plan, width)) in drawn.enumerate() {
        let (breakpoint, starts) = breakpoints[&(i + 1)].clone();
        wider.push(merge::Drawing {
            breakpoint,
            starts,
            width: screen.width,
            height: screen.height,
            children: screen.children,
        });
        plans.push(plan);
        widths.push(width);
    }
    screen.behavior.notes = std::mem::take(&mut made.notes);
    let renamed = merge::widths(&mut screen, wider);
    check(
        project,
        &screen,
        &plans,
        &renamed,
        &mut widths[1..],
        measurer,
    );
    let seen = made.dark.clone();
    let drawn = Drawn {
        report: made.report(&screen, widths),
        screen,
        files: shared.files,
    };
    Ok((drawn, seen))
}

/// Counts the layers that aren't where the browser had them at each breakpoint,
/// by laying out the screen as it is now.
fn check(
    project: &Project,
    screen: &Screen,
    plans: &[build::Plan],
    renamed: &merge::Renamed,
    widths: &mut [Width],
    measurer: &dyn TextMeasurer,
) {
    if plans.is_empty() {
        return;
    }
    let mut trial = project.detached();
    let loaded = Loaded {
        path: format!("{}/{}.json", Area::Production.dir(), screen.id),
        doc: screen.clone(),
    };
    trial.screens.insert(screen.id.clone(), loaded);
    for ((plan, names), width) in plans.iter().zip(renamed).zip(widths) {
        let view = View {
            breakpoint: width.breakpoint.as_deref(),
            ..View::default()
        };
        let resolved = resolve_view(&trial, &screen.id, &view, measurer);
        let places = resolved.map_or_else(
            |_| HashMap::new(),
            |(at, _)| {
                let all = at.walk().into_iter();
                all.map(|(n, _)| (n.id.clone(), n.rect)).collect()
            },
        );
        let name = |id: &str| names.get(id).map_or(id, String::as_str).to_owned();
        width.moved = layout::off(plan, &places, &name);
    }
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
