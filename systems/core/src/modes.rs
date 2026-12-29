//! DTCG resolver files, collections and mode selection. Layers merge in
//! resolution order before aliases resolve, so aliases follow the active modes.

use crate::paths::{list_files, rel, tidy};
use crate::tokens::{Token, TokenSet, token_ref};
use serde::Serialize;
use serde_json::{Map, Value as Json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Collection names mapped to mode names.
pub type Modes = BTreeMap<String, String>;

pub const RESOLVER_SUFFIX: &str = ".resolver.json";
/// The only version of the resolver module there is.
const VERSION: &str = "2025.10";

/// One thing the design system varies, with the choices it has.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    /// Name used as the key in `modes`, e.g. `color-mode`.
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// In the order of the file.
    pub modes: Vec<String>,
    pub default: String,
    /// Picked by the frame's width, not set: the collection named like the
    /// breakpoint group.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub by_width: bool,
}

/// One entry of `resolutionOrder`.
#[derive(Clone, Debug, PartialEq)]
pub enum Layer {
    Set(TokenSet),
    /// The index of the collection, and the tokens of each of its modes.
    Collection(usize, Vec<TokenSet>),
}

/// The mode of each collection, by index, in the order of the collections.
type Combination = Vec<usize>;
type Cache = Arc<Mutex<HashMap<Combination, Arc<TokenSet>>>>;

/// The collections of a project. Empty for one without a resolver file.
#[derive(Clone, Debug, Default)]
pub struct ModeSystem {
    /// The resolver file, relative to the project root.
    pub file: Option<String>,
    /// The resolver file's own name and description of the design system.
    pub name: Option<String>,
    pub description: Option<String>,
    /// The token files in use, relative to the project root, with a resolver
    /// file or without.
    pub sources: Vec<String>,
    /// In resolution order: where two change one token, the later one wins.
    pub collections: Vec<Collection>,
    layers: Vec<Layer>,
    /// Combinations merged so far. Shared by copies of the project, until one
    /// of them changes a token.
    merged: Cache,
}

/// Whether they give the same tokens. What has been merged so far is left out.
impl PartialEq for ModeSystem {
    fn eq(&self, other: &Self) -> bool {
        self.collections == other.collections && self.layers == other.layers
    }
}

