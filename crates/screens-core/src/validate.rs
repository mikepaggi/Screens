//! Whole-project validation: file structure, design-system rules, code links
//! and accessibility. This is the gate every write from the app, CLI or an
//! agent goes through.

use crate::a11y;
use crate::breakpoints;
use crate::component_states;
use crate::diagnostic::Diagnostic;
use crate::edit::{self, EditError};
use crate::fixed_layout;
use crate::measured::Measured;
use crate::model::*;
use crate::modes;
use crate::motion::{self, MotionFormat};
use crate::path::PathData;
use crate::project::Project;
use crate::resolve::{
    EstimateMeasurer, Rect, ResolvedNode, ResolvedScreen, ResolvedText, TextMeasurer, View,
    resolve_view,
};
use crate::slots;
use crate::spans;
use crate::states;
use std::collections::{BTreeSet, HashSet};
use std::path::Path;

/// Validates with estimated text metrics. Pass a renderer's measurer to
/// [`validate_project_with`] for exact layout, and to check that text fits.
pub fn validate_project(project: &Project) -> Vec<Diagnostic> {
    validate_project_with(project, &EstimateMeasurer)
}

pub fn validate_project_with(project: &Project, measurer: &dyn TextMeasurer) -> Vec<Diagnostic> {
    let measurer = &Measured::new(measurer);
    check_project(project, measurer, |id| {
        check_screen_and_languages(project, id, measurer)
    })
}

/// [`validate_project_with`] without the languages the project is translated
/// into. Those only add warnings, so this finds every error, sooner.
pub fn validate_project_in_source(
    project: &Project,
    measurer: &dyn TextMeasurer,
) -> Vec<Diagnostic> {
    let measurer = &Measured::new(measurer);
    check_project(project, measurer, |id| check_screen(project, id, measurer))
}

fn check_project(
    project: &Project,
    measurer: &dyn TextMeasurer,
    check: impl Fn(&str) -> Vec<Diagnostic>,
) -> Vec<Diagnostic> {
    let mut diags = project.load_diagnostics.clone();
    diags.extend(validate_manifest(project));
    diags.extend(validate_sections(project));
    diags.extend(project.strings.check());
    // Everything that uses the library would be an error of its own.
    if project.library_missing() {
        return diags;
    }
    diags.extend(modes::check(project));
    diags.extend(check_scopes(project));
    for id in project.components.keys() {
        diags.extend(validate_component(project, id));
    }
    diags.extend(component_states::check_looks(project, measurer));
    for id in project.screens.keys() {
        diags.extend(check(id));
    }
    diags
}

/// Checks `screens.json` fields that its schema can't, such as colors.
pub fn validate_manifest(project: &Project) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let canvas = &project.manifest.canvas;
    for (field, value) in [
        ("background", &canvas.background),
        ("backgroundDark", &canvas.background_dark),
    ] {
        if let Some(bg) = value
            && crate::color::Color::parse(bg).is_none()
        {
            diags.push(
                Diagnostic::error(
                    "bad-value",
                    format!("canvas.{field} `{bg}` is not a CSS color"),
                )
                .in_file(crate::project::MANIFEST_FILE),
            );
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    for id in &project.manifest.screens {
        let message = if !project.screens.contains_key(id) {
            format!("`screens` lists `{id}`, which is not a screen")
        } else if !project.is_production(id) {
            format!(
                "`screens` lists `{id}`, which is an exploration, so it has no place in the order"
            )
        } else if !seen.insert(id) {
            format!("`screens` lists `{id}` twice")
        } else {
            continue;
        };
        diags.push(
            Diagnostic::warning("screen-order", message).in_file(crate::project::MANIFEST_FILE),
        );
    }
    diags
}

/// Checks the files in `sections/`. What two people did can leave a screen in
/// two sections, or a note after one that is gone, so those are warnings.
pub fn validate_sections(project: &Project) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for (id, loaded) in &project.sections {
        let section = &loaded.doc;
        if section.columns == Some(0) {
            let message = "`columns` must be at least 1";
            diags.push(Diagnostic::error("bad-value", message).in_file(&loaded.path));
        }
        for screen in &section.screens {
            let message = if !project.screens.contains_key(screen) {
                format!("`screens` lists `{screen}`, which is not a screen")
            } else if let Some(first) = project.section_of(screen).filter(|s| s.doc.id != *id) {
                format!(
                    "`{screen}` is also in the section `{}`, which keeps it",
                    first.doc.id
                )
            } else {
                continue;
            };
            diags.push(Diagnostic::warning("section-screen", message).in_file(&loaded.path));
        }
        for (note, SectionNote { after, .. }) in &section.notes {
            if let Some(after) = after
                && !section.screens.contains(after)
            {
                let message = format!(
                    "note `{note}` is after `{after}`, which is not in this section, so it comes first"
                );
                diags.push(Diagnostic::warning("section-note", message).in_file(&loaded.path));
            }
        }
    }
    diags
}

/// Scope names no field uses: a typo there hides a token from every picker.
fn check_scopes(project: &Project) -> Vec<Diagnostic> {
    let root = modes::tidy(&project.root);
    let known: Vec<&str> = crate::tokens::SCOPES.iter().map(|s| s.name).collect();
    project
        .tokens
        .tokens
        .values()
        .flat_map(|t| t.scopes.iter().flatten().map(move |s| (t, s)))
        .filter(|(_, s)| !known.contains(&s.as_str()))
        .map(|(t, s)| {
            Diagnostic::warning(
                "token-scope",
                format!(
                    "token `{}` has the unknown scope `{s}`; scopes are {}",
                    t.path,
                    known.join(", ")
                ),
            )
            .in_file(crate::project::rel(&root, &t.file))
        })
        .collect()
}

pub fn validate_screen(project: &Project, screen_id: &str) -> Vec<Diagnostic> {
    validate_screen_with(project, screen_id, &EstimateMeasurer)
}

pub fn validate_screen_with(
    project: &Project,
    screen_id: &str,
    measurer: &dyn TextMeasurer,
) -> Vec<Diagnostic> {
    check_screen_and_languages(project, screen_id, &Measured::new(measurer))
}

