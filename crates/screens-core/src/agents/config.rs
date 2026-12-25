//! Adds Screens to an agent's config file, for a person who approved it.
//!
//! [`plan`] reads the file and says exactly what would change. Only
//! [`Change::write`] writes, and only what the plan said. No front end for
//! agents may offer this: an agent must not change its own config with it.

use super::{AgentSetup, Step};
use jsonc_parser::ParseOptions;
use jsonc_parser::cst::{CstInputValue, CstObject, CstObjectProp, CstRootNode};
use serde::Serialize;
use serde_json::{Value as Json, json};
use std::io::{ErrorKind, Write};
use std::path::{Component, Path, PathBuf};

const SERVERS: &str = "mcpServers";
const NAME: &str = "screens";

/// Why a config file is left as it is.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("{0} is set up by its own command, which Screens leaves for you to run")]
    OwnCommand(&'static str),
    #[error("your home folder can't be found")]
    NoHome,
    #[error("{file} can't be read: {reason}")]
    Unreadable { file: String, reason: String },
    #[error("{file} can't be changed safely: {reason}")]
    Unsafe { file: String, reason: String },
    #[error("{0} changed in the meantime, so nothing was written. Try again")]
    Changed(String),
    #[error("{file} can't be written: {reason}")]
    Unwritable { file: String, reason: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    /// The file doesn't exist yet.
    Create,
    /// The file has no entry for Screens.
    Add,
    /// The file has a different entry for Screens.
    Replace,
    /// Screens is already there, for this project. Nothing changes.
    Keep,
}

/// What would change in one config file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Change {
    pub action: Action,
    /// The file as the setup names it, such as `~/.cursor/mcp.json`.
    pub file: String,
    /// The file that is really written.
    #[serde(serialize_with = "as_text")]
    pub path: PathBuf,
    /// Whether `file` leads to `path` through a link.
    pub link: bool,
    /// The first line that changes, from 1.
    pub line: usize,
    /// The lines that go away, and the ones that come in their place.
    pub removed: Vec<String>,
    pub added: Vec<String>,
    /// Where `file` is without following links.
    #[serde(skip)]
    named: PathBuf,
    #[serde(skip)]
    before: Option<String>,
    #[serde(skip)]
    after: String,
}

/// What would add this setup to its config file. Writes nothing. `home` is the
/// person's home folder, which `~` stands for.
pub fn plan(setup: &AgentSetup, home: Option<&Path>) -> Result<Change, ConfigError> {
    let step = setup.steps.iter().find_map(|step| match step {
        Step::File { file, config, .. } => Some((file, config)),
        Step::Command { .. } => None,
    });
    let (file, config) = step.ok_or(ConfigError::OwnCommand(setup.name))?;
    let (base, inside) = match file.strip_prefix("~/") {
        Some(rest) => {
            let home = home.filter(|h| h.is_absolute() && h.is_dir());
            (home.ok_or(ConfigError::NoHome)?, PathBuf::from(rest))
        }
        None => {
            let inside = Path::new(file).strip_prefix(&setup.base);
            let inside = inside.expect("a team's file is in the repository");
            (setup.base.as_path(), inside.to_path_buf())
        }
    };
    let named = base.join(&inside);
    let path = resolve(&named, file)?;
    if setup.team {
        let top = base.canonicalize().map_err(|e| unreadable(file, e))?;
        if !path.starts_with(&top) {
            let to = path.display();
            let reason = format!("it is a link to {to}, which is outside the repository");
            return Err(unsafe_to_change(file, reason));
        }
    }
    let before = read(&path, file)?;
    let (action, after) = edit(before.as_deref(), &config[SERVERS][NAME], file)?;
    let (line, removed, added) = difference(before.as_deref().unwrap_or_default(), &after);
    Ok(Change {
        action,
        file: file.clone(),
        path,
        link: has_link(base, &inside),
        line,
        removed,
        added,
        named,
        before,
        after,
    })
}

