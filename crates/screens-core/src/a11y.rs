//! Accessibility checks and the accessibility tree a screen reader would see.
//!
//! Checks follow WCAG 2.2: contrast (1.4.3 / 1.4.6), non-text content (1.1.1),
//! name, role, value (4.1.2), target size (2.5.8, plus Apple's 44pt guidance),
//! and heading structure (1.3.1 / 2.4.6).

use crate::breakpoints::{By, screen_in_state};
use crate::color::{Color, contrast_ratio};
use crate::component_states;
use crate::diagnostic::Diagnostic;
use crate::model::{ContrastLevel, Node, NodeType, Role, Rules, Screen};
use crate::project::Project;
use crate::resolve::{
    Rect, ResolvedNode, ResolvedOutline, ResolvedScreen, ResolvedSpan, ResolvedText, TextRun,
};
use crate::spans::link_id;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// WCAG's absolute minimum target size (SC 2.5.8, level AA), in points.
pub const WCAG_MIN_TARGET: f64 = 24.0;

/// What a focus outline needs against what is next to it (WCAG 1.4.11).
pub(crate) const FOCUS_CONTRAST: f64 = 3.0;

/// One element as assistive technology announces it, in reading order.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct A11yEntry {
    pub node: String,
    pub role: Role,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    /// The states of a control that a screen reader reads out, such as
    /// `disabled`, `selected` or `invalid`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<String>,
    /// What is announced as it gets into those states.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub announce: Option<String>,
    /// The language of `name`, on a screen shown in a chosen language.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
    /// Where a link inside a text is, one for each line it is on. Everything
    /// else is where its layer is.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rects: Vec<Rect>,
}

fn is_hidden(n: &ResolvedNode) -> bool {
    n.a11y.hidden == Some(true) || n.a11y.role == Some(Role::None) || n.opacity <= 0.0
}

/// The accessible name: an explicit label, else the node's text, else its
/// descendants' text joined in order.
pub fn accessible_name(n: &ResolvedNode) -> String {
    let parts: Vec<String> = name_parts(n).into_iter().map(|(p, _)| p).collect();
    parts.join(" ")
}

/// The language of a layer's name, on a screen shown in `locale`: the one all
/// its parts are in, or else `locale`.
fn name_lang(n: &ResolvedNode, locale: &str) -> Option<String> {
    let mut langs = name_parts(n)
        .into_iter()
        .map(|(_, lang)| lang.unwrap_or(locale));
    let first = langs.next()?;
    let one = langs.all(|l| l == first);
    Some(if one { first } else { locale }.to_owned())
}

/// What an accessible name is made of, with the language of each part when it
/// is not the screen's.
fn name_parts(n: &ResolvedNode) -> Vec<(String, Option<&str>)> {
    fn collect<'a>(n: &'a ResolvedNode, out: &mut Vec<(String, Option<&'a str>)>) {
        if is_hidden(n) {
            return;
        }
        if let Some(l) = &n.a11y.label {
            out.push((l.trim().to_owned(), n.lang.as_deref()));
            return;
        }
        if let Some(t) = &n.text {
            out.push((t.content.trim().to_owned(), n.lang.as_deref()));
        }
        n.children.iter().for_each(|c| collect(c, out));
    }
    let mut parts = Vec::new();
    match &n.a11y.label {
        // A label is the name even on a layer whose own text is hidden.
        Some(label) => parts.push((label.trim().to_owned(), n.lang.as_deref())),
        None => collect(n, &mut parts),
    }
    parts.retain(|(p, _)| !p.is_empty());
    parts
}

