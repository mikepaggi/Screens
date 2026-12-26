//! Writes a new project. It is built and checked in a temporary folder on the
//! same disk and then moved into place, so a project is there whole or not at
//! all.

use super::scan::read_text;
use super::themes::light_files;
use super::{Content, Limits, Setup, SetupError, TokenSource, starter};
use crate::breakpoints::{self, Breakpoint, DEFAULT_GROUP, system_breakpoints};
use crate::diagnostic::Diagnostic;
use crate::edit;
use crate::model::{ColorValue, FORMAT_VERSION, Manifest, Node, NumValue, Role, Rules, Severity};
use crate::project::{
    ASSETS_DIR, DESIGN_DIRS, MANIFEST_FILE, Project, ProjectError, to_canonical_json,
};
use crate::resolve::{EstimateMeasurer, TextMeasurer};
use crate::tokens::ROOT;
use crate::validate::validate_project_with;
use crate::{Screen, import};
use serde::Serialize;
use serde_json::{Map, Value as Json, json};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Id of the first screen when it is not one of the starter screens. Theirs
/// is `home` too.
const FIRST_SCREEN: &str = "home";

/// Every folder a project can have. One left over from something else would
/// become part of the new project.
fn project_dirs() -> impl Iterator<Item = &'static str> {
    DESIGN_DIRS.iter().copied().chain([ASSETS_DIR])
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Created {
    pub folder: PathBuf,
    /// The screen to open first.
    pub screen: String,
    /// Declarations in imported files that could not be converted.
    pub skipped: Vec<String>,
    /// Warnings from validating the project. It has no errors.
    pub diagnostics: Vec<Diagnostic>,
}

/// What a new project in `folder` would replace, by name. [`create`] refuses to
/// when there is anything. `.` stands for a folder that is a file or a broken
/// link itself.
pub fn in_the_way(folder: &Path) -> Vec<String> {
    let taken = |path: &Path| path.symlink_metadata().is_ok();
    if taken(folder) && !folder.is_dir() {
        return vec![".".to_owned()];
    }
    std::iter::once(MANIFEST_FILE)
        .chain(project_dirs())
        .filter(|name| taken(&folder.join(name)))
        .map(str::to_owned)
        .collect()
}

/// Creates the project, measuring text with estimates. Pass a renderer's
/// measurer to [`create_with`] to check it with real fonts.
pub fn create(setup: &Setup) -> Result<Created, SetupError> {
    create_with(setup, &EstimateMeasurer)
}

/// Creates the project a person confirmed. Fails, leaving everything as it was,
/// if a value can't be used, something is in the way, or the project would have
/// errors.
pub fn create_with(setup: &Setup, measurer: &dyn TextMeasurer) -> Result<Created, SetupError> {
    check(setup)?;
    let folder = std::path::absolute(&setup.folder).map_err(SetupError::at(&setup.folder))?;
    let folder = crate::modes::tidy(&folder);
    let names = in_the_way(&folder);
    if !names.is_empty() {
        return Err(SetupError::InTheWay { folder, names });
    }
    // A folder that is there may be the only place that can be written to.
    let exists = folder.is_dir();
    let beside = match folder.parent() {
        Some(parent) if !exists => parent,
        _ => &folder,
    };
    let mut parents = NewFolders::create(beside)?;
    let temp = tempfile::Builder::new()
        .prefix(".screens-setup-")
        .tempdir_in(beside)
        .map_err(SetupError::at(beside))?;
    // Temporary folders are private to the user; the project should not be.
    let staged = temp.path().join("project");
    std::fs::create_dir(&staged).map_err(SetupError::at(&staged))?;

    let skipped = write(setup, &staged)?;
    let project = open(&staged)?;
    let (errors, diagnostics): (Vec<_>, Vec<_>) = validate_project_with(&project, measurer)
        .into_iter()
        .partition(|d| d.severity == Severity::Error);
    if !errors.is_empty() {
        return Err(SetupError::Check(errors));
    }
    if exists {
        move_into(&staged, &folder)?;
    } else {
        std::fs::rename(&staged, &folder).map_err(SetupError::at(&folder))?;
    }
    parents.keep();
    Ok(Created {
        folder,
        screen: FIRST_SCREEN.to_owned(),
        skipped,
        diagnostics,
    })
}