impl Change {
    /// Makes the change, all at once, unless the file is no longer what the
    /// plan was made from.
    pub fn write(&self) -> Result<(), ConfigError> {
        if self.action == Action::Keep {
            return Ok(());
        }
        let file = &self.file;
        if resolve(&self.named, file)? != self.path || read(&self.path, file)? != self.before {
            return Err(ConfigError::Changed(file.clone()));
        }
        let unwritable = |e: std::io::Error| ConfigError::Unwritable {
            file: file.clone(),
            reason: e.to_string(),
        };
        let folder = self.path.parent().expect("a file is in a folder");
        std::fs::create_dir_all(folder).map_err(unwritable)?;
        let mut builder = tempfile::Builder::new();
        builder.prefix(".screens-");
        // A new file gets the permissions any program would give it, not the
        // private ones of a temporary file.
        #[cfg(unix)]
        builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o666));
        let mut new = builder.tempfile_in(folder).map_err(unwritable)?;
        if self.before.is_some() {
            let old = std::fs::metadata(&self.path).map_err(unwritable)?;
            let permissions = old.permissions();
            let kept = new.as_file().set_permissions(permissions);
            kept.map_err(unwritable)?;
        }
        new.write_all(self.after.as_bytes()).map_err(unwritable)?;
        new.as_file().sync_all().map_err(unwritable)?;
        if self.before.is_some() {
            new.persist(&self.path).map_err(|e| unwritable(e.error))?;
        } else if let Err(e) = new.persist_noclobber(&self.path) {
            return Err(match e.error.kind() {
                ErrorKind::AlreadyExists => ConfigError::Changed(file.clone()),
                _ => unwritable(e.error),
            });
        }
        Ok(())
    }
}

/// Any path can be shown, even one that isn't valid text.
fn as_text<S: serde::Serializer>(path: &Path, to: S) -> Result<S::Ok, S::Error> {
    to.collect_str(&path.display())
}

fn unreadable(file: &str, reason: impl ToString) -> ConfigError {
    ConfigError::Unreadable {
        file: file.into(),
        reason: reason.to_string(),
    }
}

fn unsafe_to_change(file: &str, reason: impl ToString) -> ConfigError {
    ConfigError::Unsafe {
        file: file.into(),
        reason: reason.to_string(),
    }
}

/// Where `path` really is, following links, whether or not it exists yet.
fn resolve(path: &Path, file: &str) -> Result<PathBuf, ConfigError> {
    let mut missing = Vec::new();
    let mut existing = path;
    loop {
        match existing.symlink_metadata() {
            Ok(_) => break,
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(unreadable(file, e)),
        }
        let (Some(parent), Some(name)) = (existing.parent(), existing.file_name()) else {
            return Err(unreadable(file, "its folder can't be found"));
        };
        missing.push(name);
        existing = parent;
    }
    let real = existing.canonicalize().map_err(|e| match e.kind() {
        ErrorKind::NotFound => {
            let link = existing.display();
            unsafe_to_change(file, format!("{link} is a link to something missing"))
        }
        _ => unreadable(file, e),
    })?;
    Ok(missing
        .iter()
        .rev()
        .fold(real, |path, name| path.join(name)))
}

/// Whether any part of `inside`, from `base`, is a link.
fn has_link(base: &Path, inside: &Path) -> bool {
    let mut path = base.to_path_buf();
    inside.components().any(|part: Component| {
        path.push(part);
        path.is_symlink()
    })
}

/// The file's text, or nothing when there is no file.
fn read(path: &Path, file: &str) -> Result<Option<String>, ConfigError> {
    let info = match path.metadata() {
        Ok(info) => info,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(unreadable(file, e)),
    };
    // Reading a pipe or a device could wait forever.
    if !info.is_file() {
        return Err(unsafe_to_change(file, "it isn't a file"));
    }
    // Replacing a file gets around its being read-only.
    if info.permissions().readonly() {
        return Err(unsafe_to_change(file, "it is read-only"));
    }
    let bytes = std::fs::read(path).map_err(|e| unreadable(file, e))?;
    let text = String::from_utf8(bytes);
    let text = text.map_err(|_| unsafe_to_change(file, "it isn't UTF-8 text"))?;
    Ok(Some(text))
}

