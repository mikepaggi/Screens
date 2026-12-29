//! Preview and apply whole component definitions and local images.
use super::{
    Comparison, Files, ImageInfo,
    image::{hex, identify},
    inspect::{Inspection, Sources, examine},
};
use crate::edit::{plan, validate};
use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

/// One proposed file. Bytes are saved as given.
pub enum Edit<'a> {
    /// A definition. Its `id` decides the file: the one that already defines
    /// it, or `components/<id>.json`. `source` names the input in errors.
    Component { source: &'a str, bytes: Vec<u8> },
    /// An image at a path under `assets/`, written with forward slashes.
    Image { file: &'a str, bytes: Vec<u8> },
}

/// Everything an update would change, for review before it is applied.
#[derive(Clone, Debug, Serialize)]
pub struct Report {
    /// Identifies this change to the library as it is now. It differs if either
    /// one does.
    pub plan: String,
    pub changes: Vec<FileChange>,
    /// Proposed files that match the library already.
    pub unchanged: Vec<String>,
    /// Changes to public inputs. None if the library had no valid contract before.
    pub contract: Option<Comparison>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct FileChange {
    pub file: String,
    /// Whether the file exists. Applying then needs `overwrite`.
    pub replaces: bool,
    #[serde(flatten)]
    pub content: Content,
    /// Where the library refers to it directly.
    pub uses: Vec<Use>,
    /// Every component that contains it, directly or through another.
    pub affects: BTreeSet<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Content {
    Component {
        id: String,
        /// Null for a new file, or one that was not valid JSON.
        before: Value,
        after: Value,
        /// What differs between the two documents, field by field.
        fields: Vec<FieldChange>,
    },
    Image {
        /// None for a new file, or one that was not a valid image.
        before: Option<ImageInfo>,
        after: ImageInfo,
    },
}

/// A field that differs. A side is absent where the document lacks the field.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FieldChange {
    pub field: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after: Option<Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Use {
    pub component: String,
    pub field: String,
}

/// An immutable preview. Applying consumes it and checks for other edits.
#[derive(Debug)]
pub struct UpdatePlan {
    root: PathBuf,
    components: Files,
    tokens: Option<Files>,
    /// Images the proposed library needs and this update does not write.
    images: BTreeSet<String>,
    /// Destinations that exist, with their contents.
    before: Files,
    writes: Files,
    report: Report,
}

impl UpdatePlan {
    /// Validate the whole proposed library in memory. Writes nothing.
    pub fn prepare<'a>(root: &Path, edits: impl IntoIterator<Item = Edit<'a>>) -> Result<Self> {
        let root = root.canonicalize()?;
        refuse_project(&root)?;
        let old = Sources::load(&root)?;
        let mut new = old.clone();
        let mut names = BTreeSet::new();
        let (mut before, mut proposed) = (Files::new(), Files::new());
        for edit in edits {
            let (file, bytes) = match edit {
                Edit::Component { source, bytes } => {
                    let file = component_file(&old.components, &bytes)
                        .with_context(|| source.to_owned())?;
                    new.components.insert(PathBuf::from(&file), bytes.clone());
                    (file, bytes)
                }
                Edit::Image { file, bytes } => {
                    image_path(file)?;
                    identify(file, &bytes)?;
                    new.assets.insert(file.into());
                    (file.to_owned(), bytes)
                }
            };
            ensure!(
                names.insert(file.to_lowercase()),
                "{file}: proposed more than once"
            );
            if let Some(bytes) = current(&root, &file)? {
                before.insert(PathBuf::from(&file), bytes);
            }
            proposed.insert(PathBuf::from(file), bytes);
        }
        ensure!(!proposed.is_empty(), "propose a component or an image");

        validate(&new.system()?).map_err(anyhow::Error::msg)?;
        let after = examine(&new)?;
        let errors: Vec<_> = after
            .diagnostics
            .iter()
            .filter(|d| d.severity == "error")
            .map(|d| format!("{} {}: {} ({})", d.component, d.field, d.message, d.code))
            .collect();
        ensure!(errors.is_empty(), "{}", errors.join("\n"));
        let contract = after.contract()?;
        contract.validate()?;
        // An update can repair a library that had no contract to compare with.
        let contract = examine(&old)
            .and_then(|report| report.contract())
            .and_then(|baseline| baseline.compare(&contract))
            .ok();

        let (same, writes): (Files, Files) = proposed
            .into_iter()
            .partition(|(file, bytes)| before.get(file) == Some(bytes));
        before.retain(|file, _| writes.contains_key(file));
        let images = after
            .components
            .values()
            .flat_map(|entry| &entry.references)
            .filter(|r| r.kind == "image" && !writes.contains_key(Path::new(&r.value)))
            .map(|r| r.value.clone())
            .collect();
        let mut plan = Self {
            root,
            components: old.components,
            tokens: old.tokens,
            images,
            before,
            writes,
            report: Report {
                plan: String::new(),
                changes: Vec::new(),
                unchanged: same.keys().map(|file| name(file)).collect(),
                contract,
                warnings: Vec::new(),
            },
        };
        plan.describe(&after)?;
        plan.report.plan = plan.fingerprint();
        Ok(plan)
    }

    pub fn report(&self) -> &Report {
        &self.report
    }

    /// Save the files. Refuses to replace one unless `overwrite` is set, or to
    /// write at all if the library is no longer the one that was previewed.
    pub fn apply(self, overwrite: bool) -> Result<Report> {
        self.commit(overwrite, plan::write)
    }

    fn commit(
        self,
        overwrite: bool,
        save: impl Fn(&Path, &[u8], bool) -> io::Result<()>,
    ) -> Result<Report> {
        if let Some(file) = self.before.keys().next() {
            ensure!(
                overwrite,
                "{} already exists. Preview the change, then allow overwriting to replace it",
                name(file)
            );
        }
        self.recheck()?;
        let mut made = Vec::new();
        let result = self
            .folders(&mut made)
            .and_then(|()| plan::save_files(&self.root, &self.before, &self.writes, save));
        if let Err(error) = result {
            // Only empty folders are removed, deepest first.
            for dir in made.iter().rev() {
                let _ = fs::remove_dir(dir);
            }
            return Err(error.into());
        }
        Ok(self.report)
    }

    fn recheck(&self) -> Result<()> {
        const STALE: &str = "library changed since preview; prepare the update again";
        refuse_project(&self.root)?;
        let now = Sources::load(&self.root).context(STALE)?;
        ensure!(
            now.components == self.components
                && now.tokens == self.tokens
                && self.images.is_subset(&now.assets),
            STALE
        );
        for file in self.writes.keys() {
            ensure!(
                current(&self.root, &name(file))?.as_ref() == self.before.get(file),
                STALE
            );
        }
        Ok(())
    }

    /// Make missing folders, keeping a list of them to undo.
    fn folders(&self, made: &mut Vec<PathBuf>) -> io::Result<()> {
        for file in self.writes.keys() {
            let mut dir = self.root.clone();
            for part in file.parent().into_iter().flat_map(Path::components) {
                dir.push(part);
                if !dir.is_dir() {
                    fs::create_dir(&dir)?;
                    made.push(dir.clone());
                }
            }
        }
        Ok(())
    }

    fn describe(&mut self, after: &Inspection) -> Result<()> {
        let report = &mut self.report;
        for (path, bytes) in &self.writes {
            let file = name(path);
            let old = self.before.get(path);
            let (kind, target, content) = if path.starts_with("components") {
                let before = old
                    .and_then(|b| serde_json::from_slice(b).ok())
                    .unwrap_or(Value::Null);
                let new: Value = serde_json::from_slice(bytes)?;
                let id = new["id"].as_str().unwrap_or_default().to_owned();
                let mut fields = Vec::new();
                if !before.is_null() {
                    diff("", Some(&before), Some(&new), &mut fields);
                }
                for d in &after.diagnostics {
                    if d.component == id && d.severity == "consumer" {
                        report.warnings.push(format!(
                            "{id} {}: a project has to supply {}",
                            d.field, d.message
                        ));
                    }
                }
                let content = Content::Component {
                    id: id.clone(),
                    before,
                    after: new,
                    fields,
                };
                ("component", id, content)
            } else {
                let info = identify(&file, bytes)?;
                if matches!(info.format, "svg" | "webp") {
                    report.warnings.push(format!(
                        "{file}: Screens doesn't draw {} images yet. Use PNG, JPEG or GIF to show it there",
                        info.format
                    ));
                }
                let content = Content::Image {
                    before: old.and_then(|b| identify(&file, b).ok()),
                    after: info,
                };
                ("image", file.clone(), content)
            };
            let mut uses = Vec::new();
            let mut affects = BTreeSet::new();
            for (id, entry) in &after.components {
                let mut fields: Vec<_> = entry
                    .references
                    .iter()
                    .filter(|r| r.kind == kind && r.value == target)
                    .map(|r| r.field.clone())
                    .collect();
                fields.sort();
                fields.dedup();
                if !fields.is_empty() {
                    affects.insert(id.clone());
                    affects.extend(entry.used_by.iter().cloned());
                }
                uses.extend(fields.into_iter().map(|field| Use {
                    component: id.clone(),
                    field,
                }));
            }
            if kind == "image" && uses.is_empty() {
                report
                    .warnings
                    .push(format!("{file}: no component in the library uses it"));
            }
            report.changes.push(FileChange {
                file,
                replaces: old.is_some(),
                content,
                uses,
                affects,
            });
        }
        Ok(())
    }

    fn fingerprint(&self) -> String {
        let mut hash = Sha256::new();
        let none = Files::new();
        for files in [
            &self.components,
            self.tokens.as_ref().unwrap_or(&none),
            &self.before,
            &self.writes,
        ] {
            hash.update((files.len() as u64).to_be_bytes());
            for (file, bytes) in files {
                for part in [name(file).as_bytes(), bytes] {
                    hash.update((part.len() as u64).to_be_bytes());
                    hash.update(part);
                }
            }
        }
        hex(hash.finalize())
    }
}

/// A relative path as it is written in documents, on every platform.
fn name(file: &Path) -> String {
    crate::paths::rel(Path::new(""), file)
}

fn refuse_project(dir: &Path) -> Result<()> {
    match fs::symlink_metadata(dir.join("screens.json")) {
        Ok(_) => bail!("use Screens to edit a Screens project"),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

/// The file a definition belongs in, by its ID.
fn component_file(existing: &Files, bytes: &[u8]) -> Result<String> {
    let id_of = |bytes: &[u8]| -> Result<Option<String>, serde_json::Error> {
        let doc: Value = serde_json::from_slice(bytes)?;
        Ok(doc["id"].as_str().map(str::to_owned))
    };
    let id = id_of(bytes)?.context("expected a component id")?;
    let mut owners = existing
        .iter()
        .filter(|(_, b)| id_of(b).is_ok_and(|other| other.as_ref() == Some(&id)))
        .map(|(file, _)| name(file));
    if let Some(file) = owners.next() {
        if let Some(other) = owners.next() {
            bail!("component {id} is defined in both {file} and {other}");
        }
        return Ok(file);
    }
    ensure!(portable(&id), "component id {id} can't be a file name");
    let file = format!("components/{id}.json");
    if let Some(bytes) = existing.get(Path::new(&file))
        && let Ok(Some(other)) = id_of(bytes)
    {
        bail!("{file} already defines component {other}");
    }
    Ok(file)
}

/// Whether a file or folder can have this name on every platform.
fn portable(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(['.', ' '])
        && !name.ends_with(['.', ' '])
        && !name.contains(|c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c))
}

fn image_path(file: &str) -> Result<()> {
    let inside = file.strip_prefix("assets/");
    ensure!(
        inside.is_some_and(|rest| rest.split('/').all(portable)),
        "{file}: expected an image path under assets/, such as assets/icon.png"
    );
    Ok(())
}

/// The destination's contents, if it exists. Refuses links, nested projects and
/// names that differ only in case, which are one file on some systems.
fn current(root: &Path, file: &str) -> Result<Option<Vec<u8>>> {
    let mut path = root.to_path_buf();
    let mut parts = file.split('/').peekable();
    while let Some(part) = parts.next() {
        let mut found = false;
        for entry in fs::read_dir(&path)? {
            let other = entry?.file_name();
            if other == part {
                found = true;
            } else if other.to_string_lossy().to_lowercase() == part.to_lowercase() {
                bail!("{file}: conflicts with {}", path.join(other).display());
            }
        }
        if !found {
            return Ok(None);
        }
        path.push(part);
        let kind = fs::symlink_metadata(&path)?;
        if parts.peek().is_none() {
            ensure!(kind.is_file(), "{file}: expected a regular file");
            return Ok(Some(fs::read(&path)?));
        }
        ensure!(
            kind.is_dir(),
            "{file}: expected a local directory at {}",
            path.display()
        );
        refuse_project(&path)?;
    }
    Ok(None)
}

fn diff(field: &str, before: Option<&Value>, after: Option<&Value>, out: &mut Vec<FieldChange>) {
    if before == after {
        return;
    }
    match (before, after) {
        (Some(Value::Object(a)), Some(Value::Object(b))) => {
            let keys: BTreeMap<_, ()> = a.keys().chain(b.keys()).map(|k| (k, ())).collect();
            for key in keys.keys() {
                let field = if field.is_empty() {
                    key.to_string()
                } else {
                    format!("{field}.{key}")
                };
                diff(&field, a.get(*key), b.get(*key), out);
            }
        }
        (Some(Value::Array(a)), Some(Value::Array(b))) => {
            for i in 0..a.len().max(b.len()) {
                diff(&format!("{field}[{i}]"), a.get(i), b.get(i), out);
            }
        }
        _ => out.push(FieldChange {
            field: field.into(),
            before: before.cloned(),
            after: after.cloned(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failure_restores_every_file_and_removes_new_folders() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        fs::create_dir(root.join("components")).unwrap();
        let doc = |width: u32| {
            format!(
                r#"{{"format":"screens/0","id":"a","name":"A","root":{{"id":"r","type":"image","width":{width},"src":"assets/new/a.svg"}}}}"#
            )
        };
        fs::write(root.join("components/a.json"), doc(1)).unwrap();
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg"/>"#.to_vec();
        let edits = || {
            [
                Edit::Component {
                    source: "a",
                    bytes: doc(2).into_bytes(),
                },
                Edit::Image {
                    file: "assets/new/a.svg",
                    bytes: svg.clone(),
                },
                Edit::Image {
                    file: "assets/new/b.svg",
                    bytes: svg.clone(),
                },
            ]
        };
        let plan = UpdatePlan::prepare(root, edits()).unwrap();
        let error = plan
            .commit(true, |path, bytes, replace| {
                if path.ends_with("b.svg") {
                    assert!(root.join("assets/new/a.svg").exists());
                    return Err(io::Error::other("simulated failure"));
                }
                plan::write(path, bytes, replace)
            })
            .unwrap_err();
        assert!(error.to_string().contains("simulated failure"));
        assert_eq!(
            fs::read_to_string(root.join("components/a.json")).unwrap(),
            doc(1)
        );
        assert_eq!(fs::read_dir(root).unwrap().count(), 1);
        UpdatePlan::prepare(root, edits())
            .unwrap()
            .apply(true)
            .unwrap();
        assert!(root.join("assets/new/b.svg").exists());
    }
}