fn check(setup: &Setup) -> Result<(), SetupError> {
    let positive = |field, v: f64| match v.is_finite() && v > 0.0 {
        true => Ok(()),
        false => Err(SetupError::invalid(field, "must be a positive number")),
    };
    if setup.name.trim().is_empty() {
        return Err(SetupError::invalid("name", "is empty"));
    }
    if setup.folder.as_os_str().is_empty() {
        return Err(SetupError::invalid("folder", "is empty"));
    }
    positive("screen", setup.screen.width)?;
    positive("screen", setup.screen.height)?;
    positive("minTouchTarget", setup.min_touch_target)?;
    let mut names = BTreeSet::new();
    for b in &setup.breakpoints {
        positive("breakpoints", b.min_width)?;
        if b.name.trim().is_empty() || b.name.starts_with('$') || b.name.contains(['.', '{', '}']) {
            return Err(SetupError::invalid(
                "breakpoints",
                format!("`{}` can't be a token's name", b.name),
            ));
        }
        if !names.insert(&b.name) {
            return Err(SetupError::invalid(
                "breakpoints",
                format!("`{}` is there twice", b.name),
            ));
        }
    }
    if matches!(&setup.tokens, TokenSource::Import { files } if files.is_empty()) {
        return Err(SetupError::invalid("tokens", "no files to import"));
    }
    if setup.content != Content::Blank && setup.tokens != TokenSource::Starter {
        return Err(SetupError::invalid(
            "content",
            "starter screens and templates need the starter tokens",
        ));
    }
    Ok(())
}

/// Writes the whole project to an empty folder. Returns what an import skipped.
fn write(setup: &Setup, root: &Path) -> Result<Vec<String>, SetupError> {
    let mut skipped = Vec::new();
    let mut dark = Vec::new();
    let mut rules = Rules::default();
    match &setup.tokens {
        TokenSource::Starter => {
            for (rel, contents) in starter::files(&setup.name) {
                if setup.content == Content::Starter || !rel.starts_with("screens/") {
                    write_file(&root.join(rel), &contents)?;
                }
            }
            rules = open(root)?.manifest.rules;
        }
        TokenSource::Import { files } => {
            let mut read: Vec<Read> = files
                .iter()
                .map(|f| read_file(f))
                .collect::<Result<_, _>>()?;
            // One stylesheet can refer to the variables of another.
            let every: BTreeSet<String> = read.iter().flat_map(|(_, c)| import::paths(c)).collect();
            for (source, found) in &mut read {
                if import::is_css(&source.name) {
                    import::drop_missing(found, &every);
                }
            }
            let mut themes = dark_themes(&read)?;
            for (i, file) in read.into_iter().enumerate() {
                let Some(theme) = themes.remove(&i) else {
                    continue;
                };
                skipped.extend(import_file(
                    file,
                    theme,
                    setup,
                    &root.join("tokens"),
                    &mut dark,
                )?);
            }
        }
        TokenSource::None => {}
    }
    rules.min_touch_target = setup.min_touch_target;
    let manifest = Manifest {
        format: FORMAT_VERSION.to_owned(),
        name: setup.name.trim().to_owned(),
        tokens: Vec::new(),
        libraries: Vec::new(),
        code_root: setup.code_root.clone(),
        breakpoints: None,
        screens: Vec::new(),
        source_locale: None,
        canvas: Default::default(),
        rules,
    };
    write_file(&root.join(MANIFEST_FILE), &to_canonical_json(&manifest))?;

    let mut project = open(root)?;
    let (drawn, _) = system_breakpoints(&project);
    // The starter project's links to code are examples, and would be wrong here.
    for component in project.components.values() {
        let mut component = component.doc.clone();
        component.code.clear();
        raise_targets(&mut component.root, setup.min_touch_target);
        project.save_component(&component).map_err(saving(root))?;
    }
    for template in project.templates.values() {
        let mut screen = template.doc.clone();
        fit(&mut screen, setup, &drawn);
        write_file(&root.join(&template.path), &to_canonical_json(&screen))?;
    }
    if setup.content == Content::Starter {
        let ids: Vec<String> = project.screens.keys().cloned().collect();
        for id in ids {
            let mut screen = widest_within(&project, &id, setup.screen.width);
            fit(&mut screen, setup, &drawn);
            edit::write_screen(&mut project, screen).map_err(editing)?;
        }
    } else {
        let template = match &setup.content {
            Content::Template { id } => Some(id.as_str()),
            _ => None,
        };
        let mut screen = edit::screen_from_template(
            &project,
            template,
            FIRST_SCREEN,
            "Home",
            Some(setup.screen.width),
            Some(setup.screen.height),
        )
        .map_err(editing)?;
        if template.is_none() && setup.tokens == TokenSource::Starter {
            screen.fill = Some(ColorValue("{color.surface.default}".to_owned()));
        }
        edit::write_screen(&mut project, screen).map_err(editing)?;
    }
    set_breakpoints(setup, root)?;
    // Last, as the resolver file this makes lists every token file there is.
    for (stem, doc, from) in dark {
        let added = import::add_dark(root, &stem, &doc, from, true)
            .map_err(|e| SetupError::invalid("tokens", e.to_string()))?;
        skipped.extend(added.err().map(|reason| format!("{stem}: {reason}")));
    }
    Ok(skipped)
}

