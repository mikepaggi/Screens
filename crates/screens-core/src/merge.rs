//! Merging two versions of a project file that both changed since a common
//! one, the way people think of them: by layer, token and field, not by line.
//!
//! Changes to different layers, or to different fields of one layer, are both
//! kept. Where both sides changed the same thing there is a [`Clash`], one per
//! layer (or token, or setting), and a person picks a [`Side`] for it. The
//! pick decides only what the two disagree on; the rest of both stays.
//!
//! This works on file contents and knows nothing about git. See
//! [`crate::git::Repo::conflicts`] for where the versions come from.

use crate::git::{FileKind, is_json_file};
use crate::model::{CHILD_ORDER, Component, Manifest, NodeType, Screen, Section};
use crate::project::to_canonical_json;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

type Fields = Map<String, Value>;

/// Whose version to keep.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum Side {
    Mine,
    Theirs,
}

impl Side {
    fn other(self) -> Side {
        match self {
            Side::Mine => Side::Theirs,
            Side::Theirs => Side::Mine,
        }
    }
}

/// The side picked for each clash, by [`Clash::key`].
pub type Choices = BTreeMap<String, Side>;

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ClashKind {
    Layer,
    /// The screen or component itself, such as its name or size.
    Document,
    Token,
    /// A setting in another JSON file.
    Value,
    /// The whole file, when it can't be merged in parts.
    File,
}

/// What a side did to the thing both changed.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Did {
    Changed,
    Added,
    Deleted,
}

/// One field both sides set to different values, as short text for people.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ClashField {
    /// As in the file, such as `fill` or `layout.gap`. `parent` is the frame
    /// a layer is in, and `order` the order of the layers in it.
    pub field: String,
    /// Set when the field is an override at this breakpoint.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub breakpoint: Option<String>,
    /// Set when the field is an override in this state of the screen.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    /// `None` where the side does not set it.
    pub mine: Option<String>,
    pub theirs: Option<String>,
}

/// Something both sides changed, for a person to pick a side of.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Clash {
    /// Names it in [`Choices`]. Unique in the file.
    pub key: String,
    pub kind: ClashKind,
    /// The layer's id, for a layer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node_type: Option<NodeType>,
    /// What to call it: a layer's name, else its text, else its id; a token's
    /// or setting's path.
    pub title: String,
    pub mine: Did,
    pub theirs: Did,
    /// The fields they disagree on. Empty when one side deleted it.
    pub fields: Vec<ClashField>,
}

/// A merged file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Merged {
    /// The file's contents, or `None` when it is deleted. Clashes with no
    /// choice yet have my side here.
    pub contents: Option<Vec<u8>>,
    /// Every clash, whether or not `choices` picks a side for it.
    pub clashes: Vec<Clash>,
}

/// The key of the clash over a whole file.
pub const FILE: &str = "file";
/// The key of the clash over a screen or component itself.
pub const DOCUMENT: &str = "document";

/// The versions of one file. `None` where it does not exist.
#[derive(Clone, Copy, Debug)]
pub struct Versions<'a> {
    pub base: Option<&'a [u8]>,
    pub mine: Option<&'a [u8]>,
    pub theirs: Option<&'a [u8]>,
}

/// Merges one project file. `path` is relative to the project folder.
pub fn merge(path: &str, versions: Versions, choices: &Choices) -> Merged {
    let Versions { base, mine, theirs } = versions;
    if mine == theirs || theirs == base {
        return whole(mine);
    }
    if mine == base {
        return whole(theirs);
    }
    let in_parts = || {
        let (base, mine, theirs) = (base?, mine?, theirs?);
        if !is_json_file(path) {
            return None;
        }
        let mut ctx = Ctx {
            choices,
            clashes: Vec::new(),
        };
        let text = match FileKind::of(path) {
            FileKind::Screen | FileKind::Template => {
                let [b, m, t] = typed::<Screen>([base, mine, theirs])?;
                let merged = ctx.layers(&b, &m, &t, false)?;
                canonical::<Screen>(merged)?
            }
            FileKind::Component => {
                let [b, m, t] = typed::<Component>([base, mine, theirs])?;
                let merged = ctx.layers(&b, &m, &t, true)?;
                canonical::<Component>(merged)?
            }
            FileKind::Project => {
                let [b, m, t] = typed::<Manifest>([base, mine, theirs])?;
                canonical::<Manifest>(ctx.value(&b, &m, &t)?)?
            }
            FileKind::Section => {
                let [mut b, mut m, mut t] = typed::<Section>([base, mine, theirs])?;
                keep_both_notes(&mut b, &mut m, &mut t);
                canonical::<Section>(ctx.value(&b, &m, &t)?)?
            }
            FileKind::Strings => {
                let [b, m, t] = typed::<Fields>([base, mine, theirs])?;
                crate::strings::canonical(ctx.value(&b, &m, &t)?.as_object()?)
            }
            _ => {
                let [b, m, t] = typed::<Value>([base, mine, theirs])?;
                to_canonical_json(&ctx.value(&b, &m, &t)?)
            }
        };
        Some(Merged {
            contents: Some(text.into_bytes()),
            clashes: ctx.clashes,
        })
    };
    in_parts().unwrap_or_else(|| {
        let pick = choices.get(FILE).copied().unwrap_or(Side::Mine);
        let did = |side: Option<&[u8]>| match (base, side) {
            (_, None) => Did::Deleted,
            (None, _) => Did::Added,
            _ => Did::Changed,
        };
        Merged {
            contents: match pick {
                Side::Mine => mine,
                Side::Theirs => theirs,
            }
            .map(<[u8]>::to_vec),
            clashes: vec![Clash {
                key: FILE.into(),
                kind: ClashKind::File,
                node: None,
                node_type: None,
                title: path.rsplit('/').next().unwrap_or(path).into(),
                mine: did(mine),
                theirs: did(theirs),
                fields: Vec::new(),
            }],
        }
    })
}

