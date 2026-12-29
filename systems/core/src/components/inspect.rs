//! Library-local inspection. Collect references before following forwarded image props.
use super::{
    Component, Contract, Definition, Files, NodeOverrides, PropType, PublicComponent, Variants,
    Version, parse, read_files,
};
use crate::{
    edit::plan,
    modes::{ModeSystem, Modes},
    tokens::token_ref,
};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use serde_json::{Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

type Names = BTreeSet<String>;
type Fields = Map<String, Value>;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Inspection {
    pub components: BTreeMap<String, Entry>,
    pub fonts: Names,
    pub diagnostics: Vec<Finding>,
    pub valid: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub file: String,
    pub definition: Component,
    pub uses: Names,
    pub dependencies: Names,
    pub used_by: Names,
    pub image_props: Names,
    pub references: Vec<Reference>,
}

#[derive(Debug, Serialize)]
pub struct Reference {
    pub field: String,
    pub kind: &'static str,
    pub value: String,
}

#[derive(Debug, Serialize)]
pub struct Finding {
    pub component: String,
    pub field: String,
    pub code: &'static str,
    pub message: String,
    pub severity: &'static str,
}

impl Inspection {
    /// Public output excludes everything from the private inspection except declared inputs.
    pub fn contract(&self) -> Result<Contract> {
        if let Some(d) = self.diagnostics.iter().find(|d| d.severity == "error") {
            anyhow::bail!("{} {}: {}", d.component, d.field, d.message);
        }
        let mut components = BTreeMap::new();
        for (id, entry) in &self.components {
            components.insert(
                id.clone(),
                PublicComponent::project(&entry.definition, &entry.image_props)?,
            );
        }
        Ok(Contract {
            version: Version::V1,
            components,
        })
    }
}

#[derive(Default)]
struct Scan {
    nodes: BTreeMap<String, String>,
    instances: BTreeMap<String, String>,
    locations: BTreeMap<String, String>,
    uses: Names,
    images: Names,
    references: Vec<Reference>,
    // Location, nested component, prop, value. Include patches as well as base instances.
    passed: Vec<(String, String, String, Value)>,
    issues: Vec<Finding>,
}

impl Scan {
    fn issue(&mut self, field: &str, code: &'static str, message: impl Into<String>) {
        self.issues.push(Finding {
            component: String::new(),
            field: field.into(),
            code,
            message: message.into(),
            severity: if code == "consumer-input" {
                "consumer"
            } else {
                "error"
            },
        });
    }

    fn reference(&mut self, field: &str, kind: &'static str, value: &str) {
        self.references.push(Reference {
            field: field.into(),
            kind,
            value: value.into(),
        });
    }

    fn node(&mut self, node: &Fields, path: &str, defs: &BTreeMap<String, Definition>) {
        let id = node.get("id").and_then(Value::as_str).unwrap_or("");
        let kind = node.get("type").and_then(Value::as_str).unwrap_or("");
        if id.trim().is_empty()
            || id.contains('/')
            || self.nodes.insert(id.into(), kind.into()).is_some()
        {
            self.issue(
                path,
                "node-id",
                format!("invalid or duplicate node id {id}"),
            );
        }
        self.locations.insert(id.to_owned(), path.to_owned());
        if !matches!(
            kind,
            "frame" | "image" | "text" | "instance" | "path" | "rect" | "ellipse"
        ) {
            self.issue(path, "node-type", format!("unknown layer type {kind}"));
        }
        if kind == "image" && node.get("src").is_none_or(Value::is_null) {
            self.issue(&format!("{path}.src"), "image", "missing image source");
        }
        if kind == "instance" {
            let child = node.get("component").and_then(Value::as_str).unwrap_or("");
            if let Some(def) = defs.get(child) {
                let props = node.get("props").and_then(Value::as_object);
                for issue in def.component.check_props(props) {
                    // Forwarded inputs are substituted by the consumer at resolution.
                    if issue.code == "bad-prop"
                        && props
                            .and_then(|p| p.get(&issue.prop))
                            .and_then(Value::as_str)
                            .and_then(token_ref)
                            .is_some()
                    {
                        continue;
                    }
                    self.issue(
                        &format!("{path}.props.{}", issue.prop),
                        issue.code,
                        issue.message,
                    );
                }
            }
            self.instances.insert(id.into(), child.into());
            self.uses.insert(child.into());
            self.reference(&format!("{path}.component"), "component", child);
        }
        self.fields(id, node, path);
        if let Some(children) = node.get("children") {
            if let Some(children) = children.as_array() {
                for (i, child) in children.iter().enumerate() {
                    let field = format!("{path}.children[{i}]");
                    if let Some(object) = child.as_object() {
                        self.node(object, &field, defs)
                    } else {
                        self.issue(&field, "node", "expected a layer object")
                    }
                }
            } else {
                self.issue(path, "node", "expected an array of children")
            }
        }
    }

    fn fields(&mut self, id: &str, fields: &Fields, path: &str) {
        for (key, v) in fields {
            let field = format!("{path}.{key}");
            match key.as_str() {
                "children" => continue,
                "src" if !v.is_null() => self.image(&field, v),
                "props" if self.instances.contains_key(id) => {
                    let child = self.instances[id].clone();
                    if let Some(props) = v.as_object() {
                        for (name, value) in props {
                            self.passed.push((
                                format!("{field}.{name}"),
                                child.clone(),
                                name.clone(),
                                value.clone(),
                            ));
                        }
                    } else {
                        self.issue(&field, "bad-prop", "expected a props object")
                    }
                }
                _ => self.tokens(&field, v),
            }
        }
    }

    fn tokens(&mut self, path: &str, v: &Value) {
        match v {
            Value::String(s) => {
                if let Some(key) = token_ref(s) {
                    self.reference(
                        path,
                        if key.starts_with("props.") {
                            "prop"
                        } else {
                            "token"
                        },
                        key,
                    );
                }
            }
            Value::Object(obj) => {
                for (k, value) in obj {
                    self.tokens(&format!("{path}.{k}"), value);
                }
            }
            Value::Array(items) => {
                for (i, value) in items.iter().enumerate() {
                    self.tokens(&format!("{path}[{i}]"), value);
                }
            }
            _ => {}
        }
    }

    fn image(&mut self, path: &str, v: &Value) {
        let Some(src) = v.as_str() else {
            self.issue(path, "image", "expected an image path");
            return;
        };
        if let Some(key) = token_ref(src) {
            if let Some(name) = key.strip_prefix("props.") {
                self.images.insert(name.into());
                self.reference(path, "prop", key);
            } else {
                self.reference(path, "image-token", key)
            }
        } else {
            self.reference(path, "image", src)
        }
    }

    fn patches(&mut self, path: &str, overrides: &NodeOverrides) {
        for (id, fields) in overrides {
            let field = format!("{path}.{id}");
            if !self.nodes.contains_key(id) {
                self.issue(&field, "patch-target", "unknown layer")
            }
            self.fields(id, fields, &field);
        }
    }

    fn variants(&mut self, c: &Component, path: &str, variants: &Variants) {
        for (axis, values) in variants {
            let prop = c.props.get(axis).filter(|p| p.kind == PropType::Enum);
            if prop.is_none() {
                self.issue(path, "variant", format!("{axis} must name an enum prop"))
            }
            for (choice, patch) in values {
                let field = format!("{path}.{axis}.{choice}");
                if !prop.is_some_and(|p| p.options.contains(choice)) {
                    self.issue(&field, "variant", "unknown enum choice")
                }
                self.patches(&field, patch);
            }
        }
    }

    fn collect(c: &Component, defs: &BTreeMap<String, Definition>) -> Self {
        let mut scan = Self::default();
        if c.id.contains(['/', '\\']) || c.id.trim() != c.id {
            scan.issue("id", "component-id", "invalid component id");
        }
        scan.node(&c.root, "root", defs);
        scan.variants(c, "variants", &c.variants);
        for (name, state) in &c.states {
            if name
                .split('+')
                .any(|part| part.trim().is_empty() || part == "default")
            {
                scan.issue(
                    &format!("states.{name}"),
                    "state-name",
                    "invalid state name",
                );
            }
            scan.patches(&format!("states.{name}.overrides"), &state.overrides);
            scan.variants(c, &format!("states.{name}.variants"), &state.variants);
        }
        for (name, p) in &c.props {
            let unique: BTreeSet<_> = p.options.iter().collect();
            if name.trim().is_empty()
                || unique.len() != p.options.len()
                || p.options.iter().any(|s| s.trim().is_empty())
                || (p.kind != PropType::Enum && !p.options.is_empty())
            {
                scan.issue(
                    &format!("props.{name}"),
                    "bad-prop",
                    "invalid name or enum choices",
                );
            }
        }
        let mut frames = BTreeSet::new();
        for (name, s) in &c.slots {
            if name.is_empty()
                || name.contains([' ', '/'])
                || s.max == Some(0)
                || !frames.insert(&s.node)
                || !scan.nodes.get(&s.node).is_some_and(|k| k == "frame")
            {
                scan.issue(
                    &format!("slots.{name}"),
                    "slot",
                    "expected a named slot on a unique frame with a positive maximum",
                );
            }
            if let Some(path) = scan.locations.get(&s.node) {
                let nested = c.slots.values().any(|other| {
                    scan.locations.get(&other.node).is_some_and(|parent| {
                        path.strip_prefix(parent)
                            .is_some_and(|tail| tail.starts_with(".children["))
                    })
                });
                if nested {
                    scan.issue(
                        &format!("slots.{name}"),
                        "slot",
                        "slot inside another slot's default content",
                    );
                }
            }
            for allowed in &s.allow {
                if !defs.contains_key(allowed) {
                    scan.issue(&format!("slots.{name}.allow"), "unknown-component", allowed)
                }
            }
        }
        scan
    }
}

// Discover only real files below assets/. Never follow links into a consumer checkout.
fn inventory(root: &Path, dir: &Path, files: &mut Names) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            inventory(root, &entry.path(), files)?;
        } else if kind.is_file() {
            files.insert(crate::paths::rel(root, &entry.path()));
        }
    }
    Ok(())
}