/// A starter screen as it is designed for a width: its widest layout that fits
/// becomes the base design.
fn widest_within(project: &Project, id: &str, width: f64) -> Screen {
    let base = &project.screens[id].doc;
    let fits = system_breakpoints(project)
        .0
        .into_iter()
        .rfind(|b| b.min_width <= width && base.breakpoints.contains_key(&b.name));
    match fits.and_then(|b| breakpoints::screen_at(project, id, Some(&b.name)).ok()) {
        Some((at, _)) => at.screen,
        None => base.clone(),
    }
}

/// Makes controls with a fixed height at least as tall as the setup's smallest
/// target. The starter's are drawn for 44 points, and Android asks for 48.
fn raise_targets(node: &mut Node, min: f64) {
    if node
        .a11y
        .as_ref()
        .and_then(|a| a.role)
        .is_some_and(Role::is_interactive)
        && let Some(NumValue::Num(height)) = &mut node.height
    {
        *height = height.max(min);
    }
    for child in &mut node.children {
        raise_targets(child, min);
    }
}

/// Fits a starter screen or template to the setup: its size, and only the
/// breakpoints it was drawn for (`drawn`) that the design system keeps.
fn fit(screen: &mut Screen, setup: &Setup, drawn: &[Breakpoint]) {
    screen.code = None;
    edit::resize_screen(screen, setup.screen.width, setup.screen.height);
    let kept = |b: &Breakpoint| {
        b.min_width > setup.screen.width
            && setup
                .breakpoints
                .iter()
                .any(|s| s.name == b.name && s.min_width == b.min_width)
    };
    screen
        .breakpoints
        .retain(|name, _| drawn.iter().any(|b| b.name == *name && kept(b)));
}

/// A token file, and what is in it.
type Read = (import::Source, import::Converted);

fn read_file(file: &Path) -> Result<Read, SetupError> {
    let name = file
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("imported");
    let text = read_text(file, Limits::default().file_bytes)
        .map_err(|reason| SetupError::invalid("tokens", format!("{}: {reason}", file.display())))?;
    let found =
        import::convert(name, &text).map_err(|e| SetupError::invalid("tokens", e.to_string()))?;
    let source = import::Source {
        name: name.to_owned(),
        text,
        path: Some(file.to_owned()),
        dark: false,
    };
    Ok((source, found))
}

/// The dark theme that files of their own give the tokens of another one.
#[derive(Default)]
struct DarkTheme {
    files: Vec<import::Source>,
    found: import::DarkValues,
}

