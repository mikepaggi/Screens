//! Screenshots of a whole project for review and handoff: every screen at its
//! base design and each breakpoint it defines, optionally in its other states,
//! in chosen token modes
//! or in every mode, in other languages, with larger text, and optionally with an
//! accessibility-annotated copy and reading-order notes, plus an `index.json`
//! that lists what was written. The CLI's `screens export` and the MCP
//! `screens_export` tool both use this.

use crate::{RenderError, RenderOptions, Renderer, SkiaRasterRenderer};
use screens_core::a11y::{A11yEntry, accessibility_tree, check_screen_in};
use screens_core::breakpoints::system_breakpoints;
use screens_core::diagnostic::Diagnostic;
use screens_core::display::{a11y_annotations, display_list};
use screens_core::model::{Modes, Screen};
use screens_core::modes::ModeSystem;
use screens_core::project::Project;
use screens_core::resolve::{View, resolve_view, text_scale};
use screens_core::states::{self, Arrival, DEFAULT_STATE};
use screens_core::validate::check_scaled_text;
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

/// Name of the file listing every exported image.
pub const INDEX_FILE: &str = "index.json";

#[derive(Clone, Debug)]
pub struct ExportOptions {
    /// Folder to write into; created if missing.
    pub dir: PathBuf,
    /// Screen ids to export, in this order; empty exports every screen in the
    /// project's screen order.
    pub screens: Vec<String>,
    /// Pixel density: 1.0 = one pixel per point, 2.0 = Retina.
    pub scale: f32,
    /// Also export each breakpoint a screen defines, not just its base design.
    pub breakpoints: bool,
    /// State to show every image in, in place of the normal design. Without
    /// `screens`, only the screens that have a look for it are exported.
    pub state: Option<String>,
    /// Also export each layout in every state the screen has a look for. A
    /// state that shows another screen is left to that screen's images. Does
    /// not go with `state`.
    pub all_states: bool,
    /// Token modes to show every image in, by collection, in place of the
    /// ones the screens use.
    pub modes: Modes,
    /// Also export each layout in every other mode of the collections `modes`
    /// leaves out, one collection at a time. The number of images grows with
    /// the number of modes, where every combination would multiply.
    pub all_modes: bool,
    /// Language to show every image in, in place of the source language.
    pub locale: Option<String>,
    /// Also export each layout in every other language the project has a
    /// string file for. It adds to the images of `all_modes` rather than
    /// multiplying them, and does not go with `locale`.
    pub all_locales: bool,
    /// How much larger to show the text in every image: 2 for 200%.
    pub text_scale: Option<f64>,
    /// Also export each layout with its text at each of these scales. Like
    /// `all_locales`, it adds images rather than multiplying them.
    pub add_text_scales: Vec<f64>,
    /// Also write `<name>.a11y.png` (reading-order outlines and badges) and
    /// `<name>.a11y.md` (what a screen reader announces, and the issues).
    pub a11y: bool,
}