fn whole(contents: Option<&[u8]>) -> Merged {
    Merged {
        contents: contents.map(<[u8]>::to_vec),
        clashes: Vec::new(),
    }
}

/// The versions as JSON, with every value written as `T` writes it, so `1`
/// and `1.0` are no difference. `None` when one is not a valid `T`.
fn typed<T: DeserializeOwned + Serialize>(versions: [&[u8]; 3]) -> Option<[Value; 3]> {
    let read = |bytes| serde_json::to_value(serde_json::from_slice::<T>(bytes).ok()?).ok();
    let [b, m, t] = versions.map(read);
    Some([b?, m?, t?])
}

/// `None` when the merged document is not a valid `T`.
fn canonical<T: DeserializeOwned + Serialize>(value: Value) -> Option<String> {
    serde_json::from_value::<T>(value)
        .ok()
        .map(|doc| to_canonical_json(&doc))
}

/// Where a layer's overrides are held among its own fields, by the name of the
/// breakpoint or state, for each part of a screen that has them.
const AT: [(&str, &str); 2] = [("@", "breakpoints"), ("@states", "states")];
/// Holds what a layer and the layers inside it do, by their id in `behavior`.
const DOES: &str = "@behavior";

struct Ctx<'a> {
    choices: &'a Choices,
    clashes: Vec<Clash>,
}