/// The JSON these files hold: comments and trailing commas, and nothing else
/// that JSON doesn't have.
fn options() -> ParseOptions {
    ParseOptions {
        allow_comments: true,
        allow_trailing_commas: true,
        allow_loose_object_property_names: false,
        allow_missing_commas: false,
        allow_single_quoted_strings: false,
        allow_hexadecimal_numbers: false,
        allow_unary_plus_numbers: false,
        allow_bare_decimal_point_numbers: false,
        allow_non_finite_numbers: false,
        allow_extended_string_escapes: false,
    }
}

/// The text with `entry` as the server for Screens, and everything else as it was.
fn edit(before: Option<&str>, entry: &Json, file: &str) -> Result<(Action, String), ConfigError> {
    let Some(before) = before.filter(|b| !b.trim().is_empty()) else {
        let config = json!({ SERVERS: { NAME: entry } });
        let text = serde_json::to_string_pretty(&config).expect("serializable");
        let action = before.map_or(Action::Create, |_| Action::Add);
        return Ok((action, text + "\n"));
    };
    let refuse = |reason: &str| Err(unsafe_to_change(file, reason));
    let (mark, text) = match before.strip_prefix('\u{feff}') {
        Some(text) => ("\u{feff}", text),
        None => ("", before),
    };
    let parse = |text: &str| {
        let root = CstRootNode::parse(text, &options());
        root.map_err(|e| unsafe_to_change(file, format!("it isn't valid JSON ({e})")))
    };
    let root = parse(text)?;
    let Some(top) = root.object_value() else {
        return refuse("it doesn't hold a JSON object");
    };
    let mut wanted = top.to_serde_value().unwrap_or_default();
    let servers = match only(&top, SERVERS) {
        Err(()) => return refuse("it has \"mcpServers\" more than once"),
        Ok(None) => None,
        Ok(Some(found)) => match found.object_value() {
            Some(servers) => Some(servers),
            None => return refuse("its \"mcpServers\" isn't a JSON object"),
        },
    };
    let current = match servers.as_ref().map(|s| only(s, NAME)) {
        Some(Err(())) => return refuse("it has \"screens\" more than once"),
        Some(Ok(current)) => current,
        None => None,
    };
    let action = match (&current, servers) {
        (Some(current), _) => {
            let value = current.value().and_then(|v| v.to_serde_value());
            if value.is_some_and(|v| same_server(&v, entry)) {
                return Ok((Action::Keep, before.to_owned()));
            }
            current.set_value(input(entry));
            Action::Replace
        }
        (None, Some(servers)) => {
            servers.append(NAME, input(entry));
            Action::Add
        }
        (None, None) => {
            top.append(SERVERS, input(&json!({ NAME: entry })));
            Action::Add
        }
    };

    // Read back, so that a mistake here can't break someone's other servers.
    let after = root.to_string();
    wanted[SERVERS][NAME] = entry.clone();
    let is_plain = |text: &str| serde_json::from_str::<Json>(text).is_ok();
    let read_back = parse(&after)?.to_serde_value();
    if read_back != Some(wanted) || (is_plain(text) && !is_plain(&after)) {
        return refuse("Screens can't be added without changing something else in it");
    }
    Ok((action, format!("{mark}{after}")))
}

/// The property with this name. An error when there are several, as programs
/// don't agree on which one counts.
fn only(object: &CstObject, name: &str) -> Result<Option<CstObjectProp>, ()> {
    let mut found = object.properties().into_iter();
    let mut found = found.by_ref().filter(|p| {
        let decoded = p.name().and_then(|n| n.decoded_value().ok());
        decoded.as_deref() == Some(name)
    });
    match (found.next(), found.next()) {
        (_, Some(_)) => Err(()),
        (first, None) => Ok(first),
    }
}