fn directory(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(m) => {
            ensure!(m.is_dir(), "expected local directory {}", path.display());
            Ok(true)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

/// What inspection reads from a library, so that a proposed library can be
/// checked in memory before it is written.
#[derive(Clone)]
pub(super) struct Sources {
    pub components: Files,
    /// Files directly in tokens/, or none without that folder.
    pub tokens: Option<Files>,
    /// Paths of the files below assets/.
    pub assets: Names,
}

impl Sources {
    pub fn load(root: &Path) -> Result<Self> {
        let has_components = directory(&root.join("components"))?;
        let has_tokens = directory(&root.join("tokens"))?;
        ensure!(
            has_components || has_tokens,
            "expected components/ or tokens/"
        );
        let components = if has_components {
            read_files(root)?
        } else {
            Files::new()
        };
        let mut assets = Names::new();
        let dir = root.join("assets");
        if directory(&dir)? {
            inventory(root, &dir, &mut assets)?;
        }
        let tokens = has_tokens.then(|| plan::snapshot(root)).transpose()?;
        Ok(Self {
            components,
            tokens,
            assets,
        })
    }

    pub fn system(&self) -> Result<ModeSystem> {
        let Some(tokens) = &self.tokens else {
            return Ok(ModeSystem::default());
        };
        let mut docs = BTreeMap::new();
        for (file, bytes) in tokens {
            let value =
                serde_json::from_slice(bytes).with_context(|| file.display().to_string())?;
            docs.insert(file.clone(), value);
        }
        plan::resolve(&docs, &BTreeSet::new()).map_err(anyhow::Error::msg)
    }
}

fn reachable(scans: &BTreeMap<String, Scan>, id: &str) -> Names {
    let mut pending: Vec<_> = scans[id].uses.iter().collect();
    let mut seen = Names::new();
    while let Some(next) = pending.pop() {
        if seen.insert(next.clone())
            && let Some(scan) = scans.get(next)
        {
            pending.extend(&scan.uses);
        }
    }
    seen
}

// Prop values can pass through several nested instances before reaching src.
fn forwarded(scans: &BTreeMap<String, Scan>) -> BTreeMap<String, Names> {
    let mut images: BTreeMap<_, _> = scans
        .iter()
        .map(|(id, s)| (id.clone(), s.images.clone()))
        .collect();
    loop {
        let mut changed = false;
        for (id, s) in scans {
            for (_, child, key, v) in &s.passed {
                if images.get(child).is_some_and(|set| set.contains(key))
                    && let Some(name) = v
                        .as_str()
                        .and_then(token_ref)
                        .and_then(|s| s.strip_prefix("props."))
                {
                    changed |= images.get_mut(id).unwrap().insert(name.into());
                }
            }
        }
        if !changed {
            return images;
        }
    }
}

fn check_file(scan: &mut Scan, files: &Names, field: &str, path: &str) {
    if !files.contains(path) {
        scan.issue(
            field,
            "image-missing",
            format!("expected a local asset at {path}"),
        );
    }
}

fn check_references(
    scan: &mut Scan,
    defs: &BTreeMap<String, Definition>,
    c: &Component,
    files: &Names,
    system: &ModeSystem,
    modes: &[Modes],
) {
    let references = std::mem::take(&mut scan.references);
    for r in &references {
        let name = &r.value;
        match r.kind {
            "component" if !defs.contains_key(name) => {
                scan.issue(&r.field, "unknown-component", name)
            }
            "prop" if !c.props.contains_key(&name["props.".len()..]) => {
                scan.issue(&r.field, "unknown-prop", name)
            }
            "image" => check_file(scan, files, &r.field, name),
            "token" | "image-token" => {
                if name.starts_with("strings.") {
                    scan.issue(&r.field, "consumer-input", name);
                    continue;
                }
                let mut paths = Names::new();
                let mut missing = false;
                for choice in modes {
                    let tokens = system.tokens(choice);
                    if tokens.get(name).is_none() {
                        missing = true;
                        continue;
                    }
                    if r.kind == "image-token" {
                        match tokens.image(name) {
                            Ok((path, _)) => {
                                paths.insert(path);
                            }
                            Err(e) => {
                                scan.issue(&r.field, "image-token", e.to_string());
                                break;
                            }
                        }
                    } else if let Err(e) = tokens.resolve(name) {
                        scan.issue(&r.field, "token", e.to_string());
                        break;
                    }
                }
                if missing {
                    scan.issue(
                        &r.field,
                        "consumer-input",
                        format!("unresolved token {name} in one or more modes"),
                    )
                }
                for path in paths {
                    check_file(scan, files, &r.field, &path);
                    scan.reference(&r.field, "image", &path);
                }
            }
            _ => {}
        }
    }
    scan.references.extend(references);
}

/// Inspect the library only. Project strings and unresolved project tokens are
/// reported as consumer inputs and never looked up in a sibling directory.
pub fn inspect(root: &Path) -> Result<Inspection> {
    examine(&Sources::load(root)?)
}

pub(super) fn examine(sources: &Sources) -> Result<Inspection> {
    let defs = parse(&sources.components)?;
    let files = &sources.assets;
    let fonts = files
        .iter()
        .filter(|p| {
            p.rsplit_once('.').is_some_and(|(_, ext)| {
                matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "ttf" | "otf" | "ttc" | "otc"
                )
            })
        })
        .cloned()
        .collect();
    let system = sources.system()?;
    let modes = plan::combinations(&system).map_err(anyhow::Error::msg)?;
    let scans: BTreeMap<_, _> = defs
        .iter()
        .map(|(id, d)| (id.clone(), Scan::collect(&d.component, &defs)))
        .collect();
    let images = forwarded(&scans);
    let dependencies: BTreeMap<_, _> = scans
        .keys()
        .map(|id| (id.clone(), reachable(&scans, id)))
        .collect();
    let mut components = BTreeMap::new();
    let mut diagnostics = Vec::new();
    for (id, mut scan) in scans {
        let d = &defs[&id];
        let c = &d.component;
        let image_props = &images[&id];
        if dependencies[&id].contains(&id) {
            scan.issue("root", "component-cycle", "recursive component use")
        }
        for (field, child, key, v) in std::mem::take(&mut scan.passed) {
            if (field.starts_with("variants.") || field.starts_with("states."))
                && let Some(def) = defs.get(&child)
            {
                match def.component.props.get(&key) {
                    None => {
                        scan.issue(&field, "unknown-prop", format!("{child} has no prop {key}"))
                    }
                    Some(prop)
                        if !v.is_null()
                            && v.as_str().and_then(token_ref).is_none()
                            && !prop.accepts(&v) =>
                    {
                        scan.issue(
                            &field,
                            "bad-prop",
                            format!("invalid value for {child}.{key}"),
                        )
                    }
                    _ => {}
                }
            }
            if images.get(&child).is_some_and(|set| set.contains(&key)) {
                scan.image(&field, &v)
            } else {
                scan.tokens(&field, &v)
            }
        }
        for (name, prop) in &c.props {
            let field = format!("props.{name}.default");
            if image_props.contains(name) {
                if prop.kind != PropType::String {
                    scan.issue(&field, "bad-prop", "image input must be a string")
                }
                if let Some(v) = &prop.default {
                    scan.image(&field, v)
                }
            } else if let Some(v) = &prop.default {
                scan.tokens(&field, v)
            }
        }
        check_references(&mut scan, &defs, c, files, &system, &modes);
        if let Err(e) = PublicComponent::project(c, image_props) {
            scan.issue("code", "code-binding", e.to_string())
        }
        for mut issue in scan.issues {
            issue.component = id.clone();
            diagnostics.push(issue);
        }
        let used_by = dependencies
            .iter()
            .filter(|(_, deps)| deps.contains(&id))
            .map(|(owner, _)| owner.clone())
            .collect();
        components.insert(
            id.clone(),
            Entry {
                file: crate::paths::rel(Path::new(""), &d.file),
                definition: c.clone(),
                uses: scan.uses,
                dependencies: dependencies[&id].clone(),
                used_by,
                image_props: image_props.clone(),
                references: scan.references,
            },
        );
    }
    let valid = !diagnostics.iter().any(|d| d.severity == "error");
    Ok(Inspection {
        components,
        fonts,
        diagnostics,
        valid,
    })
}
