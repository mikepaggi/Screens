//! Whole-project validation: file structure, design-system rules, code links
//! and accessibility. This is the gate every write from the app, CLI or an
//! agent goes through.

use crate::a11y;
use crate::breakpoints;
use crate::diagnostic::Diagnostic;
use crate::model::*;
use crate::project::Project;
use crate::resolve::{EstimateMeasurer, TextMeasurer, resolve_screen_at, resolve_screen_with};
use std::collections::HashSet;

/// Validates with estimated text metrics. Pass a renderer's measurer to
/// [`validate_project_with`] for exact layout.
pub fn validate_project(project: &Project) -> Vec<Diagnostic> {
    validate_project_with(project, &EstimateMeasurer)
}

pub fn validate_project_with(project: &Project, measurer: &dyn TextMeasurer) -> Vec<Diagnostic> {
    let mut diags = project.load_diagnostics.clone();
    diags.extend(validate_manifest(project));
    for id in project.components.keys() {
        diags.extend(validate_component(project, id));
    }
    for id in project.screens.keys() {
        diags.extend(validate_screen_with(project, id, measurer));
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

pub fn validate_screen(project: &Project, screen_id: &str) -> Vec<Diagnostic> {
    validate_screen_with(project, screen_id, &EstimateMeasurer)
}

pub fn validate_screen_with(
    project: &Project,
    screen_id: &str,
    measurer: &dyn TextMeasurer,
) -> Vec<Diagnostic> {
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
    if let Some(src) = screen.code.as_ref().and_then(|c| c.source.as_deref()) {
        check_code_source(project, src, file, None, &mut diags);
    }
    let mut ids = HashSet::new();
    for n in &screen.children {
        check_node(n, false, file, &mut ids, &mut diags);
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
    if let Some((resolved, resolve_diags)) = resolve_screen_with(project, screen_id, measurer) {
        diags.extend(resolve_diags);
        diags.extend(a11y::check_screen(&resolved, &project.manifest.rules));
    }
    diags.extend(breakpoints::check_screen(project, screen, file));

    // Each breakpoint is a layout of its own: check it the same way, and
    // report only what the base design does not already show.
    let rules = &project.manifest.rules;
    let base: Vec<Diagnostic> = diags.clone();
    for name in screen.breakpoints.keys() {
        let Ok((resolved, resolve_diags)) =
            resolve_screen_at(project, screen_id, Some(name), measurer)
        else {
            continue; // not in the design system; reported above
        };
        let mut found = Vec::new();
        if let Ok((at, _)) = breakpoints::screen_at(project, screen_id, Some(name)) {
            let mut ids = HashSet::new();
            for n in &at.screen.children {
                check_node(n, false, file, &mut ids, &mut found);
            }
        }
        found.extend(resolve_diags);
        found.extend(a11y::check_screen(&resolved, rules));
        for mut d in found {
            if base.iter().any(|b| same_problem(b, &d)) {
                continue;
            }
            d.breakpoint.get_or_insert_with(|| name.clone());
            diags.push(d);
        }
    }
    dedupe(diags)
}

/// The same problem, wherever it was found.
fn same_problem(a: &Diagnostic, b: &Diagnostic) -> bool {
    a.severity == b.severity
        && a.code == b.code
        && a.message == b.message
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
    check_node(&comp.root, true, file, &mut ids, &mut diags);

    for (name, def) in &comp.props {
        if def.kind == PropType::Enum && def.options.is_empty() {
            diags.push(
                Diagnostic::error("bad-prop", format!("enum prop `{name}` needs `options`"))
                    .in_file(file),
            );
        }
    }
    for (prop, by_value) in &comp.variants {
        match comp.props.get(prop) {
            Some(def) if def.kind == PropType::Enum => {
                for value in by_value.keys() {
                    if !def.options.contains(value) {
                        diags.push(
                            Diagnostic::error(
                                "variant",
                                format!(
                                    "variant `{prop}={value}` is not one of the prop's options"
                                ),
                            )
                            .in_file(file),
                        );
                    }
                    for node_id in by_value[value].keys() {
                        if !ids.contains(node_id.as_str()) {
                            diags.push(
                                Diagnostic::error(
                                    "variant",
                                    format!(
                                        "variant `{prop}={value}` patches unknown node `{node_id}`"
                                    ),
                                )
                                .in_file(file),
                            );
                        }
                    }
                }
            }
            _ => diags.push(
                Diagnostic::error(
                    "variant",
                    format!("variants must be keyed by an enum prop; `{prop}` is not one"),
                )
                .in_file(file),
            ),
        }
    }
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
        if let Some(src) = &binding.source {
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

/// `in_layout`: the parent is an auto layout frame (component roots count, since
/// the instance may be placed in one).
fn check_node<'a>(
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
    if !node.children.is_empty() && node.kind != NodeType::Frame {
        diags.push(err("children", "only frames can have children".into()));
    }
    if let Some(o) = node.opacity
        && !(0.0..=1.0).contains(&o)
    {
        diags.push(err("bad-value", "`opacity` must be between 0 and 1".into()));
    }
    if node.props.is_some() && node.kind != NodeType::Instance {
        diags.push(err("bad-field", "`props` only applies to instances".into()));
    }
    for c in &node.children {
        check_node(c, node.layout.is_some(), file, ids, diags);
    }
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