fn check_screen_and_languages(
    project: &Project,
    screen_id: &str,
    measurer: &Measured,
) -> Vec<Diagnostic> {
    let mut diags = check_screen(project, screen_id, measurer);
    let translated = check_languages(project, screen_id, &diags, measurer);
    let enlarged = check_large_text(project, screen_id, &diags, measurer);
    diags.extend(translated);
    diags.extend(enlarged);
    diags
}

/// The text size WCAG 1.4.4 asks designs to work at.
const LARGE_TEXT: f64 = 2.0;

/// Text that is cut off, or larger than its box, once someone has set their
/// device to show text at 200%: in every layout, in the source language and the
/// modes the screen is set to. Only what isn't wrong at the designed size, and
/// once for each layer. A page that gets longer than the screen is expected, as
/// it scrolls, and a word that is split can still be read.
fn check_large_text(
    project: &Project,
    screen_id: &str,
    as_designed: &[Diagnostic],
    measurer: &dyn TextMeasurer,
) -> Vec<Diagnostic> {
    let Some(loaded) = project.screen(screen_id) else {
        return Vec::new();
    };
    let widths = breakpoints::system_breakpoints(project).0;
    let mut out: Vec<Diagnostic> = Vec::new();
    for (breakpoint, state) in drawn_layouts(&loaded.doc, &widths) {
        let view = View {
            breakpoint,
            state,
            text_scale: LARGE_TEXT,
            ..View::default()
        };
        let Ok((resolved, _)) = resolve_view(project, screen_id, &view, measurer) else {
            continue;
        };
        for mut d in check_text_fit(&resolved, measurer) {
            let is_cut = |code: &str| ["text-clipped", "text-overflow"].contains(&code);
            let known = |s: &Diagnostic| {
                s.node == d.node
                    && (s.breakpoint.is_none() || s.breakpoint.as_deref() == breakpoint)
                    && (s.state.is_none() || s.state.as_deref() == state)
            };
            if !is_cut(&d.code)
                || out.iter().any(known)
                || as_designed.iter().any(|s| is_cut(&s.code) && known(s))
            {
                continue;
            }
            d.code = "a11y-text-scale".into();
            d.message = format!(
                "with text at 200%, {}. Let the text wrap, and the height follow it with `hug` and padding",
                d.message
            );
            d.breakpoint = breakpoint.map(str::to_owned);
            d.state = state.map(str::to_owned);
            out.push(d);
        }
    }
    out
}

/// [`validate_screen_with`] without the languages the project is translated
/// into. Those only add warnings, so this finds every error, sooner.
pub fn validate_screen_in_source(
    project: &Project,
    screen_id: &str,
    measurer: &dyn TextMeasurer,
) -> Vec<Diagnostic> {
    check_screen(project, screen_id, &Measured::new(measurer))
}

/// One screen in the source language, in every layout.
fn check_screen(project: &Project, screen_id: &str, measurer: &Measured) -> Vec<Diagnostic> {
    let Some(loaded) = project.screen(screen_id) else {
        return vec![Diagnostic::error(
            "unknown-screen",
            format!("screen `{screen_id}` does not exist"),
        )];
    };
    let file = loaded.path.as_str();
    let screen = &loaded.doc;
    let mut diags = Vec::new();
    if screen.width <= 0.0 || screen.height <= 0.0 {
        diags.push(
            Diagnostic::error("bad-size", "screen width and height must be positive").in_file(file),
        );
    }
    if loaded.area() == Area::Production {
        if screen.explores.is_some() || screen.explores_version.is_some() {
            let message = "only a screen in `explorations/` can have `explores`";
            diags.push(Diagnostic::error("explores", message).in_file(file));
        }
    } else if let Some(explored) = &screen.explores
        && !project.is_production(explored)
    {
        let message = format!("`explores` names `{explored}`, which is not a production screen");
        diags.push(Diagnostic::warning("explores", message).in_file(file));
    }
    if let Some(src) = screen.code.as_ref().and_then(|c| c.source.as_deref()) {
        check_code_source(project, src, file, None, &mut diags);
    }
    let mut ids = HashSet::new();
    for n in &screen.children {
        check_top(project, n, false, file, &mut ids, &mut diags);
    }
    for modes in screen.modes.iter().map(|(c, m)| (c, Some(m), None)).chain(
        screen.breakpoints.iter().flat_map(|(name, bp)| {
            let modes = bp.modes.iter();
            modes.map(move |(c, m)| (c, m.as_ref(), Some(name)))
        }),
    ) {
        let (collection, Some(mode), breakpoint) = modes else {
            continue;
        };
        if let Some((code, message)) = project.modes.problem(collection, mode) {
            let mut d = Diagnostic::error(code, message).in_file(file);
            d.breakpoint = breakpoint.cloned();
            diags.push(d);
        }
    }
    // A comment on a layer that has since been deleted still shows, but
    // pinned to the screen.
    for c in &screen.comments {
        if let Some(node) = &c.node
            && !ids.contains(node.as_str())
        {
            diags.push(
                Diagnostic::warning(
                    "comment-node",
                    format!("comment `{}` is on `{node}`, which no longer exists", c.id),
                )
                .in_file(file),
            );
        }
    }
    diags.extend(check_layout(project, screen_id, None, None, measurer).unwrap_or_default());
    diags.extend(fixed_layout::check(project, screen_id, measurer));
    diags.extend(breakpoints::check_screen(project, screen, file));

    // Each breakpoint is a layout of its own: check it the same way, and
    // report only what the base design does not already show.
    // A screen too short for its content is reported once, where it is narrowest.
    let base: Vec<Diagnostic> = diags.clone();
    let widths = breakpoints::system_breakpoints(project).0;
    for name in breakpoint_names(screen, &widths) {
        let Some(checked) = check_layout(project, screen_id, Some(name), None, measurer) else {
            continue; // not in the design system; reported above
        };
        let mut found = Vec::new();
        if let Ok((at, _)) = breakpoints::screen_at(project, screen_id, Some(name)) {
            let mut ids = HashSet::new();
            for n in &at.screen.children {
                check_top(project, n, false, file, &mut ids, &mut found);
            }
        }
        found.extend(checked);
        for mut d in found {
            let once = d.code == SCREEN_OVERFLOW;
            let before = if once { &diags } else { &base };
            if before
                .iter()
                .any(|b| same_problem(b, &d) && (b.modes == d.modes || once && b.modes.is_empty()))
            {
                continue;
            }
            d.breakpoint.get_or_insert_with(|| name.clone());
            diags.push(d);
        }
    }
    check_states(project, screen_id, &widths, &mut diags, measurer);
    dedupe(diags)
}