/// Flattens a screen into what a screen reader announces. Interactive elements
/// and images are leaves: their children are folded into their name. A link
/// inside a text comes after the text, which is read whole.
pub fn accessibility_tree(screen: &ResolvedScreen) -> Vec<A11yEntry> {
    let mut items: Vec<(i32, usize, A11yEntry)> = Vec::new();
    // `shown` is the instance around the layer, whose states its controls have.
    fn go<'a>(
        n: &'a ResolvedNode,
        mut shown: Option<&'a ResolvedNode>,
        locale: Option<&str>,
        items: &mut Vec<(i32, usize, A11yEntry)>,
    ) {
        if is_hidden(n) {
            return;
        }
        if n.component.is_some() {
            shown = Some(n);
        }
        let role = n.a11y.role.or(match n.kind {
            NodeType::Text => Some(Role::Text),
            NodeType::Image => Some(Role::Image),
            _ => None,
        });
        if let Some(role) = role {
            if role != Role::Group || n.a11y.label.is_some() {
                let has = shown.filter(|i| role.is_interactive() || i.id == n.id);
                let states = has.into_iter().flat_map(|i| &i.states);
                let entry = A11yEntry {
                    node: n.id.clone(),
                    role,
                    name: accessible_name(n),
                    level: n.a11y.level,
                    hint: n.a11y.hint.clone(),
                    // The pointer and focus are where people put them.
                    states: states
                        .filter(|s| !component_states::BY_PLATFORM.contains(&s.as_str()))
                        .cloned()
                        .collect(),
                    announce: has.and_then(|i| i.announce.clone()),
                    lang: locale.and_then(|l| name_lang(n, l)),
                    rects: Vec::new(),
                };
                let order = n.a11y.order.unwrap_or(i32::MAX);
                items.push((order, items.len(), entry));
                if !role.is_interactive() {
                    for link in links(n) {
                        let mut entry = link_entry(n, link, shown);
                        entry.lang = locale.map(|l| n.lang.as_deref().unwrap_or(l).to_owned());
                        items.push((order, items.len(), entry));
                    }
                }
            }
            if role.is_interactive() || matches!(role, Role::Image | Role::Text | Role::Heading) {
                return;
            }
        }
        n.children.iter().for_each(|c| go(c, shown, locale, items));
    }
    let locale = screen.locale.as_deref();
    screen
        .children
        .iter()
        .for_each(|n| go(n, None, locale, &mut items));
    // Explicit `order` wins; everything else keeps layer order.
    items.sort_by_key(|(order, idx, _)| (*order, *idx));
    items.into_iter().map(|(_, _, e)| e).collect()
}

fn links(n: &ResolvedNode) -> impl Iterator<Item = &ResolvedSpan> {
    n.text.iter().flat_map(ResolvedText::links)
}

fn link_entry(n: &ResolvedNode, link: &ResolvedSpan, shown: Option<&ResolvedNode>) -> A11yEntry {
    let states = shown.into_iter().flat_map(|i| &i.states);
    A11yEntry {
        node: link_id(&n.id, &link.name),
        role: Role::Link,
        name: link.text.trim().to_owned(),
        level: None,
        hint: None,
        states: states
            .filter(|s| !component_states::BY_PLATFORM.contains(&s.as_str()))
            .cloned()
            .collect(),
        announce: None,
        lang: None,
        rects: link.rects.clone(),
    }
}

/// The looks a text is seen in, once each: its own, and those of its spans,
/// with what a message calls them. Spaces are not seen.
fn looks(text: &ResolvedText) -> Vec<(String, TextRun<'_>)> {
    let mut out: Vec<(String, TextRun)> = Vec::new();
    for run in text.runs() {
        let name = match run.span {
            None => "text".to_owned(),
            Some(span) => format!("`<{}>` text", span.name),
        };
        let seen =
            |(n, r): &(String, TextRun)| *n == name && r.same_shape(&run) && r.color == run.color;
        if !run.text.trim().is_empty() && !out.iter().any(seen) {
            out.push((name, run));
        }
    }
    out
}