impl Ctx<'_> {
    fn pick(&self, key: &str) -> Side {
        self.choices.get(key).copied().unwrap_or(Side::Mine)
    }

    fn clash(&mut self, new: impl FnOnce() -> Clash, key: &str, field: Option<ClashField>) {
        let at = self.clashes.iter().position(|c| c.key == key);
        let at = at.unwrap_or_else(|| {
            self.clashes.push(new());
            self.clashes.len() - 1
        });
        self.clashes[at].fields.extend(field);
    }

    /// A file with no layers: tokens, settings.
    fn value(&mut self, b: &Value, m: &Value, t: &Value) -> Option<Value> {
        let sides = (Some(b), Some(m), Some(t));
        self.fields(&mut Vec::new(), None, sides)
    }

    /// Merges one value and everything in it. Disagreements go to the clash
    /// `owner`, or without one to the token or setting they are in.
    fn fields(
        &mut self,
        path: &mut Vec<String>,
        owner: Option<&Clash>,
        (b, m, t): (Option<&Value>, Option<&Value>, Option<&Value>),
    ) -> Option<Value> {
        if m == t || t == b {
            return m.cloned();
        }
        if m == b {
            return t.cloned();
        }
        let token;
        let owner = match owner {
            Some(o) => Some(o),
            None if [b, m, t].into_iter().flatten().any(is_token) => {
                token = plain_clash(ClashKind::Token, path, m, t, b);
                Some(&token)
            }
            None => None,
        };
        // Parts of two colors don't make a color.
        let color = [m, t].into_iter().flatten().any(is_color);
        if let (false, Some(Value::Object(m)), Some(Value::Object(t))) = (color, m, t) {
            let none = Map::new();
            let b = b.and_then(Value::as_object).unwrap_or(&none);
            let mut out = Map::new();
            for key in m.keys().chain(t.keys().filter(|k| !m.contains_key(*k))) {
                path.push(key.clone());
                let sides = (b.get(key), m.get(key), t.get(key));
                if let Some(value) = self.fields(path, owner, sides) {
                    out.insert(key.clone(), value);
                }
                path.pop();
            }
            return Some(Value::Object(out));
        }
        let value_clash;
        let owner = match owner {
            Some(o) => o,
            None => {
                value_clash = plain_clash(ClashKind::Value, path, m, t, b);
                &value_clash
            }
        };
        let pick = self.pick(&owner.key);
        // A token's own list, such as a font stack, is one value.
        let in_value = path.iter().any(|p| p == "$value");
        if let (false, Some(m), Some(t)) = (in_value, m.and_then(names), t.and_then(names)) {
            let b = b.and_then(names).unwrap_or_default();
            let keep = |id: &str| {
                let has = |list: &[&str]| list.contains(&id);
                // In both, or added by one.
                (has(&m) && has(&t)) || !has(&b)
            };
            let (list, clashed) = merge_order(&b, &m, &t, keep, pick);
            if !clashed {
                return Some(Value::from(list));
            }
        }
        let mut field = clash_field(path, m, t);
        if matches!(owner.kind, ClashKind::Token | ClashKind::Value) {
            // The title already says where it is.
            let rest = field.field.strip_prefix(&owner.title);
            let rest = rest.unwrap_or_default().trim_start_matches('.');
            field.field = if rest.is_empty() { "value" } else { rest }.to_owned();
        }
        self.clash(|| owner.clone(), &owner.key, Some(field));
        match pick {
            Side::Mine => m.cloned(),
            Side::Theirs => t.cloned(),
        }
    }

    /// A screen, or a component (which has one `root` layer). `None` when its
    /// layers can't be told apart, or don't fit together again.
    fn layers(&mut self, b: &Value, m: &Value, t: &Value, rooted: bool) -> Option<Value> {
        let (mut b, mut m, mut t) = (b.clone(), m.clone(), t.clone());
        let document = Clash {
            key: DOCUMENT.into(),
            kind: ClashKind::Document,
            node: None,
            node_type: None,
            title: m["name"].as_str().unwrap_or_default().into(),
            mine: Did::Changed,
            theirs: Did::Changed,
            fields: Vec::new(),
        };
        for (_, group) in AT {
            self.wholes(group, &document, &mut b, &mut m, &mut t);
        }
        let b = Tree::new(b, rooted)?;
        let m = Tree::new(m, rooted)?;
        let t = Tree::new(t, rooted)?;

        let sides = (Some(&b.doc), Some(&m.doc), Some(&t.doc));
        let mut doc = self.fields(&mut Vec::new(), Some(&document), sides)?;
        let comments = self.comments(&document, &b, &m, &t);
        if !comments.is_empty() {
            doc["comments"] = Value::Array(comments);
        }

        let mut plan = Plan::default();
        self.deleted(&b, &m, &t, &mut plan);
        self.added(&b, &m, &t, &mut plan);

        // What is left, and each layer's own fields.
        let mut layers: HashMap<&str, Fields> = HashMap::new();
        let all = m.seq.iter().chain(t.seq.iter().filter(|id| !m.has(id)));
        let alive: Vec<&str> = all
            .map(String::as_str)
            .filter(|id| !plan.dropped.contains(*id))
            .collect();
        for id in &alive {
            let fields = match (m.layers.get(*id), t.layers.get(*id)) {
                (Some(m), Some(t)) => match (plan.take.get(*id), b.layers.get(*id)) {
                    (Some(Side::Theirs), _) => t.fields.clone(),
                    (Some(Side::Mine), _) | (_, None) => m.fields.clone(),
                    (None, Some(b)) => self.layer_fields(id, b, m, t),
                },
                (Some(one), None) | (None, Some(one)) => one.fields.clone(),
                (None, None) => unreachable!("every id is from one of them"),
            };
            layers.insert(id, fields);
        }

        let parents = self.parents(&alive, &b, &m, &t, &plan);
        if rooted && parents.values().filter(|p| p.is_none()).count() != 1 {
            return None;
        }
        let mut children: HashMap<Option<&str>, Vec<String>> = HashMap::new();
        for parent in [None].into_iter().chain(alive.iter().copied().map(Some)) {
            let here = |id: &str| parents.get(id).is_some_and(|p| p.as_deref() == parent);
            let key = parent.map_or(DOCUMENT.into(), layer_key);
            let taken = parent.and_then(|p| plan.take.get(p)).copied();
            let pick = taken.unwrap_or_else(|| self.pick(&key));
            let [bo, mo, to] = [&b, &m, &t].map(|tree| tree.children(parent));
            let (mut order, clashed) = merge_order(&bo, &mo, &to, here, pick);
            if clashed && taken.is_none() {
                let names = |tree: &Tree, ids: &[&str]| {
                    let titles: Vec<String> = ids.iter().map(|id| tree.title(id)).collect();
                    Some(short(&titles.join(", ")))
                };
                let field = ClashField {
                    field: "order".into(),
                    breakpoint: None,
                    state: None,
                    mine: names(&m, &mo),
                    theirs: names(&t, &to),
                };
                let new = || match parent {
                    None => document.clone(),
                    Some(p) => layer_clash(p, &m, &t, Did::Changed, Did::Changed),
                };
                self.clash(new, &key, Some(field));
            }
            // Layers that only ended up here because their frame is gone.
            for id in &alive {
                if here(id) && !order.iter().any(|o| o == id) {
                    order.push((*id).to_owned());
                }
            }
            children.insert(parent, order);
        }

        rebuild(&mut doc, &mut layers, &children, rooted)?;
        Some(doc)
    }

    /// One side can drop a breakpoint or a state while the other changes it. Its
    /// other fields and every layer's overrides there go or stay together. So do
    /// those of a state that each side now describes in a way of its own, such as
    /// one with a design and one with `notNeeded`.
    fn wholes(
        &mut self,
        group: &str,
        document: &Clash,
        b: &mut Value,
        m: &mut Value,
        t: &mut Value,
    ) {
        let mut names: Vec<String> = Vec::new();
        for doc in [&*b, &*m, &*t] {
            let here = doc.get(group).and_then(Value::as_object);
            for name in here.into_iter().flat_map(Map::keys) {
                if !names.contains(name) {
                    names.push(name.clone());
                }
            }
        }
        for name in names {
            let at = |doc: &Value| doc.get(group)?.get(&name).cloned();
            let (base, mine, theirs) = (at(b), at(m), at(t));
            let way = |v: &Option<Value>| {
                let has = |key| v.as_ref().is_some_and(|v| v.get(key).is_some());
                (has("notNeeded"), has("screen"))
            };
            let apart = mine.is_some() && theirs.is_some() && way(&mine) != way(&theirs);
            let added = base.is_none() && mine.is_some() != theirs.is_some();
            if added
                || !apart && mine.is_some() == theirs.is_some()
                || mine == base
                || theirs == base
            {
                if !added && (mine.is_none() || theirs.is_none()) {
                    // Only dropped: nothing in it counts as changed.
                    for doc in [&mut *b, &mut *m, &mut *t] {
                        remove_from(doc, group, &name);
                    }
                }
                continue;
            }
            let text = |v: &Option<Value>| v.as_ref().map(|_| "changed".to_owned());
            let field = ClashField {
                field: format!("{group}.{name}"),
                breakpoint: None,
                state: None,
                mine: text(&mine),
                theirs: text(&theirs),
            };
            self.clash(|| document.clone(), DOCUMENT, Some(field));
            let kept = match self.pick(DOCUMENT) {
                Side::Mine => mine,
                Side::Theirs => theirs,
            };
            for doc in [&mut *b, &mut *m, &mut *t] {
                match &kept {
                    None => remove_from(doc, group, &name),
                    Some(value) => {
                        if doc.get(group).is_none() {
                            doc[group] = Value::Object(Map::new());
                        }
                        doc[group][&name] = value.clone();
                    }
                }
            }
        }
    }

    /// Comments from both sides. Two new ones with the same id are two
    /// comments, and one that somebody answered or edited is not deleted.
    fn comments(&mut self, document: &Clash, b: &Tree, m: &Tree, t: &Tree) -> Vec<Value> {
        fn find<'v>(list: &'v [Value], id: &str) -> Option<&'v Value> {
            list.iter().find(|c| c["id"] == id)
        }
        let id = |c: &Value| c["id"].as_str().unwrap_or_default().to_owned();
        let mut out: Vec<Value> = Vec::new();
        let mut new: Vec<Value> = Vec::new();
        for mine in &m.comments {
            let id = id(mine);
            match (find(&b.comments, &id), find(&t.comments, &id)) {
                (Some(base), None) if base == mine => {}
                (Some(base), Some(theirs)) => {
                    let (mut base, mut mine, mut theirs) =
                        (base.clone(), mine.clone(), theirs.clone());
                    let replies = merge_replies(&mut base, &mut mine, &mut theirs);
                    let mut path = vec!["comments".to_owned(), id];
                    let sides = (Some(&base), Some(&mine), Some(&theirs));
                    if let Some(mut merged) = self.fields(&mut path, Some(document), sides) {
                        if !replies.is_empty() {
                            merged["replies"] = Value::Array(replies);
                        }
                        out.push(merged);
                    }
                }
                (None, Some(theirs)) if theirs != mine => {
                    out.push(mine.clone());
                    new.push(theirs.clone());
                }
                _ => out.push(mine.clone()),
            }
        }
        for theirs in &t.comments {
            let id = id(theirs);
            if find(&m.comments, &id).is_none() && find(&b.comments, &id) != Some(theirs) {
                out.push(theirs.clone());
            }
        }
        for mut comment in new {
            let free = (1..)
                .map(|n| format!("c{n}"))
                .find(|id| find(&out, id).is_none());
            comment["id"] = Value::from(free.expect("there is always another number"));
            out.push(comment);
        }
        out
    }

    /// Layers one side deleted. They go, with everything in them, unless the
    /// other side changed something there.
    fn deleted(&mut self, b: &Tree, m: &Tree, t: &Tree, plan: &mut Plan) {
        for (side, gone, kept) in [(Side::Mine, m, t), (Side::Theirs, t, m)] {
            let deleted = |id: &str| !gone.has(id) && kept.has(id);
            for id in b.seq.iter().filter(|id| deleted(id)) {
                if b.parent(id).is_some_and(deleted) {
                    continue; // Goes with its frame.
                }
                let was = b.subtree(id);
                let now = kept.subtree(id);
                let touched = was.iter().any(|x| {
                    let layer = kept.layers.get(*x);
                    !gone.has(x) && layer.is_some_and(|l| *l != b.layers[*x])
                }) || now
                    .iter()
                    .any(|x| !b.has(x) || (gone.has(x) && kept.parent(x) != b.parent(x)));
                let mut pick = side;
                if touched {
                    let key = layer_key(id);
                    let (mine, theirs) = match side {
                        Side::Mine => (Did::Deleted, Did::Changed),
                        Side::Theirs => (Did::Changed, Did::Deleted),
                    };
                    self.clash(|| layer_clash(id, m, t, mine, theirs), &key, None);
                    pick = self.pick(&key);
                }
                if pick == side {
                    let all = was.iter().chain(&now).filter(|x| !gone.has(x));
                    plan.dropped.extend(all.map(|x| (*x).to_owned()));
                    let stay = now.iter().filter(|x| gone.has(x));
                    plan.parent.extend(stay.map(|x| ((*x).to_owned(), side)));
                } else {
                    let all = now.iter().map(|x| ((*x).to_owned(), side.other()));
                    plan.parent.extend(all);
                }
            }
        }
    }

    /// Layers both sides added with the same id. They are different layers
    /// unless everything about them is the same, and only one can stay.
    fn added(&mut self, b: &Tree, m: &Tree, t: &Tree, plan: &mut Plan) {
        let both = |id: &str| m.has(id) && t.has(id) && !b.has(id);
        for id in m.seq.iter().filter(|id| both(id)) {
            if m.parent(id) == t.parent(id) && m.parent(id).is_some_and(both) {
                continue; // Part of the frame it is in.
            }
            let (mine, theirs) = (m.subtree(id), t.subtree(id));
            if mine == theirs && mine.iter().all(|x| m.layers[*x] == t.layers[*x]) {
                continue;
            }
            let key = layer_key(id);
            let mut clash = layer_clash(id, m, t, Did::Added, Did::Added);
            clash.fields = differences(&m.layers[id].fields, &t.layers[id].fields);
            self.clash(|| clash, &key, None);
            let pick = self.pick(&key);
            let (picked, other, not) = match pick {
                Side::Mine => (m, &theirs, b),
                Side::Theirs => (t, &mine, b),
            };
            for x in other.iter().filter(|x| !picked.has(x) && !not.has(x)) {
                plan.dropped.insert((*x).to_owned());
            }
            for x in mine.iter().chain(&theirs).filter(|x| picked.has(x)) {
                plan.parent.insert((*x).to_owned(), pick);
                if both(x) {
                    plan.take.insert((*x).to_owned(), pick);
                }
            }
        }
    }

    fn layer_fields(&mut self, id: &str, b: &Layer, m: &Layer, t: &Layer) -> Fields {
        let owner = Clash {
            title: title(&m.fields, id),
            ..layer_clash_of(id, &m.fields, Did::Changed, Did::Changed)
        };
        let kind = |l: &Layer| l.fields.get("type").cloned();
        let retyped = kind(m) != kind(t);
        if retyped && m.fields != b.fields && t.fields != b.fields {
            // Fields of two types don't mix.
            let fields = differences(&m.fields, &t.fields);
            self.clash(|| Clash { fields, ..owner }, &layer_key(id), None);
            return match self.pick(&layer_key(id)) {
                Side::Mine => m.fields.clone(),
                Side::Theirs => t.fields.clone(),
            };
        }
        let [b, m, t] = [b, m, t].map(|l| Value::Object(l.fields.clone()));
        let sides = (Some(&b), Some(&m), Some(&t));
        match self.fields(&mut Vec::new(), Some(&owner), sides) {
            Some(Value::Object(fields)) => fields,
            _ => Map::new(),
        }
    }

    /// The frame each layer ends up in, `None` at the top.
    fn parents(
        &mut self,
        alive: &[&str],
        b: &Tree,
        m: &Tree,
        t: &Tree,
        plan: &Plan,
    ) -> HashMap<String, Option<String>> {
        let living: HashSet<&str> = alive.iter().copied().collect();
        // The nearest frame on that side that is still there.
        let on = |side: Side, id: &str| {
            let tree = match side {
                Side::Mine => m,
                Side::Theirs => t,
            };
            let mut parent = tree.parent(id);
            while let Some(p) = parent {
                if living.contains(p) {
                    break;
                }
                parent = tree.parent(p);
            }
            parent.map(str::to_owned)
        };
        let mut moved_by_both = HashSet::new();
        let mut parents = HashMap::new();
        for id in alive {
            let side = match (m.has(id), t.has(id)) {
                (true, false) => Side::Mine,
                (false, true) => Side::Theirs,
                _ => {
                    let (was, mine, theirs) = (b.parent(id), m.parent(id), t.parent(id));
                    if let Some(side) = plan.parent.get(*id) {
                        *side
                    } else if mine == theirs || was == theirs || !b.has(id) {
                        Side::Mine
                    } else if was == mine {
                        Side::Theirs
                    } else {
                        moved_by_both.insert(*id);
                        self.parent_clash(id, m, t);
                        self.pick(&layer_key(id))
                    }
                }
            };
            parents.insert((*id).to_owned(), on(side, id));
        }
        // Each side can put one of two frames inside the other.
        if let Some(ring) = cycle(alive, &parents) {
            let first = ring.iter().min().expect("a cycle has layers").clone();
            if !ring.iter().any(|id| moved_by_both.contains(id.as_str())) {
                self.parent_clash(&first, m, t);
            }
            // One side's frames throughout can't go around in a circle.
            let pick = self.pick(&layer_key(&first));
            for id in alive {
                let has = |side| match side {
                    Side::Mine => m.has(id),
                    Side::Theirs => t.has(id),
                };
                let side = if has(pick) { pick } else { pick.other() };
                parents.insert((*id).to_owned(), on(side, id));
            }
        }
        parents
    }

    fn parent_clash(&mut self, id: &str, m: &Tree, t: &Tree) {
        let name = |tree: &Tree| tree.parent(id).map(|p| tree.title(p));
        let field = ClashField {
            field: "parent".into(),
            breakpoint: None,
            state: None,
            mine: name(m),
            theirs: name(t),
        };
        let new = || layer_clash(id, m, t, Did::Changed, Did::Changed);
        self.clash(new, &layer_key(id), Some(field));
    }
}

