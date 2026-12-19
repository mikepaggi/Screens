//! Breakpoints: the widths a design system designs for, read from its tokens,
//! and how a screen's per-breakpoint overrides cascade onto its base design.
//!
//! A design system lists its breakpoints as `dimension` tokens in one group
//! (`breakpoint.sm`, `breakpoint.md`...), each the minimum width at which it
//! starts, the way Tailwind's `--breakpoint-*` and most token sets do. A
//! screen's base design is its narrowest layout. Viewing it at a breakpoint
//! applies the overrides of every breakpoint the screen uses whose minimum is at
//! or below the frame width, narrowest first: CSS `min-width` media queries.

use crate::diagnostic::Diagnostic;
use crate::model::{Node, Screen};
use crate::project::Project;
use serde::Serialize;
use serde_json::{Map, Value as Json};

/// Token group used when `screens.json` does not name one.
pub const DEFAULT_GROUP: &str = "breakpoint";

/// Used when the design system defines no breakpoints: Tailwind's defaults,
/// the most common set in code today, so designs still map onto real CSS.
pub const DEFAULT_BREAKPOINTS: [(&str, f64); 4] =
    [("sm", 640.0), ("md", 768.0), ("lg", 1024.0), ("xl", 1280.0)];

/// Override keys that would change what a node is rather than how it looks.
pub const FIXED_FIELDS: [&str; 3] = ["id", "type", "children"];

/// One breakpoint of the design system.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Breakpoint {
    /// Name used as the key in a screen's `breakpoints`, e.g. `md`.
    pub name: String,
    /// The token it comes from, e.g. `breakpoint.md`.
    pub token: String,
    /// Width in points at which the breakpoint starts.
    pub min_width: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// True for the built-in set used when the design system defines none.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub default: bool,
}

/// The project's breakpoints, narrowest first, plus problems with their tokens.
/// A design system with no breakpoint tokens gets [`DEFAULT_BREAKPOINTS`].
pub fn system_breakpoints(project: &Project) -> (Vec<Breakpoint>, Vec<Diagnostic>) {
    let group = project
        .manifest
        .breakpoints
        .as_deref()
        .unwrap_or(DEFAULT_GROUP);
    let group = group
        .strip_prefix('{')
        .and_then(|g| g.strip_suffix('}'))
        .unwrap_or(group);
    let prefix = format!("{group}.");
    let mut out = Vec::new();
    let mut diags = Vec::new();
    for (path, token) in &project.tokens.tokens {
        let Some(name) = path.strip_prefix(&prefix) else {
            continue;
        };
        // Only direct children of the group are breakpoints.
        if name.contains('.') {
            continue;
        }
        match project.tokens.dimension(path) {
            Ok(min_width) if min_width >= 0.0 => out.push(Breakpoint {
                name: name.to_owned(),
                token: path.clone(),
                min_width,
                description: token.description.clone(),
                default: false,
            }),
            Ok(_) => diags.push(Diagnostic::error(
                "breakpoint-token",
                format!("breakpoint token `{path}` must not be negative"),
            )),
            Err(e) => diags.push(Diagnostic::error(
                "breakpoint-token",
                format!("breakpoint token `{path}`: {e}"),
            )),
        }
    }
    if out.is_empty() && diags.is_empty() {
        out = DEFAULT_BREAKPOINTS
            .iter()
            .map(|(name, min_width)| Breakpoint {
                name: (*name).to_owned(),
                token: format!("{group}.{name}"),
                min_width: *min_width,
                description: Some(format!(
                    "Default; add a `{group}.{name}` dimension token to set it in the design system"
                )),
                default: true,
            })
            .collect();
    }
    out.sort_by(|a, b| a.min_width.total_cmp(&b.min_width));
    (out, diags)
}

/// A screen as it looks at one breakpoint (or its base design for `None`):
/// frame size set, overrides applied, `breakpoints` kept as stored.
#[derive(Clone, Debug)]
pub struct ScreenAt {
    pub screen: Screen,
    pub breakpoint: Option<Breakpoint>,
    /// Breakpoints whose overrides were applied, narrowest first.
    pub applied: Vec<String>,
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum BreakpointError {
    #[error("screen `{0}` does not exist")]
    NoScreen(String),
    #[error("screen `{screen}` has no breakpoint `{breakpoint}`; add it first")]
    NotOnScreen { screen: String, breakpoint: String },
    #[error(
        "the design system has no breakpoint `{0}`; add a `breakpoint.{0}` dimension token or pick one of the system's"
    )]
    NotInSystem(String),
}