/// By the place of each file that isn't a dark theme itself, the one it has.
fn dark_themes(read: &[Read]) -> Result<BTreeMap<usize, DarkTheme>, SetupError> {
    let paths: Vec<BTreeSet<String>> = read.iter().map(|(_, c)| import::paths(c)).collect();
    let name = |s: &import::Source| {
        let path = s.path.as_deref().unwrap_or(Path::new(&s.name));
        path.to_string_lossy().replace('\\', "/")
    };
    let names = read.iter().zip(&paths).map(|((s, _), p)| (name(s), p));
    let light = light_files(&names.collect::<Vec<_>>());
    let is_light = |i: &usize| light[*i].is_none();
    let mut themes: BTreeMap<usize, DarkTheme> = (0..read.len())
        .filter(is_light)
        .map(|i| (i, DarkTheme::default()))
        .collect();
    for (i, to) in light.iter().enumerate() {
        if let Some(theme) = to.and_then(|to| themes.get_mut(&to)) {
            theme.files.push(read[i].0.clone());
        }
    }
    let base: Vec<&import::Converted> = (0..read.len())
        .filter(is_light)
        .map(|i| &read[i].1)
        .collect();
    for theme in themes.values_mut().filter(|t| !t.files.is_empty()) {
        theme.found = import::dark_values(&base, &theme.files)
            .map_err(|e| SetupError::invalid("tokens", e.to_string()))?;
    }
    Ok(themes)
}

/// Writes one file's tokens into the project, next to any with the same name.
/// The name and dark values of one that has any go to `dark`, with where they
/// are from.
fn import_file(
    (source, mut found): Read,
    theme: DarkTheme,
    setup: &Setup,
    dir: &Path,
    dark: &mut Vec<(String, Json, Vec<String>)>,
) -> Result<Vec<String>, SetupError> {
    // From where the project will be, not from where it is made.
    for doc in std::iter::once(&mut found.doc).chain(&mut found.dark) {
        import::record(doc, std::slice::from_ref(&source), &setup.folder);
    }
    if let Some(mut doc) = theme.found.doc {
        import::record(&mut doc, &theme.files, &setup.folder);
        (found.dark, found.dark_from) = (Some(doc), theme.found.from);
    }
    found.skipped.extend(theme.found.skipped);
    let name = &source.name;
    let stem = import::stem(name);
    let free = std::iter::once(stem.to_owned())
        .chain((2..).map(|n| format!("{stem}-{n}")))
        .find(|stem| !dir.join(format!("{stem}.tokens.json")).exists())
        .expect("some number is free");
    let path = dir.join(format!("{free}.tokens.json"));
    write_file(&path, &to_canonical_json(&found.doc))?;
    if let Some(doc) = found.dark {
        dark.push((free, doc, found.dark_from));
    }
    Ok(found
        .skipped
        .into_iter()
        .map(|reason| format!("{name}: {reason}"))
        .collect())
}

/// Makes the design system's breakpoints those of the setup. Tokens that
/// already say so stay as they are, with their descriptions and units.
fn set_breakpoints(setup: &Setup, root: &Path) -> Result<(), SetupError> {
    let project = open(root)?;
    let (system, problems) = system_breakpoints(&project);
    let wanted = |name: &str, min_width: f64| {
        setup
            .breakpoints
            .iter()
            .any(|b| b.name == name && b.min_width == min_width)
    };
    let missing: Vec<_> = setup
        .breakpoints
        .iter()
        .filter(|w| {
            !system
                .iter()
                .any(|b| b.name == w.name && b.min_width == w.min_width)
        })
        .collect();
    let defaults = system.iter().all(|b| b.default);
    let same = missing.is_empty() && system.len() == setup.breakpoints.len();
    if problems.is_empty() && (same || (defaults && setup.breakpoints.is_empty())) {
        return Ok(());
    }
    // One token replaces all the defaults, so then every one is written.
    let mut add: Vec<_> = match defaults {
        true => setup.breakpoints.iter().collect(),
        false => missing,
    };
    let prefix = format!("{DEFAULT_GROUP}.");
    let files: BTreeSet<&PathBuf> = project
        .tokens
        .tokens
        .values()
        .filter(|t| {
            t.path
                .strip_prefix(&prefix)
                .is_some_and(|name| !name.contains('.'))
        })
        .map(|t| &t.file)
        .collect();
    let keep: BTreeSet<&str> = system
        .iter()
        .filter(|b| !b.default && wanted(&b.name, b.min_width))
        .map(|b| b.name.as_str())
        .collect();
    for file in files {
        let text = std::fs::read_to_string(file).map_err(SetupError::at(file))?;
        let mut doc: Json = serde_json::from_str(&text)
            .map_err(|e| SetupError::invalid("tokens", e.to_string()))?;
        if let Some(Json::Object(group)) = doc.get_mut(DEFAULT_GROUP) {
            group.retain(|name, v| {
                name.starts_with('$') || v.get("$value").is_none() || keep.contains(name.as_str())
            });
            for b in add.drain(..) {
                let mut token = Map::new();
                if group.get("$type").is_none_or(|t| t != "dimension") {
                    token.insert("$type".into(), "dimension".into());
                }
                token.insert("$value".into(), dimension(b.min_width));
                group.insert(b.name.clone(), token.into());
            }
            if group.keys().all(|k| k.starts_with('$') && k != ROOT)
                && let Json::Object(doc) = &mut doc
            {
                doc.shift_remove(DEFAULT_GROUP);
            }
        }
        write_file(file, &to_canonical_json(&doc))?;
    }
    if !add.is_empty() {
        let mut group = Map::from_iter([("$type".to_owned(), json!("dimension"))]);
        for b in add {
            group.insert(b.name.clone(), json!({ "$value": dimension(b.min_width) }));
        }
        write_file(
            &root.join("tokens").join("breakpoints.tokens.json"),
            &to_canonical_json(&json!({ DEFAULT_GROUP: group })),
        )?;
    }
    Ok(())
}