/// What to do with layers that a deletion or a clash decides about.
#[derive(Default)]
struct Plan {
    dropped: HashSet<String>,
    /// Take the frame it is in from this side.
    parent: HashMap<String, Side>,
    /// Take all its fields from this side.
    take: HashMap<String, Side>,
}

#[derive(Clone, PartialEq)]
struct Layer {
    parent: Option<String>,
    /// Its fields, without `children`, its overrides under [`AT`], and what it
    /// does under [`DOES`].
    fields: Fields,
}

/// A document with its layers taken apart, so a layer is found wherever it
/// has been moved to.
struct Tree {
    /// Without the layers, their overrides and behavior, and the comments.
    doc: Value,
    layers: HashMap<String, Layer>,
    /// Layer ids in document order.
    seq: Vec<String>,
    order: HashMap<Option<String>, Vec<String>>,
    comments: Vec<Value>,
}

impl Tree {
    /// `None` when two layers share an id.
    fn new(mut doc: Value, rooted: bool) -> Option<Tree> {
        let fields = doc.as_object_mut()?;
        let take = |fields: &mut Fields, key: &str| match fields.shift_remove(key) {
            Some(Value::Array(list)) => list,
            Some(one) => vec![one],
            None => Vec::new(),
        };
        let top = take(fields, if rooted { "root" } else { "children" });
        let comments = take(fields, "comments");
        let mut tree = Tree {
            doc: Value::Null,
            layers: HashMap::new(),
            seq: Vec::new(),
            order: HashMap::new(),
            comments,
        };
        tree.add(top, None)?;
        for (key, group) in AT {
            let Some(Value::Object(entries)) = fields.get_mut(group) else {
                continue;
            };
            for (name, entry) in entries {
                // Any left over are for layers that don't exist.
                let overrides = entry.as_object_mut()?.shift_remove("overrides");
                let Some(Value::Object(mut overrides)) = overrides else {
                    continue;
                };
                for (id, layer) in &mut tree.layers {
                    if let Some(over) = overrides.shift_remove(id) {
                        let at = layer.fields.entry(key).or_insert_with(|| Map::new().into());
                        at[name] = over;
                    }
                }
            }
        }
        let does = fields.get_mut("behavior").and_then(|b| b.get_mut("layers"));
        if let Some(Value::Object(does)) = does {
            for (id, does) in std::mem::take(does) {
                if let Some(layer) = tree.layers.get_mut(owner(&id)) {
                    let all = layer.fields.entry(DOES);
                    all.or_insert_with(|| Map::new().into())[id] = does;
                }
            }
        }
        tree.doc = doc;
        Some(tree)
    }