impl ModeSystem {
    /// Layers in resolution order, for diagnostics that compare definitions.
    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }

    pub fn collection(&self, name: &str) -> Option<&Collection> {
        self.collections.iter().find(|c| c.name == name)
    }

    /// The mode every collection has when nothing sets one.
    pub fn defaults(&self) -> Modes {
        let pair = |c: &Collection| (c.name.clone(), c.default.clone());
        self.collections.iter().map(pair).collect()
    }

    /// The collections that modes can be set for.
    pub fn settable(&self) -> impl Iterator<Item = &Collection> {
        self.collections.iter().filter(|c| !c.by_width)
    }

    fn combination(&self, modes: &Modes) -> Combination {
        let index = |c: &Collection| {
            let named = modes.get(&c.name);
            named
                .and_then(|m| c.modes.iter().position(|x| x == m))
                .or_else(|| c.modes.iter().position(|x| *x == c.default))
                .unwrap_or(0)
        };
        self.collections.iter().map(index).collect()
    }

    pub fn default_tokens(&self) -> Arc<TokenSet> {
        self.tokens(&Modes::new())
    }

    /// Merge the selected layers. Missing and unknown choices use defaults.
    /// Use [Self::named] first for case matching and errors on invalid input.
    pub fn tokens(&self, modes: &Modes) -> Arc<TokenSet> {
        let combination = self.combination(modes);
        let mut merged = self.merged.lock().expect("merging does not panic");
        merged
            .entry(combination)
            .or_insert_with_key(|combination| {
                let mut out = TokenSet::default();
                for layer in &self.layers {
                    match layer {
                        Layer::Set(tokens) => out.overlay(tokens),
                        Layer::Collection(i, modes) => out.overlay(&modes[combination[*i]]),
                    }
                }
                Arc::new(out)
            })
            .clone()
    }

    /// Adds a token to the set `token.file` is in, for every mode.
    pub fn insert(&mut self, token: &Token) {
        let holds = |l: &Layer| matches!(l, Layer::Set(s) if s.tokens.values().any(|t| t.file == token.file));
        let i = self
            .layers
            .iter()
            .position(holds)
            // The project's own tokens come after its library's.
            .or_else(|| self.layers.iter().rposition(|l| matches!(l, Layer::Set(_))));
        if let Some(Layer::Set(set)) = i.map(|i| &mut self.layers[i]) {
            set.tokens.insert(token.path.clone(), token.clone());
        }
        // Other copies of the project keep theirs.
        self.merged = Cache::default();
    }

    /// Puts a library's tokens under everything else.
    pub fn put_under(&mut self, tokens: TokenSet) {
        self.layers.insert(0, Layer::Set(tokens));
        self.merged = Cache::default();
    }

    /// Puts the project's own tokens over everything else, in every mode.
    pub fn put_over(&mut self, tokens: TokenSet) {
        self.layers.push(Layer::Set(tokens));
        self.merged = Cache::default();
    }

    /// Changes the tokens of every set and mode.
    pub fn each_set(&mut self, mut change: impl FnMut(&mut TokenSet)) {
        for layer in &mut self.layers {
            match layer {
                Layer::Set(set) => change(set),
                Layer::Collection(_, modes) => modes.iter_mut().for_each(&mut change),
            }
        }
        self.merged = Cache::default();
    }

    /// Tokens that apply in every mode, which is where new ones belong.
    pub fn set_tokens(&self) -> impl Iterator<Item = &Token> {
        self.layers
            .iter()
            .filter_map(|l| match l {
                Layer::Set(s) => Some(s.tokens.values()),
                Layer::Collection(..) => None,
            })
            .flatten()
    }

    /// The modes, by collection, that give `path` a value of their own.
    pub fn changed_by(&self, path: &str) -> BTreeMap<&str, Vec<&str>> {
        let mut out = BTreeMap::new();
        for layer in &self.layers {
            if let Layer::Collection(i, modes) = layer {
                let c = &self.collections[*i];
                let names: Vec<&str> = modes
                    .iter()
                    .zip(&c.modes)
                    .filter(|(tokens, _)| tokens.get(path).is_some())
                    .map(|(_, name)| name.as_str())
                    .collect();
                if !names.is_empty() {
                    out.insert(c.name.as_str(), names);
                }
            }
        }
        out
    }

    /// [`Self::changed_by`] with the modes that change what the token refers to,
    /// whole or for a part: a text style changes with the font it names.
    pub fn varies_with(&self, path: &str) -> BTreeMap<&str, Vec<&str>> {
        let mut out: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        let mut paths = vec![path.to_owned()];
        let mut next = 0;
        while let Some(path) = paths.get(next).cloned() {
            next += 1;
            for (collection, modes) in self.changed_by(&path) {
                let c = self.collections.iter().find(|c| c.name == collection);
                let all = out.entry(collection).or_default();
                all.extend(modes);
                let order = |m: &&str| c.and_then(|c| c.modes.iter().position(|n| n == m));
                all.sort_by_key(order);
                all.dedup();
            }
            let sets = self.layers.iter().flat_map(|l| match l {
                Layer::Set(set) => std::slice::from_ref(set),
                Layer::Collection(_, sets) => sets.as_slice(),
            });
            for value in sets.filter_map(|s| s.get(&path)).map(|t| &t.value) {
                for to in aliases(value) {
                    if !paths.iter().any(|p| p == to) {
                        paths.push(to.to_owned());
                    }
                }
            }
        }
        out
    }

    /// The value a mode itself gives a token, if it changes it.
    pub fn value_in(&self, path: &str, collection: &str, mode: &str) -> Option<&Token> {
        self.layers.iter().rev().find_map(|l| match l {
            Layer::Collection(i, modes) if self.collections[*i].name == collection => {
                let i = self.collections[*i].modes.iter().position(|m| m == mode)?;
                modes[i].get(path)
            }
            _ => None,
        })
    }

    /// Why `mode` can't be set for `collection`, if it can't.
    pub fn problem(&self, collection: &str, mode: &str) -> Option<(&'static str, String)> {
        let Some(c) = self.collection(collection) else {
            let known: Vec<&str> = self.settable().map(|c| c.name.as_str()).collect();
            let hint = if known.is_empty() {
                "the design system has no collections".to_owned()
            } else {
                format!("the design system has {}", known.join(", "))
            };
            return Some((
                "unknown-collection",
                format!("collection `{collection}` does not exist; {hint}"),
            ));
        };
        if c.by_width {
            return Some((
                "bad-value",
                format!("`{collection}` is picked by the frame's width and can't be set"),
            ));
        }
        (!c.modes.iter().any(|m| m == mode)).then(|| {
            (
                "unknown-mode",
                format!(
                    "`{collection}` has no mode `{mode}`; it has {}",
                    c.modes.join(", ")
                ),
            )
        })
    }

    /// Modes as a person or agent typed them, with the names as the design
    /// system spells them, or what is wrong. DTCG asks for names to match
    /// whatever their case.
    pub fn named(&self, modes: &Modes) -> Result<Modes, String> {
        let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
        let mut out = Modes::new();
        for (collection, mode) in modes {
            let c = self
                .collection(collection)
                .or_else(|| self.collections.iter().find(|c| same(&c.name, collection)));
            let name = c.map_or(collection, |c| &c.name);
            let found = c.and_then(|c| {
                let exact = c.modes.iter().find(|m| *m == mode);
                exact.or_else(|| c.modes.iter().find(|m| same(m, mode)))
            });
            let mode = found.unwrap_or(mode);
            if let Some((_, message)) = self.problem(name, mode) {
                return Err(message);
            }
            out.insert(name.clone(), mode.clone());
        }
        Ok(out)
    }

    /// The combinations to check for a combination in use: each collection's
    /// other modes, one collection at a time. Linear in the number of modes,
    /// where every combination would multiply.
    pub fn variations(&self) -> Vec<(&Collection, &str)> {
        // The modes of a collection picked by width are checked at each width.
        self.settable()
            .flat_map(|c| c.modes.iter().map(move |m| (c, m.as_str())))
            .collect()
    }

    /// Each definition in each layer. With no layers, use the supplied flat tokens.
    pub fn every_token<'a>(&'a self, tokens: &'a TokenSet) -> impl Iterator<Item = &'a Token> {
        let sets = self.layers.iter().flat_map(|layer| match layer {
            Layer::Set(set) => std::slice::from_ref(set),
            Layer::Collection(_, modes) => modes.as_slice(),
        });
        // Without a resolver file there are no layers.
        let flat = self.layers.is_empty().then_some(tokens);
        sets.chain(flat).flat_map(|set| set.tokens.values())
    }
}