/// What is wrong with the links in a text: one that only its color tells from
/// the words around it (WCAG 1.4.1), one with no words, and those in a control,
/// where a screen reader finds no link (WCAG 4.1.2).
fn check_links(n: &ResolvedNode, in_control: bool, rules: &Rules) -> Vec<Diagnostic> {
    let Some(text) = &n.text else {
        return Vec::new();
    };
    let runs = text.runs();
    let around = runs.iter().find(|r| {
        let in_link = text.links().any(|l| {
            let at = r.text.as_ptr() as usize - text.content.as_ptr() as usize;
            l.at.contains(&at)
        });
        !in_link && !r.text.trim().is_empty()
    });
    let mut diags = Vec::new();
    let mut named = BTreeSet::new();
    for link in text.links() {
        let name = &link.name;
        if link.text.trim().is_empty() {
            let message = format!("the link `<{name}>` has no text");
            diags.push(Diagnostic::new(rules.a11y_severity, "a11y-name", message));
            continue;
        }
        if !named.insert(name) {
            continue;
        }
        if in_control {
            let message = format!(
                "the link `<{name}>` is inside a control, so a screen reader and the keyboard can't reach it; move the text out of the control"
            );
            diags.push(Diagnostic::warning("a11y-link-nested", message));
        }
        if around.is_some_and(|a| a.same_shape(&text.look("", Some(link)))) {
            let message = format!(
                "only color tells the link `<{name}>` from the text around it; add `underline`, or another weight"
            );
            diags.push(Diagnostic::warning("a11y-link-color", message));
        }
    }
    diags
}

/// Every accessibility check for a screen of `project`, resolved at its base
/// design or a breakpoint: [`check_screen`], plus the checks that need to know
/// what the breakpoint changes.
pub fn check_screen_in(project: &Project, screen: &ResolvedScreen) -> Vec<Diagnostic> {
    let mut diags = check_screen(screen, &project.manifest.rules);
    diags.extend(check_reading_order(project, screen));
    diags
}

/// A breakpoint that reorders layers changes their reading order with it, as
/// both are the layer order. An `a11y.order` set for the narrower layout wins
/// over that, so layers could be read in an order nobody sees (WCAG 1.3.2,
/// 2.4.3). Setting `a11y.order` at the breakpoint says it is meant.
fn check_reading_order(project: &Project, screen: &ResolvedScreen) -> Vec<Diagnostic> {
    let name = screen.breakpoint.as_deref();
    let state = screen.state.as_deref();
    let Ok((at, _)) = screen_in_state(project, &screen.id, name, state) else {
        return Vec::new();
    };
    let entries = accessibility_tree(screen);
    let mut diags = Vec::new();
    for r in &at.reordered {
        let stored = match r.parent.as_deref() {
            None => at.screen.children.as_slice(),
            Some(id) => match find_node(&at.screen.children, id) {
                Some(parent) => parent.children.as_slice(),
                None => continue,
            },
        };
        // Breakpoints from the one that sets the order up, and the state.
        let since = match &r.by {
            By::Breakpoint(name) => {
                let since = at.applied.iter().position(|b| b == name);
                &at.applied[since.unwrap_or(0)..]
            }
            By::State(_) => &[],
        };
        if !inherits_order(stored, &at.screen, since, state) {
            continue;
        }
        let mut place = HashMap::new();
        fn index<'a>(n: &'a ResolvedNode, i: usize, out: &mut HashMap<&'a str, usize>) {
            out.insert(&n.id, i);
            n.children.iter().for_each(|c| index(c, i, out));
        }
        // Layers in an instance are only in an order within their slot.
        let shown = screen.walk();
        for (i, c) in stored.iter().enumerate() {
            if let Some((n, _)) = shown.iter().find(|(n, _)| n.id == c.id) {
                index(n, i, &mut place);
            }
        }
        let slots: BTreeSet<_> = stored.iter().map(|c| c.slot.as_deref()).collect();
        let in_order = slots.into_iter().all(|slot| {
            let places = entries.iter().filter_map(|e| place.get(e.node.as_str()));
            places
                .filter(|i| stored[**i].slot.as_deref() == slot)
                .is_sorted()
        });
        if in_order {
            continue;
        }
        let by = r.by.name();
        let mut d = Diagnostic::warning(
            "a11y-reading-order",
            format!(
                "`{by}` reorders these layers, but `a11y.order` still has them read in another order; remove it or set it at `{by}` too"
            ),
        )
        .in_file(&screen.file);
        d.node.clone_from(&r.parent);
        diags.push(r.by.mark(d));
    }
    diags
}