impl Default for ExportOptions {
    fn default() -> Self {
        ExportOptions {
            dir: PathBuf::from("screenshots"),
            screens: Vec::new(),
            scale: 2.0,
            breakpoints: true,
            state: None,
            all_states: false,
            modes: Modes::new(),
            all_modes: false,
            locale: None,
            all_locales: false,
            text_scale: None,
            add_text_scales: Vec::new(),
            a11y: false,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("screen `{0}` does not exist")]
    NoScreen(String),
    /// A collection or mode the design system does not have.
    #[error("{0}")]
    Mode(String),
    /// A language the project does not have or that can't be shown yet.
    #[error("{0}")]
    Locale(String),
    /// A state no screen has a look for.
    #[error("{0}")]
    State(String),
    /// A text scale out of range.
    #[error("{0}")]
    TextScale(String),
    #[error("{0}")]
    Breakpoint(#[from] screens_core::breakpoints::BreakpointError),
    #[error(transparent)]
    Render(#[from] RenderError),
    #[error("writing {path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
}

/// One exported layout of a screen. Paths are relative to the export folder.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ExportedImage {
    pub screen: String,
    pub name: String,
    /// `None` for the base design.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub breakpoint: Option<String>,
    /// `None` for the normal design.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    /// The mode of every collection, for layers that do not set one. Only in
    /// exports that ask for modes.
    #[serde(skip_serializing_if = "Modes::is_empty")]
    pub modes: Modes,
    /// The language shown. Only in exports that ask for languages.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locale: Option<String>,
    /// How much larger than designed the text is, 2 at 200%. Only in exports
    /// that ask for a text scale.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_scale: Option<f64>,
    /// Size in points; the image is this times the scale in pixels.
    pub width: f64,
    pub height: f64,
    pub image: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub a11y: Option<ExportedA11y>,
    /// Problems found while resolving this layout (tokens, layout), and with
    /// text larger or smaller than designed, the text that does not fit.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ExportedA11y {
    pub image: String,
    pub notes: String,
    /// What is announced and where focus goes as the state shown appears.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arrival: Option<Arrival>,
    pub reading_order: Vec<A11yEntry>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub issues: Vec<Diagnostic>,
}

/// What `index.json` holds.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ExportReport {
    /// The export folder.
    pub dir: PathBuf,
    pub scale: f32,
    pub images: Vec<ExportedImage>,
}

/// Renders the screens `opts` names into `opts.dir`, and writes `index.json`.
pub fn export(
    project: &Project,
    renderer: &mut SkiaRasterRenderer,
    opts: &ExportOptions,
) -> Result<ExportReport, ExportError> {
    let state = opts.state.as_deref().filter(|s| *s != DEFAULT_STATE);
    if opts.all_states && opts.state.is_some() {
        return Err(ExportError::State(
            "choose one state or all of them, not both".into(),
        ));
    }
    let ids = if opts.screens.is_empty() {
        let mut ids = project.screen_order();
        if let Some(state) = state {
            ids.retain(|id| own_states(&project.screens[id].doc).any(|s| s == state));
            if ids.is_empty() {
                return Err(ExportError::State(format!(
                    "no screen has a design for the state `{state}`"
                )));
            }
        }
        ids
    } else {
        for id in &opts.screens {
            if !project.screens.contains_key(id) {
                return Err(ExportError::NoScreen(id.clone()));
            }
        }
        opts.screens.clone()
    };
    let chosen = project
        .modes
        .named(&opts.modes)
        .map_err(ExportError::Mode)?;
    let strings = &project.strings;
    let locale = match &opts.locale {
        Some(_) if opts.all_locales => {
            return Err(ExportError::Locale(
                "choose one language or all of them, not both".into(),
            ));
        }
        Some(asked) => Some(strings.locale(asked).map_err(ExportError::Locale)?),
        None => None,
    };
    // The source language is in the first image of each layout.
    let others: Vec<String> = strings
        .locales()
        .into_iter()
        .filter(|l| opts.all_locales && !l.source)
        .map(|l| l.locale)
        .collect();
    let first_locale = locale
        .clone()
        .or_else(|| opts.all_locales.then(|| strings.source_locale.clone()));
    let scale = |asked: f64| text_scale(asked).map_err(ExportError::TextScale);
    let first_scale = opts.text_scale.map(scale).transpose()?.unwrap_or(1.0);
    let mut other_scales: Vec<f64> = Vec::new();
    for asked in &opts.add_text_scales {
        let asked = scale(*asked)?;
        // The first image of each layout has the first scale already.
        if asked != first_scale && !other_scales.contains(&asked) {
            other_scales.push(asked);
        }
    }
    let scales_asked = opts.text_scale.is_some() || !opts.add_text_scales.is_empty();
    let scale_labels: Vec<String> = std::iter::once(&first_scale)
        .chain(&other_scales)
        .filter_map(|s| scale_label(*s))
        .collect();
    let named: Vec<&str> = locale
        .iter()
        .chain(&others)
        .chain(&scale_labels)
        .map(String::as_str)
        .collect();
    let labels = mode_labels(&project.modes, &named);
    let io = |path: &Path| {
        let path = path.to_path_buf();
        move |source| ExportError::Io { path, source }
    };
    std::fs::create_dir_all(&opts.dir).map_err(io(&opts.dir))?;
    // Narrowest first, the order the design system defines them in.
    let (system, _) = system_breakpoints(project);
    let render_opts = RenderOptions {
        scale: opts.scale,
        assets_root: project.root.clone(),
    };
    let mut images = Vec::new();
    for id in &ids {
        let screen = &project.screens[id].doc;
        let mut layouts: Vec<Option<String>> = vec![None];
        if opts.breakpoints {
            layouts.extend(
                system
                    .iter()
                    .filter(|b| screen.breakpoints.contains_key(&b.name))
                    .map(|b| Some(b.name.clone())),
            );
        }
        let mut shown_states = vec![state];
        if opts.all_states {
            shown_states.extend(own_states(screen).map(Some));
        }
        let state_labels = state_labels(shown_states.iter().flatten());
        let layouts = layouts
            .iter()
            .flat_map(|bp| shown_states.iter().map(move |state| (bp, *state)));
        for (bp, state) in layouts {
            let resolve = |modes: &Modes, locale: Option<&str>, scale: f64| {
                let view = View {
                    breakpoint: bp.as_deref(),
                    state,
                    modes: modes.clone(),
                    locale,
                    text_scale: scale,
                };
                resolve_view(project, id, &view, &*renderer)
            };
            let first = resolve(&chosen, first_locale.as_deref(), first_scale)?;
            // With the modes and language that go in the file name.
            let mut shown = vec![(chosen.clone(), locale.clone(), first)];
            if opts.all_modes {
                // The modes in use here are in the first image already.
                let used = shown[0].2.0.modes.clone();
                for (c, mode) in project.modes.variations() {
                    if chosen.contains_key(&c.name) || used[&c.name] == mode {
                        continue;
                    }
                    let mut modes = chosen.clone();
                    modes.insert(c.name.clone(), mode.to_owned());
                    let other = resolve(&modes, first_locale.as_deref(), first_scale)?;
                    shown.push((modes, locale.clone(), other));
                }
            }
            for other in &others {
                let resolved = resolve(&chosen, Some(other), first_scale)?;
                shown.push((chosen.clone(), Some(other.clone()), resolved));
            }
            for other in &other_scales {
                let resolved = resolve(&chosen, first_locale.as_deref(), *other)?;
                shown.push((chosen.clone(), locale.clone(), resolved));
            }
            for (modes, locale, (resolved, mut diagnostics)) in shown {
                let unfit = check_scaled_text(&resolved, &*renderer);
                diagnostics.extend(unfit.iter().cloned());
                let mut stem = id.clone();
                let mut title = resolved.name.clone();
                if let Some(bp) = bp {
                    stem.push_str(&format!("@{bp}"));
                    title.push_str(&format!(" at {bp}"));
                }
                if let Some(state) = state {
                    stem.push_str(&format!("+{}", state_labels[state]));
                    title.push_str(&format!(", {state}"));
                }
                if let Some(locale) = &locale {
                    stem.push_str(&format!(".{locale}"));
                    title.push_str(&format!(", in {locale}"));
                }
                for (collection, mode) in &modes {
                    let label = &labels[&(collection.as_str(), mode.as_str())];
                    stem.push_str(&format!(".{label}"));
                    title.push_str(&format!(", {collection} {mode}"));
                }
                let larger = scale_label(resolved.text_scale);
                if let Some(label) = &larger {
                    stem.push_str(&format!(".{label}"));
                    title.push_str(&format!(", text at {}", percent(resolved.text_scale)));
                }
                let mut list = display_list(&resolved);
                let image = format!("{stem}.png");
                let path = opts.dir.join(&image);
                let png = renderer.render_png(&list, &render_opts)?;
                std::fs::write(&path, png).map_err(io(&path))?;
                let a11y = if opts.a11y {
                    let order = accessibility_tree(&resolved);
                    let issues = check_screen_in(project, &resolved);
                    list.ops.extend(a11y_annotations(&resolved, &order));
                    let a11y_image = format!("{stem}.a11y.png");
                    let path = opts.dir.join(&a11y_image);
                    let png = renderer.render_png(&list, &render_opts)?;
                    std::fs::write(&path, png).map_err(io(&path))?;
                    let notes = format!("{stem}.a11y.md");
                    let path = opts.dir.join(&notes);
                    let mut md = a11y_notes(&title, &image, &a11y_image, &order, &issues);
                    let arrival = states::arrival(project, &resolved);
                    if let Some(arrival) = &arrival {
                        let line = arrival.to_string().replace('\n', " ");
                        md.push_str(&format!("\n## When the state appears\n\n{line}\n"));
                    }
                    if larger.is_some() {
                        md.push_str(&text_fit_notes(resolved.text_scale, &unfit));
                    }
                    std::fs::write(&path, md).map_err(io(&path))?;
                    Some(ExportedA11y {
                        image: a11y_image,
                        notes,
                        arrival,
                        reading_order: order,
                        issues,
                    })
                } else {
                    None
                };
                images.push(ExportedImage {
                    screen: id.clone(),
                    name: resolved.name.clone(),
                    breakpoint: bp.clone(),
                    state: resolved.state.clone(),
                    modes: if opts.all_modes || !chosen.is_empty() {
                        resolved.modes.clone()
                    } else {
                        Modes::new()
                    },
                    locale: resolved.locale.clone(),
                    text_scale: scales_asked.then_some(resolved.text_scale),
                    width: resolved.width,
                    height: resolved.height,
                    image,
                    a11y,
                    diagnostics,
                });
            }
        }
    }
    let report = ExportReport {
        dir: opts.dir.clone(),
        scale: opts.scale,
        images,
    };
    let path = opts.dir.join(INDEX_FILE);
    let json = serde_json::to_string_pretty(&report).expect("the report serializes");
    std::fs::write(&path, json + "\n").map_err(io(&path))?;
    Ok(report)
}

/// The states a screen has a look of its own for.
fn own_states(screen: &Screen) -> impl Iterator<Item = &str> {
    let states = screen.states.iter();
    let states = states.filter(|(_, s)| s.screen.is_none() && s.is_designed());
    states.map(|(name, _)| name.as_str())
}

/// `200%` for 2.
fn percent(scale: f64) -> String {
    format!("{}%", (scale * 100.0).round())
}

/// What text at this scale is called in file names, such as `text-200`. `None`
/// for the size it is designed at.
pub fn scale_label(scale: f64) -> Option<String> {
    (scale != 1.0).then(|| format!("text-{}", (scale * 100.0).round()))
}

/// A name without the characters a file name can't have or gives a meaning.
pub fn safe(name: &str) -> String {
    name.replace(|c: char| c.is_control() || r#"./\:*?"<>|"#.contains(c), "-")
}

/// What each state is called in file names, after a `+`. No two are the same,
/// even where file names ignore case.
fn state_labels<'a>(names: impl Iterator<Item = &'a &'a str>) -> HashMap<&'a str, String> {
    let mut taken = BTreeSet::new();
    let mut labels = HashMap::new();
    for name in names {
        let mut label = safe(name);
        let mut n = 2;
        while !taken.insert(label.to_lowercase()) {
            label = format!("{}-{n}", safe(name));
            n += 1;
        }
        labels.insert(*name, label);
    }
    labels
}

/// What each mode, by collection, is called in file names: the mode's name, or
/// `<collection>-<mode>` when that alone could be mistaken for a mode of
/// another collection or for one of the names in `others` (languages and text
/// scales), or for the accessibility copy. No two are the same, even where file
/// names ignore case, and none holds a `.` or a character a file name can't have.
fn mode_labels<'a>(system: &'a ModeSystem, others: &[&str]) -> HashMap<(&'a str, &'a str), String> {
    let all: Vec<(&str, &str)> = system
        .variations()
        .into_iter()
        .map(|(c, mode)| (c.name.as_str(), mode))
        .collect();
    let mut uses: HashMap<String, usize> = HashMap::from([("a11y".into(), 1)]);
    uses.extend(others.iter().map(|l| (l.to_lowercase(), 1)));
    for (_, mode) in &all {
        *uses.entry(safe(mode).to_lowercase()).or_default() += 1;
    }
    // Plain names are kept for the modes that can have them.
    let mut taken: BTreeSet<String> = uses.keys().cloned().collect();
    let mut labels = HashMap::new();
    for (collection, mode) in all {
        let mut label = safe(mode);
        if uses[&label.to_lowercase()] > 1 {
            let full = format!("{}-{label}", safe(collection));
            label = full.clone();
            let mut n = 2;
            while !taken.insert(label.to_lowercase()) {
                label = format!("{full}-{n}");
                n += 1;
            }
        }
        labels.insert((collection, mode), label);
    }
    labels
}

/// Markdown for a reviewer: the annotated image, then what a screen reader
/// announces at each badge number, then the accessibility issues.
pub fn a11y_notes(
    title: &str,
    image: &str,
    a11y_image: &str,
    order: &[A11yEntry],
    issues: &[Diagnostic],
) -> String {
    let cell = |s: &str| s.replace('|', "\\|").replace('\n', " ");
    let mut md = format!("# {title}: accessibility review\n\n");
    md.push_str(&format!(
        "![{} with each element a screen reader announces outlined and numbered in reading order]({a11y_image})\n\n",
        cell(title)
    ));
    md.push_str(&format!("Without annotations: [{image}]({image})\n\n"));
    md.push_str("## Reading order\n\n");
    if order.is_empty() {
        md.push_str("A screen reader announces nothing on this screen.\n\n");
    } else {
        // On a screen shown in a chosen language, the language of each name.
        let langs = order.iter().any(|e| e.lang.is_some());
        let (title, line) = if langs {
            (" Language |", " --- |")
        } else {
            ("", "")
        };
        md.push_str(&format!(
            "| # | Role | Name |{title} Hint | Layer |\n| --- | --- | --- |{line} --- | --- |\n"
        ));
        for (i, e) in order.iter().enumerate() {
            let role = serde_json::to_value(e.role)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_default();
            let role = match e.level {
                Some(level) => format!("{role} (level {level})"),
                None => role,
            };
            let states: String = e.states.iter().map(|s| format!(", {s}")).collect();
            let role = format!("{role}{states}");
            let name = if e.name.is_empty() {
                "(no name)".to_owned()
            } else {
                cell(&e.name)
            };
            let lang = match &e.lang {
                Some(lang) => format!(" {lang} |"),
                None if langs => " |".into(),
                None => String::new(),
            };
            md.push_str(&format!(
                "| {} | {role} | {name} |{lang} {} | `{}` |\n",
                i + 1,
                cell(e.hint.as_deref().unwrap_or("")),
                e.node
            ));
        }
        md.push('\n');
    }
    md.push_str("## Issues\n\n");
    if issues.is_empty() {
        md.push_str("No accessibility issues found.\n");
    } else {
        for d in issues {
            md.push_str(&format!("- {}\n", cell(&d.to_string())));
        }
    }
    md
}

/// The section of the notes on text at another size: what no longer fits.
fn text_fit_notes(scale: f64, unfit: &[Diagnostic]) -> String {
    let mut md = format!("\n## Text that does not fit at {}\n\n", percent(scale));
    if unfit.is_empty() {
        md.push_str("All text fits.\n");
    }
    for d in unfit {
        md.push_str(&format!("- {}\n", d.to_string().replace('\n', " ")));
    }
    md
}