/// Checks each designed state at the base design and every breakpoint, like
/// the layouts they are, and adds what the normal design does not already show
/// there.
fn check_states(
    project: &Project,
    screen_id: &str,
    widths: &[breakpoints::Breakpoint],
    diags: &mut Vec<Diagnostic>,
    measurer: &dyn TextMeasurer,
) {
    let loaded = &project.screens[screen_id];
    let normal = diags.clone();
    diags.extend(states::check_screen(project, loaded));
    let wider = breakpoint_names(&loaded.doc, widths).into_iter();
    let layouts: Vec<Option<&String>> = std::iter::once(None).chain(wider.map(Some)).collect();
    for name in loaded.doc.states.keys() {
        let mut here: Vec<Diagnostic> = Vec::new();
        for &at in &layouts {
            let bp = at.map(String::as_str);
            let Some(mut found) = check_layout(project, screen_id, bp, Some(name), measurer) else {
                continue; // not designed on this screen, or an unknown breakpoint
            };
            if let Ok((drawn, _)) = breakpoints::screen_in_state(project, screen_id, bp, Some(name))
            {
                let mut ids = HashSet::new();
                for n in &drawn.screen.children {
                    check_top(project, n, false, &loaded.path, &mut ids, &mut found);
                }
            }
            for mut d in found {
                d.state = Some(name.clone());
                let once = d.code == SCREEN_OVERFLOW;
                let covers = |b: &&Diagnostic| {
                    (once || b.breakpoint.is_none() || b.breakpoint.as_ref() == at)
                        && same_problem(b, &d)
                        && (b.modes.is_empty() || b.modes == d.modes)
                };
                let no_layer = d.code == STATE_FOCUS
                    && diags.iter().any(|b| b.code == d.code && b.state == d.state);
                if no_layer || normal.iter().chain(&here).any(|b| covers(&b)) {
                    continue;
                }
                d.breakpoint = d.breakpoint.or_else(|| at.cloned());
                here.push(d);
            }
        }
        diags.extend(here);
    }
    diags.extend(states::check_lost_focus(project, loaded, &layouts));
}

/// What is wrong with an exploration as the production screen that
/// [`edit::promote`] would make it, and that screen's id. It is ready when
/// there are no errors. Nothing is written, and problems are reported in the
/// exploration's file, which is where to fix them.
pub fn check_promotion(
    project: &Project,
    id: &str,
    as_new: bool,
    measurer: &dyn TextMeasurer,
) -> Result<(String, Vec<Diagnostic>), EditError> {
    let mut draft = project.detached();
    let target = edit::promote(&mut draft, id, as_new)?;
    let mut diags = validate_screen_with(&draft, &target, measurer);
    let from = &project.screens[id].path;
    let to = &draft.screens[&target].path;
    for d in &mut diags {
        if d.file.as_ref() == Some(to) {
            d.file = Some(from.clone());
        }
    }
    Ok((target, diags))
}

/// The breakpoints a screen changes at, narrowest first.
fn breakpoint_names<'a>(screen: &'a Screen, widths: &[breakpoints::Breakpoint]) -> Vec<&'a String> {
    let mut names: Vec<&String> = screen.breakpoints.keys().collect();
    names.sort_by_key(|name| widths.iter().position(|b| b.name == **name));
    names
}

