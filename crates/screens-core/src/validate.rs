//! Whole-project validation: file structure, design-system rules, code links
//! and accessibility. This is the gate every write from the app, CLI or an
//! agent goes through.

use crate::a11y;
use crate::breakpoints;
use crate::diagnostic::Diagnostic;
use crate::edit::{self, EditError};
use crate::model::*;
use crate::modes;
use crate::path::PathData;
use crate::project::Project;
use crate::resolve::{
    EstimateMeasurer, ResolvedNode, ResolvedScreen, TextMeasurer, resolve_screen_in,
};
use std::collections::{BTreeSet, HashSet};

/// Validates with estimated text metrics. Pass a renderer's measurer to
/// [`validate_project_with`] for exact layout.
pub fn validate_project(project: &Project) -> Vec<Diagnostic> {
    validate_project_with(project, &EstimateMeasurer)
}

pub fn validate_project_with(project: &Project, measurer: &dyn TextMeasurer) -> Vec<Diagnostic> {
    let mut diags = project.load_diagnostics.clone();
    diags.extend(validate_manifest(project));
    diags.extend(modes::check(project));
    diags.extend(check_scopes(project));
    diags.extend(project.strings.check());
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
    if let Some(explored) = &screen.explores {
        if loaded.area() == Area::Production {
            let message = "only a screen in `explorations/` can have `explores`";
            diags.push(Diagnostic::error("explores", message).in_file(file));
        } else if !project.is_production(explored) {
            let message =
                format!("`explores` names `{explored}`, which is not a production screen");
            diags.push(Diagnostic::warning("explores", message).in_file(file));
        }
    }
    if let Some(src) = screen.code.as_ref().and_then(|c| c.source.as_deref()) {
        check_code_source(project, src, file, None, &mut diags);
    }
    let mut ids = HashSet::new();
    for n in &screen.children {
        check_node(project, n, false, file, &mut ids, &mut diags);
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
    diags.extend(check_layout(project, screen_id, None, measurer).unwrap_or_default());
    diags.extend(breakpoints::check_screen(project, screen, file));

    // Each breakpoint is a layout of its own: check it the same way, and
    // report only what the base design does not already show.
    let base: Vec<Diagnostic> = diags.clone();
    for name in screen.breakpoints.keys() {
        let Some(checked) = check_layout(project, screen_id, Some(name), measurer) else {
            continue; // not in the design system; reported above
        };
        let mut found = Vec::new();
        if let Ok((at, _)) = breakpoints::screen_at(project, screen_id, Some(name)) {
            let mut ids = HashSet::new();
            for n in &at.screen.children {
                check_node(project, n, false, file, &mut ids, &mut found);
            }
        }
        found.extend(checked);
        for mut d in found {
            if base
                .iter()
                .any(|b| same_problem(b, &d) && b.modes == d.modes)
            {
                continue;
            }
            d.breakpoint.get_or_insert_with(|| name.clone());
            diags.push(d);
        }
    }
    dedupe(diags)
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

/// Checks one layout as it is drawn: in the modes it is set to, and then once
/// in every other mode of each collection, one collection at a time. Every
/// combination would be a product of all the modes; this is their sum.
/// `None` when the design system does not have the breakpoint.
fn check_layout(
    project: &Project,
    screen_id: &str,
    breakpoint: Option<&str>,
    measurer: &dyn TextMeasurer,
) -> Option<Vec<Diagnostic>> {
    let check = |preview: &Modes| {
        let (resolved, mut found) =
            resolve_screen_in(project, screen_id, breakpoint, preview, measurer).ok()?;
        found.extend(a11y::check_screen_in(project, &resolved));
        found.extend(check_fonts(project, &resolved, measurer));
        Some((resolved, found))
    };
    let (screen, mut found) = check(&Modes::new())?;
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
        .map(|t| t.font_family.as_str())
        .collect();
    families
        .into_iter()
        .filter(|f| !GENERIC_FONTS.contains(f) && !measurer.has_font(f))
        .map(|f| {
            Diagnostic::warning(
                "font-missing",
                format!(
                    "the font `{f}` is not in the project's `assets/` folder or installed on this computer, so its text is shown in another font"
                ),
            )
            .in_file(file.unwrap_or_default())
        })
        .collect()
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
    if !by_token.contains(&d.code.as_str()) {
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
    check_node(project, &comp.root, true, file, &mut ids, &mut diags);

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
    if !node.children.is_empty() && node.kind != NodeType::Frame {
        diags.push(err("children", "only frames can have children".into()));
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
    if node.props.is_some() && node.kind != NodeType::Instance {
        diags.push(err("bad-field", "`props` only applies to instances".into()));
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
        check_node(project, c, node.layout.is_some(), file, ids, diags);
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