    fn add(&mut self, nodes: Vec<Value>, parent: Option<&str>) -> Option<()> {
        for node in nodes {
            let Value::Object(mut fields) = node else {
                return None;
            };
            let id = fields.get("id")?.as_str()?.to_owned();
            let children = match fields.shift_remove("children") {
                Some(Value::Array(children)) => children,
                _ => Vec::new(),
            };
            let parent = parent.map(str::to_owned);
            self.seq.push(id.clone());
            self.order
                .entry(parent.clone())
                .or_default()
                .push(id.clone());
            let layer = Layer { parent, fields };
            if self.layers.insert(id.clone(), layer).is_some() {
                return None;
            }
            self.add(children, Some(&id))?;
        }
        Some(())
    }

    fn has(&self, id: &str) -> bool {
        self.layers.contains_key(id)
    }

    fn parent(&self, id: &str) -> Option<&str> {
        self.layers.get(id)?.parent.as_deref()
    }

    fn children(&self, parent: Option<&str>) -> Vec<&str> {
        let ids = self.order.get(&parent.map(str::to_owned));
        ids.into_iter().flatten().map(String::as_str).collect()
    }

    /// The layer and everything in it, in document order.
    fn subtree(&self, id: &str) -> Vec<&str> {
        let Some((id, _)) = self.layers.get_key_value(id) else {
            return Vec::new();
        };
        let mut out = vec![id.as_str()];
        for child in self.children(Some(id)) {
            out.extend(self.subtree(child));
        }
        out
    }