/// Every layout a screen is drawn in, as breakpoint and state: the normal design
/// at each width, then each state it has a design for.
fn drawn_layouts<'a>(
    screen: &'a Screen,
    widths: &[breakpoints::Breakpoint],
) -> Vec<(Option<&'a str>, Option<&'a str>)> {
    let names = breakpoint_names(screen, widths);
    let states = screen.states.iter();
    let states = states.filter(|(_, s)| s.screen.is_none() && s.is_designed());
    std::iter::once(None)
        .chain(states.map(|(name, _)| Some(name.as_str())))
        .flat_map(|state| {
            let wider = names.iter().map(|n| Some(n.as_str()));
            std::iter::once(None)
                .chain(wider)
                .map(move |breakpoint| (breakpoint, state))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Text that does not fit in the languages the project is translated into, in
/// every layout, in the modes the screen is set to. Only what the source
/// language does not already show, and what a language shares with a wider one
/// it falls back to (`de-AT` with `de`) is reported for that one. `in_source` is
/// what the source language shows, in every mode.
fn check_languages(
    project: &Project,
    screen_id: &str,
    in_source: &[Diagnostic],
    measurer: &dyn TextMeasurer,
) -> Vec<Diagnostic> {
    let locales = project.strings.locales();
    let Some(loaded) = project.screen(screen_id) else {
        return Vec::new();
    };
    if !locales.iter().any(|l| !l.source) {
        return Vec::new();
    }
    let widths = breakpoints::system_breakpoints(project).0;
    let layouts = drawn_layouts(&loaded.doc, &widths);
    let fit = |locale: Option<&str>| -> Vec<Diagnostic> {
        let mut out = Vec::new();
        for &(breakpoint, state) in &layouts {
            let view = View {
                breakpoint,
                state,
                locale,
                ..View::default()
            };
            let resolved = resolve_view(project, screen_id, &view, measurer);
            // A breakpoint the design system lacks is reported for the source.
            let Ok((resolved, _)) = resolved else {
                continue;
            };
            for mut d in check_text_fit(&resolved, measurer) {
                d.breakpoint = breakpoint.map(str::to_owned);
                d.state = state.map(str::to_owned);
                out.push(d);
            }
        }
        out
    };
    // Whether `d` is no news after `seen`, problems in the order of `layouts`.
    let known = |seen: &[Diagnostic], d: &Diagnostic| {
        let place = |d: &Diagnostic| {
            let at = (d.breakpoint.as_deref(), None);
            layouts.iter().position(|l| *l == at)
        };
        seen.iter().any(|s| {
            let covers = s.breakpoint.is_none()
                || s.breakpoint == d.breakpoint
                || d.code == SCREEN_OVERFLOW && place(s) < place(d);
            let covers = covers && (s.state.is_none() || s.state == d.state);
            covers && same_problem(s, d)
        })
    };

    // One in some modes only may not be there in the modes the screen is set to.
    // To tell, the source is laid out again, only when that can matter.
    let (always, sometimes): (Vec<_>, Vec<_>) = in_source
        .iter()
        .filter(|d| d.code == SCREEN_OVERFLOW || TEXT_FIT.contains(&d.code.as_str()))
        .cloned()
        .partition(|d| d.modes.is_empty());
    let mut source: Option<Vec<Diagnostic>> = None;
    let mut others: Vec<(&str, Vec<Diagnostic>)> = Vec::new();
    let mut out = Vec::new();
    for locale in locales.iter().filter(|l| !l.source) {
        let locale = locale.locale.as_str();
        let found = fit(Some(locale));
        for (i, d) in found.iter().enumerate() {
            let wider = |l: &str| locale.strip_prefix(l).is_some_and(|r| r.starts_with('-'));
            if known(&always, d)
                || known(&found[..i], d)
                || others.iter().any(|(l, seen)| wider(l) && known(seen, d))
            {
                continue;
            }
            if sometimes.iter().any(|s| same_problem(s, d))
                && known(source.get_or_insert_with(|| fit(None)), d)
            {
                continue;
            }
            out.push(d.clone().in_locale(locale));
        }
        others.push((locale, found));
    }
    out
}

/// Checks one layout as it is drawn: in the modes it is set to, and then once
/// in every other mode of each collection, one collection at a time. Every
/// combination would be a product of all the modes; this is their sum.
/// `None` when the design system does not have the breakpoint, or the state has
/// no design on this screen.
fn check_layout(
    project: &Project,
    screen_id: &str,
    breakpoint: Option<&str>,
    state: Option<&str>,
    measurer: &dyn TextMeasurer,
) -> Option<Vec<Diagnostic>> {
    let check = |preview: &Modes| {
        let view = View {
            breakpoint,
            state,
            modes: preview.clone(),
            ..View::default()
        };
        let (resolved, mut found) = resolve_view(project, screen_id, &view, measurer).ok()?;
        found.extend(a11y::check_screen_in(project, &resolved));
        found.extend(check_fonts(project, &resolved, measurer));
        found.extend(check_images(project, &resolved, measurer));
        found.extend(check_text_fit(&resolved, measurer));
        Some((resolved, found))
    };
    let (screen, mut found) = check(&Modes::new())?;
    // Focus can't go to a layer that nobody sees.
    let state = state.and_then(|s| project.screen(screen_id)?.doc.states.get(s));
    if let Some(focus) = state.and_then(|s| s.focus.as_ref())
        && !screen.walk().iter().any(|(n, _)| n.id == *focus)
    {
        let message = format!("`focus` goes to `{focus}`, which is hidden in this state");
        found.push(Diagnostic::warning(STATE_FOCUS, message).in_file(&screen.file));
    }
    if project.modes.collections.is_empty() {
        return Some(found);
    }
    let mut others: Vec<(&modes::Collection, &str, Vec<Diagnostic>)> = Vec::new();
    for (c, mode) in project.modes.variations() {
        if screen.modes.get(&c.name).is_some_and(|m| m != mode) {
            let preview = Modes::from([(c.name.clone(), mode.to_owned())]);
            others.push((c, mode, check(&preview)?.1));
        }
    }
    let as_set = found.clone();
    for d in &mut found {
        for c in project.modes.settable() {
            let mut rest = others.iter().filter(|(o, ..)| o.name == c.name).peekable();
            if rest.peek().is_some()
                && rest.all(|(.., found)| !found.iter().any(|o| same_problem(o, d)))
            {
                d.modes
                    .insert(c.name.clone(), screen.modes[&c.name].clone());
            }
        }
        name_own_modes(project, &screen, d);
    }
    let exploring = project
        .screen(screen_id)
        .is_some_and(|s| s.area() == Area::Exploration);
    for (c, mode, variation) in others {
        // A screen that sets a mode is never shown in another one.
        if screen.own_modes.contains_key(&c.name) {
            continue;
        }
        for d in variation {
            if !as_set.iter().any(|b| same_problem(b, &d)) {
                let mut d = d.in_mode(&c.name, mode);
                // A raw color is the same in every mode, so almost any would
                // fail in one the idea is not about yet.
                if exploring && d.code.starts_with("a11y-") {
                    d.severity = Severity::Warning;
                }
                name_own_modes(project, &screen, &mut d);
                found.push(d);
            }
        }
    }
    Some(found)
}

/// CSS names for whatever font of a kind a computer has. Using one is asking
/// for text to differ from one computer to another.
const GENERIC_FONTS: [&str; 10] = [
    "serif",
    "sans-serif",
    "monospace",
    "cursive",
    "fantasy",
    "system-ui",
    "ui-serif",
    "ui-sans-serif",
    "ui-monospace",
    "ui-rounded",
];

/// Warns once for each font a screen uses that can't be found: its text is
/// measured and drawn in another one, so the layout differs from what people
/// who have the font see.
fn check_fonts(
    project: &Project,
    screen: &ResolvedScreen,
    measurer: &dyn TextMeasurer,
) -> Vec<Diagnostic> {
    let file = project.screen(&screen.id).map(|s| s.path.as_str());
    let families: BTreeSet<&str> = screen
        .walk()
        .into_iter()
        .filter_map(|(n, _)| n.text.as_ref())
        .flat_map(|t| {
            let spans = t.spans.iter().map(|s| s.font_family.as_str());
            spans.chain([t.font_family.as_str()])
        })
        .collect();
    families
        .into_iter()
        .filter(|f| !GENERIC_FONTS.contains(f) && !measurer.has_font(f))
        .map(|f| {
            Diagnostic::warning("font-missing", font_missing(f)).in_file(file.unwrap_or_default())
        })
        .collect()
}

fn font_missing(family: &str) -> String {
    format!(
        "the font `{family}` is not in the project's `assets/` folder or installed on this computer, so its text is shown in another font"
    )
}

/// Warns about image files that are not there or can't be shown as they should
/// be. Only a warning: a design can name an image before someone adds it.
fn check_images(
    project: &Project,
    screen: &ResolvedScreen,
    measurer: &dyn TextMeasurer,
) -> Vec<Diagnostic> {
    let file = project.screen(&screen.id).map(|s| s.path.as_str());
    screen
        .walk()
        .into_iter()
        .filter_map(|(n, _)| Some((&n.id, n.src.as_deref().filter(|s| !s.is_empty())?)))
        .flat_map(|(id, src)| {
            let problems = image_problems(&project.root.join(src), src, measurer);
            problems.into_iter().map(move |(code, message)| {
                let problem = Diagnostic::warning(code, message);
                problem.in_file(file.unwrap_or_default()).at_node(id)
            })
        })
        .collect()
}

fn image_problems(
    path: &Path,
    src: &str,
    measurer: &dyn TextMeasurer,
) -> Vec<(&'static str, String)> {
    if !path.is_file() {
        let message = format!("there is no image `{src}` in the project");
        return vec![("image-missing", message)];
    }
    if let Some(kind) = motion::unsupported(src) {
        let message = format!(
            "`{src}` is a {kind} file, which Screens can't show yet; use a Lottie or GIF file"
        );
        return vec![("image-unsupported", message)];
    }
    if MotionFormat::of(src) != Some(MotionFormat::Lottie) {
        return Vec::new();
    }
    match motion::read_lottie(path) {
        Ok(doc) => motion::needed_fonts(&doc)
            .filter_map(|(_, font)| font["fFamily"].as_str())
            .filter(|f| !GENERIC_FONTS.contains(f) && !measurer.has_font(f))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(|f| ("font-missing", format!("in `{src}`, {}", font_missing(f))))
            .collect(),
        Err(why) => vec![("image-unreadable", format!("can't show `{src}`: {why}"))],
    }
}

/// Text that does not fit, by code. The numbers in their messages differ
/// between layouts, so the code and layer alone say it is the same problem.
const TEXT_FIT: [&str; 3] = ["text-clipped", "text-overflow", "text-broken-word"];

/// Text past the bottom of the screen, reported once for the whole screen: a
/// long page drawn in full is one thing to fix, however much text it has.
const SCREEN_OVERFLOW: &str = "screen-overflow";

/// Focus that a state moves to a layer that is not there or not shown.
pub const STATE_FOCUS: &str = "state-focus";

/// How far text may stick out before it counts, in points. Sizes are rounded
/// to whole points in places, and edges of letters are soft.
const FIT_SLACK: f64 = 1.0;

/// Warns about text that is cut off, larger than its box, or split inside a
/// word. One cause gives one warning, the one closest to the fix: a box too
/// narrow for a word can make the text too tall, and text too large for its
/// box can reach past a frame that clips it. All text past the bottom of the
/// screen is one cause: the screen is shorter than what is on it.
///
/// This is one layout, in the language and modes it was resolved in.
/// [`validate_screen_with`] checks every layout and language.
pub fn check_text_fit(screen: &ResolvedScreen, measurer: &dyn TextMeasurer) -> Vec<Diagnostic> {
    fn go<'a>(
        n: &'a ResolvedNode,
        screen: &ResolvedScreen,
        clips: &mut Vec<Clip<'a>>,
        below: &mut Below<'a>,
        measurer: &dyn TextMeasurer,
        out: &mut Vec<Diagnostic>,
    ) {
        if n.opacity <= 0.0 {
            return;
        }
        if let Some(text) = &n.text {
            let found = text_fit(n, text, clips, below, measurer);
            out.extend(found.into_iter().map(|d| d.at_node(&n.id)));
        }
        if n.clip {
            // A frame that fills the screen and ends with it stands for the page.
            let page = n.rect.covers_screen(screen.width, screen.height)
                && n.rect.y + n.rect.h <= screen.height + FIT_SLACK;
            clips.push(Clip::new(n.rect, Some(&n.id), page));
        }
        for c in &n.children {
            go(c, screen, clips, below, measurer, out);
        }
        if n.clip {
            clips.pop();
        }
    }
    let bounds = Rect {
        x: 0.0,
        y: 0.0,
        w: screen.width,
        h: screen.height,
    };
    let mut out = Vec::new();
    let mut clips = vec![Clip::new(bounds, None, true)];
    let mut below = Below {
        edge: screen.height,
        ..Below::default()
    };
    for n in &screen.children {
        go(n, screen, &mut clips, &mut below, measurer, &mut out);
    }
    out.extend(below.diagnostic());
    out.into_iter().map(|d| d.in_file(&screen.file)).collect()
}

/// [`check_text_fit`] for a screen shown with larger or smaller text than
/// designed. At its designed size there is nothing to add: validation has that.
pub fn check_scaled_text(screen: &ResolvedScreen, measurer: &dyn TextMeasurer) -> Vec<Diagnostic> {
    if screen.text_scale == 1.0 {
        return Vec::new();
    }
    let mut found = check_text_fit(screen, measurer);
    for d in &mut found {
        d.breakpoint = screen.breakpoint.clone();
    }
    found
}

/// Something that clips the layers in it: a frame, or the screen (no id).
struct Clip<'a> {
    /// Without a bottom for the page, as [`Below`] has what is past it.
    rect: Rect,
    id: Option<&'a str>,
    page: bool,
}

impl<'a> Clip<'a> {
    fn new(mut rect: Rect, id: Option<&'a str>, page: bool) -> Self {
        if page {
            rect.h = f64::INFINITY;
        }
        Clip { rect, id, page }
    }
}

/// The text past the bottom of the screen.
#[derive(Default)]
struct Below<'a> {
    /// The screen's height.
    edge: f64,
    /// The top of each text and its layer.
    texts: Vec<(f64, &'a str)>,
    /// Where the lowest one ends.
    end: f64,
    /// The frames as tall as the screen that these texts are in.
    frames: BTreeSet<&'a str>,
}

impl<'a> Below<'a> {
    fn is_past(&self, r: &Rect) -> bool {
        r.y + r.h > self.edge + FIT_SLACK
    }

    /// Notes a text if some of `part`, what its layer shows of it, is past the
    /// edge and no smaller frame hides that. Its last line ends at `end`.
    fn note(&mut self, id: &'a str, part: Rect, end: f64, clips: &[Clip<'a>]) {
        let shown = clips.iter().try_fold(part, |r, c| r.intersect(&c.rect));
        let Some(shown) = shown.filter(|r| self.is_past(r)) else {
            return;
        };
        self.texts.push((shown.y, id));
        let hidden_at = clips.iter().map(|c| c.rect.y + c.rect.h);
        self.end = self.end.max(hidden_at.fold(end, f64::min));
        self.frames
            .extend(clips.iter().filter(|c| c.page).filter_map(|c| c.id));
    }

    fn diagnostic(mut self) -> Option<Diagnostic> {
        self.texts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (_, first) = *self.texts.first()?;
        let quoted = |ids: &[&str]| {
            let ids: Vec<String> = ids.iter().map(|id| format!("`{id}`")).collect();
            ids.join(", ")
        };
        let count = match self.texts.len() {
            1 => "1 text is".to_owned(),
            n => format!("{n} texts are"),
        };
        let cut = self.texts.iter().take_while(|(y, _)| *y < self.edge);
        let cut: Vec<&str> = cut.map(|(_, id)| *id).collect();
        let first_is = match cut.as_slice() {
            [] => format!("starting with `{first}`"),
            [some @ .., _] if some.len() >= 3 => {
                format!(
                    "cutting through {} and {} more",
                    quoted(&cut[..3]),
                    cut.len() - 3
                )
            }
            all => format!("cutting through {}", quoted(all)),
        };
        let mut grow = vec!["the screen".to_owned()];
        grow.extend(self.frames.iter().map(|id| format!("`{id}`")));
        Some(
            Diagnostic::warning(
                SCREEN_OVERFLOW,
                format!(
                    "{count} cut off by the bottom of the screen at {}pt, {first_is}; to show all text, make {} at least {}pt tall",
                    points(self.edge),
                    grow.join(" and "),
                    self.end.ceil()
                ),
            )
            .at_node(first),
        )
    }
}