/// Whether a layer in `nodes` has an `a11y.order`, and none has it from one
/// of the breakpoints in `since`, or from `state`.
fn inherits_order(nodes: &[Node], screen: &Screen, since: &[String], state: Option<&str>) -> bool {
    fn go(nodes: &[Node], here: &dyn Fn(&str) -> bool, any: &mut bool) -> bool {
        nodes.iter().all(|n| {
            *any |= n.a11y.as_ref().is_some_and(|a| a.order.is_some());
            !here(&n.id) && go(&n.children, here, any)
        })
    }
    let here = |id: &str| {
        let wider = since.iter().filter_map(|b| screen.breakpoints.get(b));
        let state = state.and_then(|s| screen.states.get(s));
        let mut sets = wider
            .map(|b| &b.overrides)
            .chain(state.map(|s| &s.overrides));
        sets.any(|all| {
            let fields = all.get(id).and_then(|f| f.get("a11y"));
            fields.and_then(|a| a.get("order")).is_some()
        })
    };
    let mut any = false;
    go(nodes, &here, &mut any) && any
}

fn find_node<'a>(nodes: &'a [Node], id: &str) -> Option<&'a Node> {
    nodes.iter().find_map(|n| {
        if n.id == id {
            Some(n)
        } else {
            find_node(&n.children, id)
        }
    })
}