// MARK: Reading the resolver file

/// Every file a resolver file refers to, as written: relative to it.
pub fn referenced_files(resolver: &Json) -> Vec<String> {
    fn go(v: &Json, out: &mut Vec<String>) {
        match v {
            Json::Array(items) => items.iter().for_each(|v| go(v, out)),
            Json::Object(o) => {
                if let Some(file) = o.get("$ref").and_then(Json::as_str) {
                    let file = file.split('#').next().unwrap_or_default();
                    if !file.is_empty() && !file.contains("://") {
                        out.push(file.to_owned());
                    }
                }
                o.values().for_each(|v| go(v, out));
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    go(resolver, &mut out);
    out
}

struct Reader {
    snapshot_only: bool,
    docs: HashMap<PathBuf, Json>,
    /// References being followed, to catch one that leads back to itself.
    following: Vec<(PathBuf, String)>,
    /// Token files read.
    files: BTreeSet<PathBuf>,
}

/// A resolver file that could be read.
#[derive(Debug)]
pub struct Loaded {
    pub system: ModeSystem,
    /// The token files it uses.
    pub files: BTreeSet<PathBuf>,
    /// Things in it that have no effect.
    pub unused: Vec<String>,
}

/// Open a library root without a project manifest. A single resolver controls
/// which sources participate. Otherwise load flat files in filename order.
/// Pass the name of the collection driven by width, usually `breakpoint`.
/// Use [ModeSystem::named] to check choices before calling [ModeSystem::tokens].
pub fn open_library(root: &Path, group: &str) -> Result<Loaded, Vec<String>> {
    let dir = root.join("tokens");
    if !dir.is_dir() {
        return Err(vec![format!(
            "expected a token directory at {}",
            dir.display()
        )]);
    }
    let files =
        |suffix| list_files(&dir, suffix).map_err(|e| vec![format!("{}: {e}", dir.display())]);
    let resolvers = files(RESOLVER_SUFFIX)?;
    let mut loaded = match resolvers.as_slice() {
        [] => {
            let mut tokens = TokenSet::default();
            let files = files(".tokens.json")?;
            for file in &files {
                tokens.load_file(file).map_err(|e| vec![e.to_string()])?;
            }
            let mut system = ModeSystem::default();
            system.put_over(tokens);
            Loaded {
                system,
                files: files.into_iter().collect(),
                unused: Vec::new(),
            }
        }
        [file] => {
            let mut loaded = load(file, group)?;
            loaded.system.file = Some(rel(root, file));
            loaded
        }
        [first, second, ..] => {
            return Err(vec![format!(
                "a library has one resolver file, found {} and {}",
                rel(root, first),
                rel(root, second)
            )]);
        }
    };
    loaded.system.sources = loaded.files.iter().map(|file| rel(root, file)).collect();
    Ok(loaded)
}

/// Reads a resolver file. `group` is the token group that holds breakpoints.
/// On an error nothing is returned, as half a design system would draw
/// something nobody chose.
pub fn load(path: &Path, group: &str) -> Result<Loaded, Vec<String>> {
    load_with(path, group, HashMap::new(), false)
}

/// Token paths supplied by this mode after omitting one source file.
pub fn changed_without(
    resolver: &Path,
    group: &str,
    collection: &str,
    mode: &str,
    file: &Path,
) -> Result<BTreeSet<String>, Vec<String>> {
    let empty = HashMap::from([(tidy(file), Json::Object(Map::new()))]);
    let system = load_with(resolver, group, empty, false)?.system;
    let of_mode = system.layers.iter().find_map(|layer| {
        let Layer::Collection(i, modes) = layer else {
            return None;
        };
        let c = Some(&system.collections[*i]).filter(|c| c.name == collection)?;
        modes.get(c.modes.iter().position(|m| m == mode)?)
    });
    Ok(of_mode.map_or_else(BTreeSet::new, |set| set.tokens.keys().cloned().collect()))
}

/// Like [`load`], with the content of some files given.
pub(crate) fn load_with(
    path: &Path,
    group: &str,
    docs: HashMap<PathBuf, Json>,
    snapshot_only: bool,
) -> Result<Loaded, Vec<String>> {
    let path = tidy(path);
    let mut reader = Reader {
        snapshot_only,
        docs,
        following: Vec::new(),
        files: BTreeSet::new(),
    };
    let doc = reader.doc(&path).map_err(|e| vec![e])?;
    let mut problems = Vec::new();
    if doc.get("version").and_then(Json::as_str) != Some(VERSION) {
        problems.push(format!("`version` must be \"{VERSION}\""));
    }
    let empty = Vec::new();
    let order = doc.get("resolutionOrder").and_then(Json::as_array);
    if order.is_none() {
        problems.push("`resolutionOrder` must be a list".into());
    }
    let words = |key: &str| {
        let text = doc.get(key).and_then(Json::as_str).map(str::trim);
        text.filter(|t| !t.is_empty()).map(str::to_owned)
    };
    let mut system = ModeSystem {
        name: words("name"),
        description: words("description"),
        ..ModeSystem::default()
    };
    let mut names = BTreeSet::new();
    for (i, entry) in order.unwrap_or(&empty).iter().enumerate() {
        let at = format!("resolutionOrder[{i}]");
        if let Err(e) = reader.entry(&path, &doc, entry, &at, group, &mut names, &mut system) {
            problems.push(e);
        }
    }
    let used: BTreeSet<&str> = system.collections.iter().map(|c| c.name.as_str()).collect();
    let declared = doc.get("modifiers").and_then(Json::as_object);
    let unused = declared
        .into_iter()
        .flat_map(Map::keys)
        .filter(|name| !used.contains(name.as_str()))
        .map(|name| format!("modifier `{name}` is not in `resolutionOrder`, so it has no effect"))
        .collect();
    if !problems.is_empty() {
        return Err(problems);
    }
    Ok(Loaded {
        system,
        files: reader.files,
        unused,
    })
}

impl Reader {
    fn doc(&mut self, path: &Path) -> Result<Json, String> {
        if let Some(doc) = self.docs.get(path) {
            return Ok(doc.clone());
        }
        if self.snapshot_only {
            return Err(format!(
                "{} is missing or outside the editable library",
                path.display()
            ));
        }
        let shown = path.file_name().unwrap_or_default().to_string_lossy();
        let text = std::fs::read_to_string(path).map_err(|e| format!("{shown}: {e}"))?;
        let doc: Json = serde_json::from_str(&text).map_err(|e| format!("{shown}: {e}"))?;
        self.docs.insert(path.to_path_buf(), doc.clone());
        Ok(doc)
    }

    #[allow(clippy::too_many_arguments)]
    fn entry(
        &mut self,
        path: &Path,
        doc: &Json,
        entry: &Json,
        at: &str,
        group: &str,
        names: &mut BTreeSet<(bool, String)>,
        system: &mut ModeSystem,
    ) -> Result<(), String> {
        let reference = entry.get("$ref").and_then(Json::as_str);
        let (name, is_set, value) = match reference {
            Some(r) => {
                let (is_set, name) = if let Some(n) = r.strip_prefix("#/sets/") {
                    (true, n)
                } else if let Some(n) = r.strip_prefix("#/modifiers/") {
                    (false, n)
                } else {
                    return Err(format!(
                        "{at}: `{r}` must be `#/sets/<name>` or `#/modifiers/<name>`"
                    ));
                };
                let value = pointer(doc, &r[1..]).ok_or(format!("{at}: `{r}` does not exist"))?;
                (unescape(name), is_set, with_siblings(value, entry))
            }
            None => {
                let name = entry.get("name").and_then(Json::as_str);
                let name = name.ok_or(format!("{at}: needs a `$ref`, or a `name` and `type`"))?;
                let is_set = match entry.get("type").and_then(Json::as_str) {
                    Some("set") => true,
                    Some("modifier") => false,
                    _ => return Err(format!("{at}: `type` must be \"set\" or \"modifier\"")),
                };
                (name.to_owned(), is_set, entry.clone())
            }
        };
        if !names.insert((is_set, name.clone())) {
            return Err(format!("{at}: `{name}` is listed twice"));
        }
        if is_set {
            let at = format!("set `{name}`");
            let tokens = self.sources(path, value.get("sources"), &at)?;
            system.layers.push(Layer::Set(tokens));
            return Ok(());
        }
        let at = format!("modifier `{name}`");
        let contexts = value
            .get("contexts")
            .and_then(Json::as_object)
            .filter(|c| !c.is_empty())
            .ok_or(format!("{at}: `contexts` must list at least one mode"))?;
        let modes: Vec<String> = contexts.keys().cloned().collect();
        let default = value.get("default").and_then(Json::as_str).ok_or(format!(
            "{at}: needs a `default`, the mode a screen shows when it sets none"
        ))?;
        if !contexts.contains_key(default) {
            return Err(format!("{at}: default `{default}` is not one of its modes"));
        }
        let mut tokens = Vec::new();
        for (mode, sources) in contexts {
            tokens.push(self.sources(path, Some(sources), &format!("{at}, mode `{mode}`"))?);
        }
        system
            .layers
            .push(Layer::Collection(system.collections.len(), tokens));
        system.collections.push(Collection {
            by_width: name == group,
            name,
            description: value
                .get("description")
                .and_then(Json::as_str)
                .map(str::to_owned),
            modes,
            default: default.to_owned(),
        });
        Ok(())
    }

    /// Merges a list of sources; later ones win.
    fn sources(&mut self, path: &Path, list: Option<&Json>, at: &str) -> Result<TokenSet, String> {
        let list = list
            .and_then(Json::as_array)
            .ok_or(format!("{at}: needs a list of sources"))?;
        let mut out = TokenSet::default();
        for source in list {
            let tokens = self.source(path, source, at)?;
            out.overlay(&tokens);
        }
        Ok(out)
    }

    fn source(&mut self, path: &Path, source: &Json, at: &str) -> Result<TokenSet, String> {
        if !source.is_object() {
            return Err(format!("{at}: a source must be an object"));
        }
        let Some(reference) = source.get("$ref").and_then(Json::as_str) else {
            return tokens(source, path, at);
        };
        if reference.contains("://") {
            return Err(format!(
                "{at}: `{reference}` is remote; keep token files in the repo"
            ));
        }
        let (file, fragment) = reference.split_once('#').unwrap_or((reference, ""));
        let target = if file.is_empty() {
            path.to_path_buf()
        } else {
            tidy(&path.parent().unwrap_or(Path::new("")).join(file))
        };
        if fragment.starts_with("/modifiers/") || fragment.starts_with("/resolutionOrder") {
            return Err(format!("{at}: `{reference}` must not refer to a modifier"));
        }
        let here = (target.clone(), fragment.to_owned());
        if self.following.contains(&here) {
            return Err(format!("{at}: `{reference}` refers back to itself"));
        }
        let doc = self.doc(&target).map_err(|e| format!("{at}: {e}"))?;
        if !file.is_empty() {
            self.files.insert(target.clone());
        }
        let found = pointer(&doc, fragment).ok_or(format!("{at}: `{reference}` does not exist"))?;
        let value = with_siblings(found, source);
        if !fragment.starts_with("/sets/") {
            return tokens(&value, &target, at);
        }
        self.following.push(here);
        let out = self.sources(&target, value.get("sources"), at);
        self.following.pop();
        out
    }
}

fn tokens(doc: &Json, file: &Path, at: &str) -> Result<TokenSet, String> {
    let mut out = TokenSet::default();
    match out.add_document(doc, file) {
        Ok(_) => Ok(out),
        Err(e) => Err(format!("{at}: {e}")),
    }
}

/// Looks up a JSON pointer (RFC 6901). An empty one is the whole document.
fn pointer<'a>(doc: &'a Json, pointer: &str) -> Option<&'a Json> {
    doc.pointer(pointer)
}

fn unescape(name: &str) -> String {
    name.replace("~1", "/").replace("~0", "~")
}

/// What is written beside a `$ref` replaces the same key of what it refers to.
fn with_siblings(target: &Json, reference: &Json) -> Json {
    let mut out = target.clone();
    if let (Some(out), Some(own)) = (out.as_object_mut(), reference.as_object()) {
        for (k, v) in own.iter().filter(|(k, _)| *k != "$ref") {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

/// The tokens a value refers to: itself, or its parts when it is a composite.
pub fn aliases(v: &Json) -> Vec<&str> {
    match v {
        Json::String(s) => token_ref(s).into_iter().collect(),
        Json::Array(items) => items.iter().flat_map(aliases).collect(),
        Json::Object(o) => o.values().flat_map(aliases).collect(),
        _ => Vec::new(),
    }
}