fn text_fit<'a>(
    n: &'a ResolvedNode,
    text: &ResolvedText,
    clips: &[Clip<'a>],
    below: &mut Below<'a>,
    measurer: &dyn TextMeasurer,
) -> Vec<Diagnostic> {
    let rect = n.rect;
    let line = text.largest_size() * text.line_height;
    // Most text is on lines of its own in a box that is in view. That fits,
    // and laying it out again to find out would take time.
    let lines = text.content.split('\n').count() as f64;
    let in_view = clips.iter().all(|c| c.rect.contains_rect(&rect, 0.0));
    if in_view && !below.is_past(&rect) && !text.wrap && lines * line <= rect.h + FIT_SLACK {
        return Vec::new();
    }
    if text.content.trim().is_empty() {
        return Vec::new();
    }
    let clipped = |what: &str, id: &Option<&str>| {
        let by = id.map_or("the screen".to_owned(), |id| format!("`{id}`"));
        let message = format!("{what} is outside {by}, which cuts it off");
        Diagnostic::warning("text-clipped", message)
    };
    // Letters are only looked at one by one when it can matter where they are.
    let out_of_view = clips.iter().rev().find(|c| c.rect.is_apart_from(&rect));
    let near_bottom = below.is_past(&rect) && rect.y < below.edge;
    let near_edge = (!in_view || near_bottom) && out_of_view.is_none();
    let Some(mut fit) = measurer.fit(text, rect.w, near_edge) else {
        return Vec::new();
    };
    let too_wide = text.wrap && fit.width > rect.w + FIT_SLACK;
    let too_tall = |h: f64| h > rect.h + FIT_SLACK;
    let fits = fit.broken.is_none() && !too_wide && !too_tall(fit.height);
    let end = rect.y + fit.height;
    if fits && let Some(clip) = out_of_view {
        return vec![clipped("the text", &clip.id)];
    }
    if fits && in_view && !near_bottom {
        below.note(&n.id, rect, end, clips);
        return Vec::new();
    }
    if !near_edge {
        fit.ink = measurer.fit(text, rect.w, true).and_then(|f| f.ink);
    }
    let Some(ink) = fit.ink else {
        return Vec::new();
    };
    let ink = Rect {
        x: rect.x + ink.x,
        y: rect.y + ink.y,
        ..ink
    };
    // Rounded corners are left out: they rarely reach the letters.
    let clipped_by = |part: &Rect| {
        let mut inner = clips.iter().rev();
        inner.find(|c| !c.rect.contains_rect(part, FIT_SLACK))
    };
    let mut out = Vec::new();
    // Without the lines that broken words add.
    let unbroken = fit.height - fit.broken.as_ref().map_or(0.0, |b| b.breaks as f64 * line);
    if let Some(b) = &fit.broken {
        let mut word: String = b.word.chars().take(40).collect();
        if word.len() < b.word.len() {
            word.push('…');
        }
        out.push(Diagnostic::warning(
            "text-broken-word",
            format!(
                "`{word}` is split across lines, as its box is only {}pt wide",
                points(rect.w)
            ),
        ));
    }
    if too_wide || too_tall(unbroken) {
        let cut = if clipped_by(&ink).is_some() || below.is_past(&ink) {
            ", and part of it is cut off"
        } else {
            ""
        };
        out.push(Diagnostic::warning(
            "text-overflow",
            format!(
                "text takes {}x{}pt but its box is {}x{}pt{cut}",
                points(fit.width),
                points(fit.height),
                points(rect.w),
                points(rect.h)
            ),
        ));
    }
    // Text past its own box is that box's problem, unless it has none.
    let part = if out.is_empty() {
        Some(ink)
    } else {
        ink.intersect(&rect)
    };
    if let Some(clip) = part.as_ref().and_then(clipped_by) {
        let what = match ink.intersect(&clip.rect) {
            Some(_) => "part of the text",
            None => "the text",
        };
        out.push(clipped(what, &clip.id));
    }
    if let Some(part) = part {
        below.note(&n.id, part, end, clips);
    }
    out
}