pub(super) fn dimension(px: f64) -> Json {
    // Whole numbers without a decimal point, as people write them.
    let value = match px.fract() == 0.0 && px < 1e9 {
        true => json!(px as i64),
        false => json!(px),
    };
    json!({ "value": value, "unit": "px" })
}

fn write_file(path: &Path, contents: &str) -> Result<(), SetupError> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(SetupError::at(dir))?;
    }
    std::fs::write(path, contents).map_err(SetupError::at(path))
}

fn open(root: &Path) -> Result<Project, SetupError> {
    Project::open(root).map_err(saving(root))
}

fn saving(root: &Path) -> impl Fn(ProjectError) -> SetupError {
    move |e| match e {
        ProjectError::Io(e) => SetupError::at(root)(e),
        e => SetupError::Check(vec![Diagnostic::error("parse", e.to_string())]),
    }
}

fn editing(e: edit::EditError) -> SetupError {
    match e {
        edit::EditError::Invalid { reason, .. } => SetupError::invalid("content", reason),
        e => SetupError::Check(vec![Diagnostic::error("parse", e.to_string())]),
    }
}

/// Moves a finished project into a folder that is already there. The manifest
/// goes last, since it is what makes the folder a project. If anything fails,
/// what was moved is taken out again.
fn move_into(staged: &Path, folder: &Path) -> Result<(), SetupError> {
    let mut moved = Vec::new();
    let result = (|| {
        for name in project_dirs() {
            let (from, to) = (staged.join(name), folder.join(name));
            if from.exists() {
                // A folder never replaces a file, or a folder with files in it.
                std::fs::rename(&from, &to).map_err(SetupError::at(&to))?;
                moved.push((from, to));
            }
        }
        let (from, to) = (staged.join(MANIFEST_FILE), folder.join(MANIFEST_FILE));
        let contents = std::fs::read(&from).map_err(SetupError::at(&from))?;
        // Fails if one appeared since the check.
        let mut file = std::fs::File::create_new(&to).map_err(SetupError::at(&to))?;
        file.write_all(&contents).map_err(|e| {
            let _ = std::fs::remove_file(&to);
            SetupError::at(&to)(e)
        })
    })();
    if result.is_err() {
        for (from, to) in moved {
            let _ = std::fs::rename(to, from);
        }
    }
    result
}

/// Folders made on the way to the project's, removed again unless kept.
struct NewFolders(Vec<PathBuf>);

impl NewFolders {
    fn create(dir: &Path) -> Result<Self, SetupError> {
        let missing: Vec<&Path> = dir.ancestors().take_while(|d| !d.exists()).collect();
        let mut made = NewFolders(Vec::new());
        for dir in missing.into_iter().rev() {
            std::fs::create_dir(dir).map_err(SetupError::at(dir))?;
            made.0.push(dir.to_owned());
        }
        Ok(made)
    }

    fn keep(&mut self) {
        self.0.clear();
    }
}

impl Drop for NewFolders {
    fn drop(&mut self) {
        for dir in self.0.iter().rev() {
            // Only if empty, so nothing of anyone else's goes with it.
            let _ = std::fs::remove_dir(dir);
        }
    }
}