/// Whether an entry already starts Screens for the same project. It can have
/// settings of its own, which are the person's to keep.
fn same_server(current: &Json, wanted: &Json) -> bool {
    let local = matches!(
        current.get("type").map(Json::as_str),
        None | Some(Some("stdio" | "local"))
    );
    local
        && ["command", "args"]
            .iter()
            .all(|k| current.get(k) == wanted.get(k))
}

fn input(value: &Json) -> CstInputValue {
    match value {
        Json::Null => CstInputValue::Null,
        Json::Bool(b) => CstInputValue::Bool(*b),
        Json::Number(n) => CstInputValue::Number(n.to_string()),
        Json::String(s) => CstInputValue::String(s.clone()),
        Json::Array(items) => CstInputValue::Array(items.iter().map(input).collect()),
        Json::Object(map) => {
            CstInputValue::Object(map.iter().map(|(k, v)| (k.clone(), input(v))).collect())
        }
    }
}

/// The lines that differ: where they start, the old ones and the new ones. An
/// entry is all in one place, so one run of lines covers it. Lines around it are
/// left out, as other servers' entries can hold passwords.
fn difference(before: &str, after: &str) -> (usize, Vec<String>, Vec<String>) {
    let (old, new): (Vec<_>, Vec<_>) = (before.lines().collect(), after.lines().collect());
    let same =
        |pairs: &mut dyn Iterator<Item = (&&str, &&str)>| pairs.take_while(|(a, b)| a == b).count();
    let start = same(&mut old.iter().zip(&new));
    let mut end = same(&mut old[start..].iter().rev().zip(new[start..].iter().rev()));
    // The entry before ends in the same bracket as the new one. Show that one
    // getting its comma, and not as if it were the end of the new entry.
    let gets_comma = |line: &&str| new[start].strip_suffix(',') == Some(*line);
    if end > 0 && start + end == old.len() && old.get(start).is_some_and(gets_comma) {
        end -= 1;
    }
    let own = |lines: &[&str]| lines.iter().map(|l| (*l).to_owned()).collect();
    (
        start + 1,
        own(&old[start..old.len() - end]),
        own(&new[start..new.len() - end]),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry() -> Json {
        json!({ "command": "screens", "args": ["mcp", "-C", "/a \"b\""] })
    }

    fn edited(before: &str) -> (Action, String) {
        edit(Some(before), &entry(), "f").unwrap()
    }

    fn refused(before: &str) -> String {
        edit(Some(before), &entry(), "f").unwrap_err().to_string()
    }

    #[test]
    fn everything_else_in_the_file_stays() {
        let before = r#"// Mine
{
    /* theme */ "theme": "dark", // keep
    "mcpServers": {
        // Work
        "other": { "command": "x", "env": { "KEY": "1e400" } } // last
    },
    "size": 1.50
}
"#;
        let (action, after) = edited(before);
        assert_eq!(action, Action::Add);
        let expected = before.replace(
            r#""1e400" } } // last"#,
            r#""1e400" } }, // last
        "screens": {
            "command": "screens",
            "args": ["mcp", "-C", "/a \"b\""]
        }"#,
        );
        assert_eq!(after, expected);
        let (_, removed, added) = difference(before, &after);
        assert_eq!((removed.len(), added.len()), (1, 5));
        // Once there, it is left alone.
        assert_eq!(edited(&after), (Action::Keep, after));
    }

    #[test]
    fn line_ends_indents_and_marks_stay() {
        let before = "\u{feff}{\r\n\t\"a\": 1\r\n}\r\n";
        let (_, after) = edited(before);
        assert!(after.starts_with("\u{feff}{\r\n\t\"a\": 1,\r\n\t\"mcpServers\": {\r\n\t\t"));
        assert!(after.ends_with("}\r\n}\r\n"), "{after:?}");
        assert_eq!(after.matches('\n').count(), after.matches("\r\n").count());
    }

    #[test]
    fn files_with_little_in_them_are_filled_in() {
        for before in ["", " \n", "{}", "{ \"mcpServers\": {} }", "// none\n{\n}\n"] {
            let (action, after) = edited(before);
            assert_eq!(action, Action::Add);
            assert!(after.contains("\"screens\": {"), "{after}");
        }
        let trailing = "{\n  \"mcpServers\": {\n    \"a\": {},\n  },\n}\n";
        assert!(edited(trailing).1.contains("\"a\": {},\n    \"screens\""));
    }

    #[test]
    fn an_entry_with_its_own_settings_is_the_persons() {
        let mut own = entry();
        own["type"] = json!("local");
        own["env"] = json!({ "A": "b" });
        let file = |server: &Json| json!({ "mcpServers": { "screens": server } }).to_string();
        assert_eq!(edited(&file(&own)).0, Action::Keep);

        own["args"][2] = json!("/elsewhere");
        own["trust"] = json!(true);
        let (action, after) = edited(&file(&own));
        assert_eq!(action, Action::Replace);
        // Nothing the old one had skips approval for the new one.
        let after: Json = serde_json::from_str(&after).unwrap();
        assert_eq!(after["mcpServers"]["screens"], entry());

        let remote = json!({ "type": "http", "command": "screens", "args": entry()["args"] });
        assert_eq!(edited(&file(&remote)).0, Action::Replace);
    }

    #[test]
    fn files_that_are_unclear_are_refused() {
        for (before, reason) in [
            ("{ \"mcpServers\": ", "isn't valid JSON"),
            ("{ mcpServers: {} }", "isn't valid JSON"),
            ("{} {}", "isn't valid JSON"),
            ("[]", "JSON object"),
            ("// nothing", "JSON object"),
            ("{ \"mcpServers\": [] }", "isn't a JSON object"),
            ("{ \"mcpServers\": null }", "isn't a JSON object"),
            (
                "{ \"mcpServers\": {}, \"mcp\\u0053ervers\": {} }",
                "more than once",
            ),
            (
                "{ \"mcpServers\": { \"screens\": 1, \"screens\": 2 } }",
                "more than once",
            ),
        ] {
            let error = refused(before);
            assert!(error.contains(reason), "{before}: {error}");
        }
    }

    #[test]
    fn a_file_that_changed_since_the_plan_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let harness = super::super::Harness::VsCode;
        let setup = super::super::agent_setup(harness, dir.path(), false).unwrap();
        let file = dir.path().join(".copilot/mcp-config.json");
        let plan = || plan(&setup, Some(dir.path())).unwrap();
        // Made in the meantime, then edited, then removed.
        let change = plan();
        std::fs::create_dir(dir.path().join(".copilot")).unwrap();
        std::fs::write(&file, "{}").unwrap();
        assert!(matches!(change.write(), Err(ConfigError::Changed(_))));
        let change = plan();
        std::fs::write(&file, "{ }").unwrap();
        assert!(matches!(change.write(), Err(ConfigError::Changed(_))));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ }");
        let change = plan();
        std::fs::remove_file(&file).unwrap();
        assert!(matches!(change.write(), Err(ConfigError::Changed(_))));
        assert!(!file.exists());
        plan().write().unwrap();
        assert_eq!(plan().action, Action::Keep);
    }

    #[test]
    fn the_lines_shown_are_whole_entries() {
        let before = "{\n  \"mcpServers\": {\n    \"a\": {\n      \"b\": 1\n    }\n  }\n}\n";
        let (line, removed, added) = difference(before, &edited(before).1);
        assert_eq!((line, removed), (5, vec!["    }".to_owned()]));
        assert_eq!((&*added[0], added[1].trim()), ("    },", "\"screens\": {"));
        assert_eq!(added.last().unwrap(), "    }");
    }
}