/// A length for people: at most one decimal.
fn points(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// Adds the modes that the frames around a layer set, when they are not the
/// default: that is where its problem shows up.
fn name_own_modes(project: &Project, screen: &ResolvedScreen, d: &mut Diagnostic) {
    fn find(nodes: &[ResolvedNode], id: &str, modes: &mut Modes) -> bool {
        nodes.iter().any(|n| {
            if n.id != id && !find(&n.children, id, modes) {
                return false;
            }
            for (c, m) in &n.modes {
                modes.entry(c.clone()).or_insert_with(|| m.clone());
            }
            true
        })
    }
    // Other problems have nothing to do with what the tokens are.
    let by_token = [
        "token",
        "a11y-contrast",
        "a11y-target-size",
        "a11y-font-size",
    ];
    if !by_token.contains(&d.code.as_str()) && !TEXT_FIT.contains(&d.code.as_str()) {
        return;
    }
    let Some(node) = &d.node else { return };
    let mut own = Modes::new();
    find(&screen.children, node, &mut own);
    for (collection, mode) in own {
        match project.modes.collection(&collection) {
            Some(c) if c.default != mode && c.modes.contains(&mode) => {
                d.modes.insert(collection, mode);
            }
            _ => {}
        }
    }
}

/// The same problem, whatever breakpoint or mode it was found in.
pub(crate) fn same_problem(a: &Diagnostic, b: &Diagnostic) -> bool {
    // It is about the whole screen; the layer is only the first one past it.
    if a.code == SCREEN_OVERFLOW {
        return b.code == a.code && a.file == b.file;
    }
    a.severity == b.severity
        && a.code == b.code
        && (a.message == b.message || TEXT_FIT.contains(&a.code.as_str()))
        && a.file == b.file
        && a.node == b.node
}

pub fn validate_component(project: &Project, id: &str) -> Vec<Diagnostic> {
    let Some(loaded) = project.components.get(id) else {
        return vec![Diagnostic::error(
            "unknown-component",
            format!("component `{id}` does not exist"),
        )];
    };
    let file = loaded.path.as_str();
    let comp = &loaded.doc;
    let mut diags = Vec::new();
    let mut ids = HashSet::new();
    check_top(project, &comp.root, true, file, &mut ids, &mut diags);
    let slots = slots::check_component(project, comp).into_iter();
    diags.extend(slots.map(|d| d.in_file(file)));

    for (name, def) in &comp.props {
        if def.kind == PropType::Enum && def.options.is_empty() {
            diags.push(
                Diagnostic::error("bad-prop", format!("enum prop `{name}` needs `options`"))
                    .in_file(file),
            );
        }
    }
    let mut found = component_states::check_variants(comp, &comp.variants);
    for (prop, by_value) in &comp.variants {
        for (value, overrides) in by_value {
            for node_id in overrides.keys().filter(|id| !ids.contains(id.as_str())) {
                found.push(Diagnostic::error(
                    "variant",
                    format!("variant `{prop}={value}` patches unknown node `{node_id}`"),
                ));
            }
        }
    }
    found.extend(component_states::check(project, comp, &ids));
    // A library's are for the library to fix.
    if !project.in_library(file) {
        found.extend(component_states::check_visible(comp));
    }
    diags.extend(found.into_iter().map(|d| d.in_file(file)));
    for (framework, binding) in &comp.code {
        if binding.name.trim().is_empty() {
            diags.push(
                Diagnostic::error("code-binding", format!("`code.{framework}.name` is empty"))
                    .in_file(file),
            );
        }
        for prop in binding.props.keys() {
            if !comp.props.contains_key(prop) {
                diags.push(
                    Diagnostic::error(
                        "code-binding",
                        format!("`code.{framework}.props` maps unknown prop `{prop}`"),
                    )
                    .in_file(file),
                );
            }
        }
        for slot in binding.slots.keys() {
            if !comp.slots.contains_key(slot) {
                diags.push(
                    Diagnostic::error(
                        "code-binding",
                        format!("`code.{framework}.slots` maps unknown slot `{slot}`"),
                    )
                    .in_file(file),
                );
            }
        }
        // A library's are in its own source code.
        if let Some(src) = &binding.source
            && !project.in_library(file)
        {
            check_code_source(project, src, file, Some(framework), &mut diags);
        }
    }
    diags
}

fn check_code_source(
    project: &Project,
    src: &str,
    file: &str,
    framework: Option<&str>,
    diags: &mut Vec<Diagnostic>,
) {
    // Without a `codeRoot` the project is not linked to an app checkout, so the
    // paths are documentation only and there is nothing to check them against.
    let Some(code_root) = &project.manifest.code_root else {
        return;
    };
    if !project.root.join(code_root).join(src).is_file() {
        let what = framework.map(|f| format!(" ({f})")).unwrap_or_default();
        diags.push(
            Diagnostic::warning(
                "code-source",
                format!("source file `{src}`{what} not found under codeRoot `{code_root}`"),
            )
            .in_file(file),
        );
    }
}

/// Checks a layer at the top level of a screen, or the root of a component, and
/// what is inside it.
fn check_top<'a>(
    project: &Project,
    node: &'a Node,
    in_layout: bool,
    file: &str,
    ids: &mut HashSet<&'a str>,
    diags: &mut Vec<Diagnostic>,
) {
    if node.slot.is_some() {
        diags.push(slot_outside_instance(node).in_file(file));
    }
    check_node(project, node, in_layout, file, ids, diags);
}