pub fn check_screen(screen: &ResolvedScreen, rules: &Rules) -> Vec<Diagnostic> {
    let sev = rules.a11y_severity;
    let mut diags = Vec::new();
    let mut push = |d: Diagnostic, node: &str| diags.push(d.in_file(&screen.file).at_node(node));

    // Shapes painted so far, for working out what is behind each text node.
    let mut painted = Painted::default();
    let mut hidden_depth: Option<usize> = None;
    // How deep the instance is that is disabled, or shows its focus.
    let mut disabled: Option<usize> = None;
    let mut focused: Option<usize> = None;
    // How deep the control is that is read as one, with all that is in it.
    let mut control: Option<usize> = None;
    let mut image_warned: BTreeSet<&str> = BTreeSet::new();

    for (n, depth) in screen.walk() {
        if let Some(d) = hidden_depth {
            if depth > d {
                continue;
            }
            hidden_depth = None;
        }
        if is_hidden(n) {
            hidden_depth = Some(depth);
            painted.add(n, depth);
            continue;
        }

        for (within, state) in [
            (&mut disabled, component_states::DISABLED),
            (&mut focused, component_states::FOCUS),
        ] {
            if within.is_some_and(|d| depth <= d) {
                *within = None;
            }
            if within.is_none() && n.states.iter().any(|s| s == state) {
                *within = Some(depth);
            }
        }
        if control.is_some_and(|d| depth <= d) {
            control = None;
        }
        if control.is_none() && n.a11y.role.is_some_and(Role::is_interactive) {
            control = Some(depth);
        }
        for d in check_links(n, control.is_some(), rules) {
            push(d, &n.id);
        }
        if focused.is_some()
            && let Some(outline) = &n.outline
            && let Some((ratio, bg)) = outline_contrast(screen, &painted, n, outline)
            && ratio + 1e-9 < FOCUS_CONTRAST
        {
            push(
                Diagnostic::warning(
                    "a11y-focus-contrast",
                    format!(
                        "focus outline contrast is {ratio:.2}:1 ({} on {bg}); WCAG needs {FOCUS_CONTRAST}:1",
                        outline.color
                    ),
                ),
                &n.id,
            );
        }

        for (what, look) in n.text.iter().flat_map(looks) {
            // The size it is designed at: showing text larger doesn't make a
            // small size or a low contrast in the design any better.
            // Rounded, as the division can leave a 12 just under 12.
            let size = (look.font_size / screen.text_scale * 1e6).round() / 1e6;
            if size < rules.min_font_size {
                push(
                    Diagnostic::warning(
                        "a11y-font-size",
                        format!(
                            "{what} is {}pt; keep body text at {}pt or larger",
                            size, rules.min_font_size
                        ),
                    ),
                    &n.id,
                );
            }
            match background_at(screen, &painted, n.rect.center()) {
                // WCAG exempts controls that can't be used.
                _ if disabled.is_some() => {}
                Background::Solid(bg) => {
                    let large = size >= 24.0 || (size >= 18.66 && look.font_weight >= 700.0);
                    let need = match (rules.contrast_level, large) {
                        (ContrastLevel::AA, false) => 4.5,
                        (ContrastLevel::AA, true) => 3.0,
                        (ContrastLevel::AAA, false) => 7.0,
                        (ContrastLevel::AAA, true) => 4.5,
                    };
                    let fg = look.color.with_alpha_mul(n.opacity);
                    let ratio = contrast_ratio(fg, bg);
                    if ratio + 1e-9 < need {
                        push(
                            Diagnostic::new(
                                sev,
                                "a11y-contrast",
                                format!(
                                    "{what} contrast is {ratio:.2}:1 ({} on {}); WCAG {:?} needs {need}:1 for {} text",
                                    look.color,
                                    bg,
                                    rules.contrast_level,
                                    if large { "large" } else { "normal" }
                                ),
                            ),
                            &n.id,
                        );
                    }
                }
                // Once for the layer, whatever its spans look like.
                Background::Image(img) => {
                    if image_warned.insert(n.id.as_str()) {
                        push(
                            Diagnostic::warning(
                                "a11y-contrast-unknown",
                                format!("text sits on image `{img}`; check its contrast by eye"),
                            ),
                            &n.id,
                        );
                    }
                }
            }
        }

        // Paths are shapes, silent like rects, unless they say they are images.
        let image = n.kind == NodeType::Image
            || (n.kind == NodeType::Path && n.a11y.role == Some(Role::Image));
        if image && n.a11y.label.as_deref().is_none_or(|l| l.trim().is_empty()) {
            push(
                Diagnostic::new(
                    sev,
                    "a11y-image-label",
                    "image needs `a11y.label`, or `a11y.hidden: true` if it is decorative",
                ),
                &n.id,
            );
        }

        if let Some(role) = n.a11y.role {
            if role.is_interactive() {
                if accessible_name(n).is_empty() {
                    push(
                        Diagnostic::new(
                            sev,
                            "a11y-name",
                            format!("{role:?} has no accessible name; add text or `a11y.label`")
                                .to_lowercase(),
                        ),
                        &n.id,
                    );
                }
                let (w, h) = (n.rect.w, n.rect.h);
                if w < WCAG_MIN_TARGET || h < WCAG_MIN_TARGET {
                    push(
                        Diagnostic::new(
                            sev,
                            "a11y-target-size",
                            format!("target is {w}x{h}pt; WCAG 2.2 needs at least 24x24pt"),
                        ),
                        &n.id,
                    );
                } else if w < rules.min_touch_target || h < rules.min_touch_target {
                    push(
                        Diagnostic::warning(
                            "a11y-target-size",
                            format!(
                                "target is {w}x{h}pt; {0}x{0}pt is recommended",
                                rules.min_touch_target
                            ),
                        ),
                        &n.id,
                    );
                }
            }
            if role == Role::Heading && n.a11y.level.is_none_or(|l| !(1..=6).contains(&l)) {
                push(
                    Diagnostic::warning(
                        "a11y-heading-level",
                        "heading needs `a11y.level` from 1 to 6",
                    ),
                    &n.id,
                );
            }
        }

        painted.add(n, depth);
    }

    // Heading structure, in reading order.
    let tree = accessibility_tree(screen);
    let headings: Vec<&A11yEntry> = tree.iter().filter(|e| e.role == Role::Heading).collect();
    if headings.is_empty() && !tree.is_empty() {
        diags.push(
            Diagnostic::warning(
                "a11y-no-heading",
                "screen has no heading; mark its title with `a11y.role: heading`",
            )
            .in_file(&screen.file),
        );
    }
    let mut last = 0u8;
    for h in headings {
        let level = h.level.unwrap_or(1);
        if last > 0 && level > last + 1 {
            diags.push(
                Diagnostic::warning(
                    "a11y-heading-order",
                    format!("heading level jumps from {last} to {level}"),
                )
                .in_file(&screen.file)
                .at_node(&h.node),
            );
        }
        last = level;
    }

    for d in &mut diags {
        d.breakpoint.clone_from(&screen.breakpoint);
    }
    diags.sort_by_key(|d| std::cmp::Reverse(d.severity));
    diags
}

/// The shapes painted so far, in order, each with the frames that crop it.
#[derive(Default)]
struct Painted<'a> {
    shapes: Vec<(&'a ResolvedNode, Vec<Rect>)>,
    /// The frames around the last shape that crop, and how deep each one is.
    clips: Vec<(usize, Rect)>,
}