    fn title(&self, id: &str) -> String {
        self.layers
            .get(id)
            .map_or_else(|| id.to_owned(), |l| title(&l.fields, id))
    }
}

/// The layer in the document that has `id`: the instance, for `row/label`.
fn owner(id: &str) -> &str {
    id.split_once('/').map_or(id, |(instance, _)| instance)
}

/// Puts the layers back into the document, their overrides into its breakpoints
/// and states, and what they do into its behavior.
fn rebuild(
    doc: &mut Value,
    layers: &mut HashMap<&str, Fields>,
    children: &HashMap<Option<&str>, Vec<String>>,
    rooted: bool,
) -> Option<()> {
    fn build(
        id: &str,
        layers: &mut HashMap<&str, Fields>,
        children: &HashMap<Option<&str>, Vec<String>>,
        apart: &mut Vec<([String; 4], Value)>,
    ) -> Option<Value> {
        let mut fields = layers.remove(id)?;
        if let Some(Value::Object(all)) = fields.shift_remove(DOES) {
            for (id, does) in all {
                let path = ["behavior".into(), "layers".into(), id, String::new()];
                apart.push((path, does));
            }
        }
        for (key, group) in AT {
            let Some(Value::Object(at)) = fields.shift_remove(key) else {
                continue;
            };
            for (name, mut over) in at {
                let here = children.get(&Some(id)).map_or(&[][..], Vec::as_slice);
                keep_children(&mut over, here);
                if over.as_object().is_some_and(|o| !o.is_empty()) {
                    let path = [group.into(), name, "overrides".into(), id.to_owned()];
                    apart.push((path, over));
                }
            }
        }
        let mut inside = Vec::new();
        for child in children.get(&Some(id)).into_iter().flatten() {
            inside.push(build(child, layers, children, apart)?);
        }
        if !inside.is_empty() {
            fields.insert("children".into(), Value::Array(inside));
        }
        Some(Value::Object(fields))
    }

    let alive: HashSet<String> = layers.keys().map(|id| (*id).to_owned()).collect();
    let mut apart = Vec::new();
    let top = children.get(&None).map_or(&[][..], Vec::as_slice);
    let mut nodes = Vec::new();
    for id in top {
        nodes.push(build(id, layers, children, &mut apart)?);
    }
    if rooted {
        doc["root"] = nodes.pop()?;
    } else if !nodes.is_empty() {
        doc["children"] = Value::Array(nodes);
    }
    if let Some(Value::Object(breakpoints)) = doc.get_mut("breakpoints") {
        for entry in breakpoints.values_mut() {
            keep_children(entry, top);
        }
    }
    if let Some(Value::Object(states)) = doc.get_mut("states") {
        // Focus can't go to a layer that one side deleted.
        for state in states.values_mut().filter_map(Value::as_object_mut) {
            let focus = state.get("focus").and_then(Value::as_str);
            if focus.is_some_and(|id| !alive.contains(owner(id))) {
                state.shift_remove("focus");
            }
        }
    }
    for (path, value) in apart {
        let mut at = &mut *doc;
        for key in path.iter().filter(|key| !key.is_empty()) {
            let fields = at.as_object_mut()?;
            at = fields.entry(key).or_insert_with(|| Map::new().into());
        }
        *at = value;
    }
    Some(())
}

