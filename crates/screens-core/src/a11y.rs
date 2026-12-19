//! Accessibility checks and the accessibility tree a screen reader would see.
//!
//! Checks follow WCAG 2.2: contrast (1.4.3 / 1.4.6), non-text content (1.1.1),
//! name, role, value (4.1.2), target size (2.5.8, plus Apple's 44pt guidance),
//! and heading structure (1.3.1 / 2.4.6).

use crate::color::{Color, contrast_ratio};
use crate::diagnostic::Diagnostic;
use crate::model::{ContrastLevel, NodeType, Role, Rules};
use crate::resolve::{ResolvedNode, ResolvedScreen};
use serde::Serialize;

/// WCAG's absolute minimum target size (SC 2.5.8, level AA), in points.
pub const WCAG_MIN_TARGET: f64 = 24.0;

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
}

fn is_hidden(n: &ResolvedNode) -> bool {
    n.a11y.hidden == Some(true) || n.a11y.role == Some(Role::None) || n.opacity <= 0.0
}

/// The accessible name: an explicit label, else the node's text, else its
/// descendants' text joined in order.
pub fn accessible_name(n: &ResolvedNode) -> String {
    if let Some(label) = &n.a11y.label {
        return label.trim().to_owned();
    }
    fn collect(n: &ResolvedNode, out: &mut Vec<String>) {
        if is_hidden(n) {
            return;
        }
        if let Some(l) = &n.a11y.label {
            out.push(l.trim().to_owned());
            return;
        }
        if let Some(t) = &n.text {
            out.push(t.content.trim().to_owned());
        }
        n.children.iter().for_each(|c| collect(c, out));
    }
    let mut parts = Vec::new();
    collect(n, &mut parts);
    parts.retain(|p| !p.is_empty());
    parts.join(" ")
}

/// Flattens a screen into what a screen reader announces. Interactive elements
/// and images are leaves: their children are folded into their name.
pub fn accessibility_tree(screen: &ResolvedScreen) -> Vec<A11yEntry> {
    let mut items: Vec<(i32, usize, A11yEntry)> = Vec::new();
    fn go(n: &ResolvedNode, items: &mut Vec<(i32, usize, A11yEntry)>) {
        if is_hidden(n) {
            return;
        }
        let role = n.a11y.role.or(match n.kind {
            NodeType::Text => Some(Role::Text),
            NodeType::Image => Some(Role::Image),
            _ => None,
        });
        if let Some(role) = role {
            if role != Role::Group || n.a11y.label.is_some() {
                let entry = A11yEntry {
                    node: n.id.clone(),
                    role,
                    name: accessible_name(n),
                    level: n.a11y.level,
                    hint: n.a11y.hint.clone(),
                };
                let idx = items.len();
                items.push((n.a11y.order.unwrap_or(i32::MAX), idx, entry));
            }
            if role.is_interactive() || matches!(role, Role::Image | Role::Text | Role::Heading) {
                return;
            }
        }
        n.children.iter().for_each(|c| go(c, items));
    }
    screen.children.iter().for_each(|n| go(n, &mut items));
    // Explicit `order` wins; everything else keeps layer order.
    items.sort_by_key(|(order, idx, _)| (*order, *idx));
    items.into_iter().map(|(_, _, e)| e).collect()
}

pub fn check_screen(screen: &ResolvedScreen, rules: &Rules) -> Vec<Diagnostic> {
    let sev = rules.a11y_severity;
    let mut diags = Vec::new();
    let mut push = |d: Diagnostic, node: &str| diags.push(d.in_file(&screen.file).at_node(node));

    // Shapes painted so far, for working out what is behind each text node.
    let mut painted: Vec<&ResolvedNode> = Vec::new();
    let mut hidden_depth: Option<usize> = None;

    for (n, depth) in screen.walk() {
        if let Some(d) = hidden_depth {
            if depth > d {
                continue;
            }
            hidden_depth = None;
        }
        if is_hidden(n) {
            hidden_depth = Some(depth);
            if n.kind != NodeType::Text {
                painted.push(n);
            }
            continue;
        }

        if let Some(t) = &n.text {
            if t.font_size < rules.min_font_size {
                push(
                    Diagnostic::warning(
                        "a11y-font-size",
                        format!(
                            "text is {}pt; keep body text at {}pt or larger",
                            t.font_size, rules.min_font_size
                        ),
                    ),
                    &n.id,
                );
            }
            match background_at(screen, &painted, n) {
                Background::Solid(bg) => {
                    let large =
                        t.font_size >= 24.0 || (t.font_size >= 18.66 && t.font_weight >= 700.0);
                    let need = match (rules.contrast_level, large) {
                        (ContrastLevel::AA, false) => 4.5,
                        (ContrastLevel::AA, true) => 3.0,
                        (ContrastLevel::AAA, false) => 7.0,
                        (ContrastLevel::AAA, true) => 4.5,
                    };
                    let fg = t.color.with_alpha_mul(n.opacity);
                    let ratio = contrast_ratio(fg, bg);
                    if ratio + 1e-9 < need {
                        push(
                            Diagnostic::new(
                                sev,
                                "a11y-contrast",
                                format!(
                                    "text contrast is {ratio:.2}:1 ({} on {}); WCAG {:?} needs {need}:1 for {} text",
                                    t.color,
                                    bg,
                                    rules.contrast_level,
                                    if large { "large" } else { "normal" }
                                ),
                            ),
                            &n.id,
                        );
                    }
                }
                Background::Image(img) => push(
                    Diagnostic::warning(
                        "a11y-contrast-unknown",
                        format!("text sits on image `{img}`; check its contrast by eye"),
                    ),
                    &n.id,
                ),
            }
        }

        if n.kind == NodeType::Image && n.a11y.label.as_deref().is_none_or(|l| l.trim().is_empty())
        {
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

        if n.kind != NodeType::Text {
            painted.push(n);
        }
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

enum Background {
    Solid(Color),
    Image(String),
}

/// Composites every shape painted under the text's center, bottom to top.
fn background_at(
    screen: &ResolvedScreen,
    painted: &[&ResolvedNode],
    text: &ResolvedNode,
) -> Background {
    let (cx, cy) = text.rect.center();
    let mut bg = screen.background.over(Color::WHITE);
    for shape in painted {
        if !shape.rect.contains_point(cx, cy) {
            continue;
        }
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