/// `in_layout`: the parent is an auto layout frame (component roots count, since
/// the instance may be placed in one).
fn check_node<'a>(
    project: &Project,
    node: &'a Node,
    in_layout: bool,
    file: &str,
    ids: &mut HashSet<&'a str>,
    diags: &mut Vec<Diagnostic>,
) {
    let err =
        |code: &str, msg: String| Diagnostic::error(code, msg).in_file(file).at_node(&node.id);
    if node.id.is_empty() || node.id.contains(['/', ' ']) {
        diags.push(err(
            "bad-id",
            "ids must be non-empty with no spaces or slashes".into(),
        ));
    }
    if !ids.insert(node.id.as_str()) {
        diags.push(err(
            "duplicate-id",
            format!("id `{}` is used more than once", node.id),
        ));
    }
    match node.kind {
        NodeType::Rect | NodeType::Ellipse | NodeType::Image => {
            if node.width.is_none() || node.height.is_none() {
                diags.push(err(
                    "missing-field",
                    format!("{:?} needs `width` and `height`", node.kind).to_lowercase(),
                ));
            }
        }
        NodeType::Path => match &node.d {
            None => diags.push(err("missing-field", "path needs `d`, SVG path data".into())),
            Some(d) => {
                if let Err(e) = PathData::parse(d) {
                    diags.push(err("bad-value", format!("`d` is not SVG path data: {e}")));
                }
            }
        },
        // Frames without a size hug their children.
        NodeType::Frame => {}
        NodeType::Text => {
            if node.text.is_none() {
                diags.push(err("missing-field", "text needs `text`".into()));
            }
        }
        NodeType::Instance => {
            if node.component.is_none() {
                diags.push(err("missing-field", "instance needs `component`".into()));
            }
        }
    }
    for (field, value) in [("width", &node.width), ("height", &node.height)] {
        match value {
            Some(NumValue::Ref(v)) if v == FILL && !in_layout => diags.push(
                Diagnostic::warning(
                    "layout",
                    format!("`{field}: fill` only works inside an auto layout frame"),
                )
                .in_file(file)
                .at_node(&node.id),
            ),
            Some(NumValue::Ref(v))
                if v == HUG
                    && matches!(
                        node.kind,
                        NodeType::Rect | NodeType::Ellipse | NodeType::Image
                    ) =>
            {
                diags.push(err(
                    "bad-value",
                    format!("`{field}: hug` needs content; give a size or `fill`"),
                ))
            }
            _ => {}
        }
    }
    if node.layout.is_some() && node.kind != NodeType::Frame {
        diags.push(err("layout", "only frames can have `layout`".into()));
    }
    if node.absolute == Some(true) && !in_layout {
        diags.push(
            Diagnostic::warning(
                "layout",
                "`absolute` only matters inside an auto layout frame",
            )
            .in_file(file)
            .at_node(&node.id),
        );
    }
    if node.kind == NodeType::Image && node.src.is_none() {
        diags.push(err("missing-field", "image needs `src`".into()));
    }
    match node.kind {
        NodeType::Frame => {}
        NodeType::Instance => {
            let found = slots::check_content(project, node).into_iter();
            diags.extend(found.map(|d| d.in_file(file)));
        }
        _ if !node.children.is_empty() => diags.push(err(
            "children",
            "only frames, and instances with slots, can have children".into(),
        )),
        _ => {}
    }
    if let Some(o) = node.opacity
        && !(0.0..=1.0).contains(&o)
    {
        diags.push(err("bad-value", "`opacity` must be between 0 and 1".into()));
    }
    if node.kind != NodeType::Path {
        for (field, set) in [
            ("d", node.d.is_some()),
            ("fillRule", node.fill_rule.is_some()),
            ("strokeCap", node.stroke_cap.is_some()),
            ("strokeJoin", node.stroke_join.is_some()),
        ] {
            if set {
                diags.push(err("bad-field", format!("`{field}` only applies to paths")));
            }
        }
    }
    if node.mirror.is_some()
        && matches!(
            node.kind,
            NodeType::Rect | NodeType::Ellipse | NodeType::Text
        )
    {
        diags.push(err(
            "bad-field",
            "`mirror` only applies to paths, images, frames and instances".into(),
        ));
    }
    if let Some(playback) = &node.playback {
        if node.kind != NodeType::Image {
            diags.push(err("bad-field", "`playback` only applies to images".into()));
        }
        if playback.still.is_some_and(|s| s < 0.0) {
            diags.push(err(
                "bad-value",
                "`playback.still` can't be negative".into(),
            ));
        }
    }
    if !node.spans.is_empty() {
        if node.kind == NodeType::Text {
            let found = spans::check(project, node).into_iter();
            diags.extend(found.map(|d| d.in_file(file).at_node(&node.id)));
        } else {
            diags.push(err("bad-field", "`spans` only applies to text".into()));
        }
    }
    if node.props.is_some() && node.kind != NodeType::Instance {
        diags.push(err("bad-field", "`props` only applies to instances".into()));
    }
    if !node.states.is_empty() && node.kind != NodeType::Instance {
        diags.push(err(
            "bad-field",
            "`states` only applies to instances".into(),
        ));
    }
    if !node.modes.is_empty() && !matches!(node.kind, NodeType::Frame | NodeType::Instance) {
        diags.push(err(
            "bad-field",
            "`modes` only applies to frames and instances".into(),
        ));
    } else {
        for (collection, mode) in &node.modes {
            // A component can take the mode from a prop.
            if !mode.contains("{props.")
                && let Some((code, message)) = project.modes.problem(collection, mode)
            {
                diags.push(err(code, message));
            }
        }
    }
    for c in &node.children {
        if c.slot.is_some() && node.kind != NodeType::Instance {
            diags.push(slot_outside_instance(c).in_file(file));
        }
        let in_layout = slots::lays_out(project, node, c.slot.as_deref());
        check_node(project, c, in_layout, file, ids, diags);
    }
}

fn slot_outside_instance(node: &Node) -> Diagnostic {
    let message = "`slot` only applies to layers directly in an instance";
    Diagnostic::error("bad-field", message).at_node(&node.id)
}

fn dedupe(diags: Vec<Diagnostic>) -> Vec<Diagnostic> {
    let mut seen = Vec::with_capacity(diags.len());
    for d in diags {
        if !seen.contains(&d) {
            seen.push(d);
        }
    }
    seen
}