/// An order at a breakpoint can only list layers that are still there.
fn keep_children(fields: &mut Value, children: &[String]) {
    let Some(fields) = fields.as_object_mut() else {
        return;
    };
    if let Some(Value::Array(order)) = fields.get_mut(CHILD_ORDER) {
        order.retain(|id| children.iter().any(|c| id == c));
        if order.is_empty() {
            fields.shift_remove(CHILD_ORDER);
        }
    }
}

fn remove_from(doc: &mut Value, group: &str, name: &str) {
    if let Some(Value::Object(all)) = doc.get_mut(group) {
        all.shift_remove(name);
    }
}

/// Layers whose frames go around in a circle, if there are any.
fn cycle(alive: &[&str], parents: &HashMap<String, Option<String>>) -> Option<Vec<String>> {
    let mut done: HashSet<&str> = HashSet::new();
    for start in alive {
        let mut trail: Vec<&str> = Vec::new();
        let mut at = Some(*start);
        while let Some(id) = at {
            if let Some(i) = trail.iter().position(|t| *t == id) {
                return Some(trail[i..].iter().map(|s| (*s).to_owned()).collect());
            }
            if done.contains(id) {
                break;
            }
            trail.push(id);
            at = parents.get(id).and_then(|p| p.as_deref());
        }
        done.extend(trail);
    }
    None
}

/// Merges two orders of a list without repeats. Items `keep` refuses are left
/// out. True when both moved items in different ways, and `pick` decided.
fn merge_order(
    b: &[&str],
    m: &[&str],
    t: &[&str],
    keep: impl Fn(&str) -> bool,
    pick: Side,
) -> (Vec<String>, bool) {
    let common = |list: &[&str]| -> Vec<String> {
        let all = |id: &&&str| [b, m, t].iter().all(|l| l.contains(id));
        list.iter().filter(all).map(|s| (*s).to_owned()).collect()
    };
    let (was, mine, theirs) = (common(b), common(m), common(t));
    let clashed = mine != was && theirs != was && mine != theirs;
    let side = match () {
        _ if clashed => pick,
        _ if theirs != was => Side::Theirs,
        _ => Side::Mine,
    };
    let (first, second) = match side {
        Side::Mine => (m, t),
        Side::Theirs => (t, m),
    };
    let kept = |list: &[&str]| -> Vec<String> {
        let kept = list.iter().filter(|id| keep(id));
        kept.map(|s| (*s).to_owned()).collect()
    };
    let mut out = kept(first);
    let rest = kept(second);
    for (i, id) in rest.iter().enumerate() {
        if out.contains(id) {
            continue;
        }
        // After the item it follows, and what the other side added there.
        let before = rest[..i].iter().rev();
        let after = before
            .filter_map(|p| out.iter().position(|o| o == p))
            .next();
        let mut at = after.map_or(0, |i| i + 1);
        while after.is_some() && out.get(at).is_some_and(|o| !rest.contains(o)) {
            at += 1;
        }
        out.insert(at, id.clone());
    }
    (out, clashed)
}

/// Two new notes with the same id in a section are two notes, so theirs gets
/// another id.
fn keep_both_notes(b: &mut Value, m: &mut Value, t: &mut Value) {
    for doc in [&mut *b, &mut *m, &mut *t] {
        // Left out when empty, which is not one side deleting the other's.
        if doc.get("notes").is_none() {
            doc["notes"] = Value::Object(Map::new());
        }
    }
    let (Some(was), Some(mine), Some(theirs)) = (
        b["notes"].as_object(),
        m["notes"].as_object(),
        t["notes"].as_object_mut(),
    ) else {
        return;
    };
    let both: Vec<String> = theirs
        .iter()
        .filter(|(id, note)| !was.contains_key(*id) && mine.get(*id).is_some_and(|n| n != *note))
        .map(|(id, _)| id.clone())
        .collect();
    for id in both {
        let taken = |id: &String| {
            [was, mine, theirs]
                .iter()
                .any(|notes| notes.contains_key(id))
        };
        let free = (2..).map(|n| format!("{id}-{n}")).find(|id| !taken(id));
        let note = theirs.shift_remove(&id).expect("listed above");
        theirs.insert(free.expect("there is always another number"), note);
    }
}