impl<'a> Painted<'a> {
    /// Adds the next layer of [`ResolvedScreen::walk`]. Text is left out, as
    /// it isn't what other text sits on.
    fn add(&mut self, n: &'a ResolvedNode, depth: usize) {
        if n.kind == NodeType::Text {
            return;
        }
        self.clips.retain(|(d, _)| *d < depth);
        let around = self.clips.iter().map(|(_, r)| *r).collect();
        self.shapes.push((n, around));
        if n.clip {
            self.clips.push((depth, n.rect));
        }
    }

    /// The shapes that show at a point, bottom to top.
    fn at(&self, x: f64, y: f64) -> impl Iterator<Item = &'a ResolvedNode> {
        self.shapes
            .iter()
            .filter(move |(n, clips)| {
                n.paints_at(x, y) && clips.iter().all(|c| c.contains_point(x, y))
            })
            .map(|(n, _)| *n)
    }
}

enum Background {
    Solid(Color),
    Image(String),
}

/// The lowest contrast a focus outline has with what is around it, and that
/// color, looking just outside the middle of each side. `None` when it can't
/// be told, such as over an image.
fn outline_contrast(
    screen: &ResolvedScreen,
    painted: &Painted,
    n: &ResolvedNode,
    outline: &ResolvedOutline,
) -> Option<(f64, Color)> {
    let out = outline.offset + outline.width + 0.5;
    let (r, (cx, cy)) = (n.rect, n.rect.center());
    let color = outline.color.with_alpha_mul(n.opacity);
    [
        (cx, r.y - out),
        (cx, r.y + r.h + out),
        (r.x - out, cy),
        (r.x + r.w + out, cy),
    ]
    .into_iter()
    .filter(|(x, y)| (0.0..=screen.width).contains(x) && (0.0..=screen.height).contains(y))
    .filter_map(|at| match background_at(screen, painted, at) {
        Background::Solid(bg) => Some((contrast_ratio(color, bg), bg)),
        Background::Image(_) => None,
    })
    .min_by(|a, b| a.0.total_cmp(&b.0))
}

/// The contrast of a layer's border with what is outside it or with what is
/// inside it, whichever is better, and that color, by layer id. A color that
/// can't be told, such as an image's, leaves the layer out.
pub(crate) fn border_contrasts(screen: &ResolvedScreen) -> BTreeMap<String, (f64, Color, Color)> {
    let mut painted = Painted::default();
    let mut out = BTreeMap::new();
    for (n, depth) in screen.walk() {
        if let Some((color, width)) = n.stroke
            && width > 0.0
            && n.path.is_none()
        {
            let line = ResolvedOutline {
                color,
                width: 0.0,
                offset: 0.0,
            };
            let outside = outline_contrast(screen, &painted, n, &line);
            let (cx, cy) = n.rect.center();
            let inside = match background_at(screen, &painted, (cx, cy)) {
                Background::Image(_) => None,
                Background::Solid(bg) => {
                    let fill = n.fill.map(|f| f.with_alpha_mul(n.opacity).over(bg));
                    let bg = fill.unwrap_or(bg);
                    Some((contrast_ratio(color.with_alpha_mul(n.opacity), bg), bg))
                }
            };
            if let (Some(a), Some(b)) = (outside, inside) {
                let (ratio, bg) = if a.0 > b.0 { a } else { b };
                out.insert(n.id.clone(), (ratio, color, bg));
            }
        }
        painted.add(n, depth);
    }
    out
}

/// Composites every shape painted under a point, bottom to top.
fn background_at(screen: &ResolvedScreen, painted: &Painted, (cx, cy): (f64, f64)) -> Background {
    let mut bg = screen.background.over(Color::WHITE);
    for shape in painted.at(cx, cy) {
        if shape.kind == NodeType::Image {
            if is_hidden(shape) || shape.a11y.label.is_some() || shape.src.is_some() {
                return Background::Image(shape.id.clone());
            }
            continue;
        }
        if let Some(fill) = shape.fill {
            bg = fill.with_alpha_mul(shape.opacity).over(bg);
        }
    }
    Background::Solid(bg)
}