/// Applies a screen's breakpoint overrides. Problems (an override for a node
/// that does not exist, a field that cannot change) are diagnostics, and the
/// rest of the overrides still apply.
pub fn screen_at(
    project: &Project,
    screen_id: &str,
    breakpoint: Option<&str>,
) -> Result<(ScreenAt, Vec<Diagnostic>), BreakpointError> {
    let loaded = project
        .screen(screen_id)
        .ok_or_else(|| BreakpointError::NoScreen(screen_id.to_owned()))?;
    let base = &loaded.doc;
    let Some(name) = breakpoint else {
        return Ok((
            ScreenAt {
                screen: base.clone(),
                breakpoint: None,
                applied: Vec::new(),
            },
            Vec::new(),
        ));
    };
    let entry = base
        .breakpoints
        .get(name)
        .ok_or_else(|| BreakpointError::NotOnScreen {
            screen: screen_id.to_owned(),
            breakpoint: name.to_owned(),
        })?;
    let (system, _) = system_breakpoints(project);
    let bp = system
        .iter()
        .find(|b| b.name == name)
        .cloned()
        .ok_or_else(|| BreakpointError::NotInSystem(name.to_owned()))?;
    let width = entry.width.unwrap_or(bp.min_width);
    let height = entry.height.unwrap_or(base.height);

    // Every breakpoint the screen uses that is active at this width, narrowest
    // first, and always the one being viewed.
    let applied: Vec<&Breakpoint> = system
        .iter()
        .filter(|b| base.breakpoints.contains_key(&b.name))
        .filter(|b| b.min_width <= width || b.name == name)
        .collect();

    let mut diags = Vec::new();
    let mut tree = Json::Array(
        base.children
            .iter()
            .map(|n| serde_json::to_value(n).expect("nodes serialize"))
            .collect(),
    );
    for b in &applied {
        for (node_id, fields) in &base.breakpoints[&b.name].overrides {
            let mut fields = fields.clone();
            for fixed in FIXED_FIELDS {
                if fields.remove(fixed).is_some() {
                    diags.push(
                        Diagnostic::error(
                            "breakpoint-field",
                            format!("`{fixed}` cannot change at a breakpoint"),
                        )
                        .at_node(node_id)
                        .at_breakpoint(&b.name),
                    );
                }
            }
            if !patch(&mut tree, node_id, &fields) {
                diags.push(
                    Diagnostic::error(
                        "breakpoint-node",
                        format!("breakpoint `{}` overrides unknown node `{node_id}`", b.name),
                    )
                    .at_node(node_id)
                    .at_breakpoint(&b.name),
                );
            }
        }
    }
    let Json::Array(items) = tree else {
        unreachable!()
    };
    let mut children = Vec::with_capacity(items.len());
    for (item, original) in items.into_iter().zip(&base.children) {
        match serde_json::from_value::<Node>(item) {
            Ok(n) => children.push(n),
            Err(e) => {
                diags.push(
                    Diagnostic::error(
                        "bad-field",
                        format!("breakpoint `{name}` makes a node invalid: {e}"),
                    )
                    .at_node(&original.id)
                    .at_breakpoint(name),
                );
                children.push(original.clone());
            }
        }
    }
    let mut screen = base.clone();
    screen.width = width;
    screen.height = height;
    screen.children = children;
    let diags = diags.into_iter().map(|d| d.in_file(&loaded.path)).collect();
    Ok((
        ScreenAt {
            screen,
            applied: applied.iter().map(|b| b.name.clone()).collect(),
            breakpoint: Some(bp),
        },
        diags,
    ))
}

/// Merges `fields` into the node with `node_id` anywhere in `tree` (a node or a
/// list of nodes). Nested objects such as `layout` and `style` merge.
pub fn patch(tree: &mut Json, node_id: &str, fields: &Map<String, Json>) -> bool {
    match tree {
        Json::Array(items) => items.iter_mut().any(|c| patch(c, node_id, fields)),
        Json::Object(obj) => {
            if obj.get("id").and_then(Json::as_str) == Some(node_id) {
                merge(obj, fields);
                return true;
            }
            match obj.get_mut("children") {
                Some(children) => patch(children, node_id, fields),
                None => false,
            }
        }
        _ => false,
    }
}

/// Deep merge: objects merge key by key, anything else replaces.
pub fn merge(target: &mut Map<String, Json>, fields: &Map<String, Json>) {
    for (k, v) in fields {
        match (target.get_mut(k), v) {
            (Some(Json::Object(existing)), Json::Object(inner)) => merge(existing, inner),
            _ => {
                target.insert(k.clone(), v.clone());
            }
        }
    }
}

/// Structural checks for a screen's `breakpoints` that do not need a resolve.
pub fn check_screen(project: &Project, screen: &Screen, file: &str) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    if screen.breakpoints.is_empty() {
        return diags;
    }
    let (system, _) = system_breakpoints(project);
    for (name, entry) in &screen.breakpoints {
        let Some(bp) = system.iter().find(|b| &b.name == name) else {
            let known: Vec<&str> = system.iter().map(|b| b.name.as_str()).collect();
            let hint = if known.is_empty() {
                "the design system defines no breakpoints".to_owned()
            } else {
                format!("the design system has {}", known.join(", "))
            };
            diags.push(
                Diagnostic::error(
                    "unknown-breakpoint",
                    format!("breakpoint `{name}` is not in the design system; {hint}"),
                )
                .in_file(file)
                .at_breakpoint(name),
            );
            continue;
        };
        for (field, v) in [("width", entry.width), ("height", entry.height)] {
            if v.is_some_and(|v| v <= 0.0) {
                diags.push(
                    Diagnostic::error("bad-size", format!("breakpoint `{field}` must be positive"))
                        .in_file(file)
                        .at_breakpoint(name),
                );
            }
        }
        if let Some(w) = entry.width
            && w < bp.min_width
        {
            diags.push(
                Diagnostic::warning(
                    "breakpoint-width",
                    format!(
                        "frame width {w} is narrower than where `{name}` starts ({})",
                        bp.min_width
                    ),
                )
                .in_file(file)
                .at_breakpoint(name),
            );
        }
        if screen.width >= bp.min_width {
            diags.push(
                Diagnostic::warning(
                    "breakpoint-base",
                    format!(
                        "the base design ({}pt) is already as wide as `{name}` ({}pt); the base should be the narrowest layout",
                        screen.width, bp.min_width
                    ),
                )
                .in_file(file)
                .at_breakpoint(name),
            );
        }
    }
    diags
}