/// Takes the replies out of the versions of a comment when both sides only
/// added to them, and returns them all, oldest first.
fn merge_replies(b: &mut Value, m: &mut Value, t: &mut Value) -> Vec<Value> {
    let list = |c: &Value| c["replies"].as_array().cloned().unwrap_or_default();
    let (was, mine, theirs) = (list(b), list(m), list(t));
    if !mine.starts_with(&was) || !theirs.starts_with(&was) {
        return Vec::new();
    }
    let mut new = mine[was.len()..].to_vec();
    for reply in &theirs[was.len()..] {
        if !new.contains(reply) {
            new.push(reply.clone());
        }
    }
    let time = |r: &Value| r["created"].as_str().map(str::to_owned);
    if new.iter().all(|r| time(r).is_some()) {
        new.sort_by_key(time);
    }
    for c in [b, m, t] {
        if let Some(fields) = c.as_object_mut() {
            fields.shift_remove("replies");
        }
    }
    [was, new].concat()
}

/// A list of different strings, such as screen ids.
fn names(value: &Value) -> Option<Vec<&str>> {
    let list: Vec<&str> = value
        .as_array()?
        .iter()
        .map(Value::as_str)
        .collect::<Option<_>>()?;
    let unique: HashSet<&&str> = list.iter().collect();
    (unique.len() == list.len()).then_some(list)
}

fn is_token(value: &Value) -> bool {
    value.get("$value").is_some()
}

/// A DTCG color, such as `{"colorSpace": "srgb", "components": [...]}`.
fn is_color(value: &Value) -> bool {
    value.get("colorSpace").is_some()
}

fn layer_key(id: &str) -> String {
    format!("layer:{id}")
}

fn title(fields: &Fields, id: &str) -> String {
    let text = |key: &str| fields.get(key).and_then(Value::as_str);
    // A layer's text as it reads, without the marks of its spans.
    let spans = fields.get("spans").and_then(Value::as_object);
    let spans = spans.into_iter().flat_map(|all| all.keys());
    let spans = spans.map(|name| (name.clone(), Default::default()));
    let words = text("text").map(|t| crate::spans::read(t, &spans.collect()).text);
    let title = text("name").map(str::to_owned).or(words);
    short(&title.filter(|t| !t.is_empty()).unwrap_or(id.to_owned()))
}

/// As it is now on my side, or on theirs when I don't have it.
fn layer_clash(id: &str, m: &Tree, t: &Tree, mine: Did, theirs: Did) -> Clash {
    let layer = m.layers.get(id).or(t.layers.get(id));
    let none = Map::new();
    layer_clash_of(id, layer.map_or(&none, |l| &l.fields), mine, theirs)
}

fn layer_clash_of(id: &str, fields: &Fields, mine: Did, theirs: Did) -> Clash {
    Clash {
        key: layer_key(id),
        kind: ClashKind::Layer,
        node: Some(id.to_owned()),
        node_type: fields
            .get("type")
            .and_then(|t| serde_json::from_value(t.clone()).ok()),
        title: title(fields, id),
        mine,
        theirs,
        fields: Vec::new(),
    }
}

/// A clash over a token or a setting.
fn plain_clash(
    kind: ClashKind,
    path: &[String],
    m: Option<&Value>,
    t: Option<&Value>,
    b: Option<&Value>,
) -> Clash {
    let path = path.join(".");
    let did = |side: Option<&Value>| match (b, side) {
        (_, None) => Did::Deleted,
        (None, _) => Did::Added,
        _ => Did::Changed,
    };
    let prefix = match kind {
        ClashKind::Token => "token",
        _ => "value",
    };
    Clash {
        key: format!("{prefix}:{path}"),
        kind,
        node: None,
        node_type: None,
        title: path,
        mine: did(m),
        theirs: did(t),
        fields: Vec::new(),
    }
}

fn clash_field(path: &[String], m: Option<&Value>, t: Option<&Value>) -> ClashField {
    let [(at_breakpoint, _), (in_state, _)] = AT;
    let (breakpoint, state, field) = match path {
        [at, name, rest @ ..] if at == at_breakpoint => (Some(name.clone()), None, rest.join(".")),
        [at, name, rest @ ..] if at == in_state => (None, Some(name.clone()), rest.join(".")),
        [at, rest @ ..] if at == DOES => (None, None, format!("behavior.{}", rest.join("."))),
        _ => (None, None, path.join(".")),
    };
    let text = |v: &Value| match v {
        Value::String(s) => short(s),
        Value::Number(n) => n.as_f64().map_or_else(|| n.to_string(), |n| n.to_string()),
        other => match other.get("hex").and_then(Value::as_str) {
            Some(hex) if is_color(other) => hex.to_owned(),
            _ => short(&other.to_string()),
        },
    };
    ClashField {
        field,
        breakpoint,
        state,
        mine: m.map(text),
        theirs: t.map(text),
    }
}

/// Every field two versions of a layer have different.
fn differences(m: &Fields, t: &Fields) -> Vec<ClashField> {
    fn go(path: &mut Vec<String>, m: &Fields, t: &Fields, out: &mut Vec<ClashField>) {
        for key in m.keys().chain(t.keys().filter(|k| !m.contains_key(*k))) {
            path.push(key.clone());
            match (m.get(key), t.get(key)) {
                (Some(Value::Object(m)), Some(Value::Object(t))) => go(path, m, t, out),
                (m, t) if m != t => out.push(clash_field(path, m, t)),
                _ => {}
            }
            path.pop();
        }
    }
    let mut out = Vec::new();
    go(&mut Vec::new(), m, t, &mut out);
    out
}

fn short(text: &str) -> String {
    const MOST: usize = 80;
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(MOST) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line,
    }
}
