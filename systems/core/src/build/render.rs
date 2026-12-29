use super::{Aliases, Format, Naming, Target, identifier};
use crate::tokens::{TokenSet, token_ref};
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

impl Target {
    fn name(&self, path: &str) -> Result<String> {
        let naming = self.naming.unwrap_or(match self.format {
            Format::Json => Naming::Path,
            Format::Css => Naming::Kebab,
        });
        let mut name = self.prefix.clone();
        match naming {
            Naming::Path => {
                ensure!(
                    matches!(self.format, Format::Json),
                    "path naming requires JSON"
                );
                name.push_str(path);
            }
            Naming::Kebab | Naming::Snake => {
                let sep = if matches!(naming, Naming::Kebab) {
                    "-"
                } else {
                    "_"
                };
                let parts = path
                    .split(|c: char| !c.is_ascii_alphanumeric())
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>();
                ensure!(!parts.is_empty(), "cannot transform name {path}");
                name.push_str(&parts.join(sep).to_ascii_lowercase());
            }
        }
        Ok(name)
    }

    pub(super) fn render(&self, set: &TokenSet) -> Result<String> {
        ensure!(
            self.prefix.is_empty() || identifier(&self.prefix),
            "invalid prefix"
        );
        let mut names = BTreeMap::new();
        let mut used = BTreeSet::new();
        for path in set.tokens.keys() {
            if !self.include.is_empty()
                && !self
                    .include
                    .iter()
                    .any(|p| path == p || path.strip_prefix(p).is_some_and(|s| s.starts_with('.')))
            {
                continue;
            }
            let name = self.name(path)?;
            ensure!(
                used.insert(name.clone()),
                "duplicate transformed name {name}"
            );
            names.insert(path.as_str(), name);
        }
        ensure!(!names.is_empty(), "no tokens matched");
        let mut json = BTreeMap::new();
        let mut css = String::from(":root {\n");
        for (&path, name) in &names {
            let value = &set.tokens[path].value;
            match self.format {
                Format::Json => {
                    let v = self.json_value(value, set, &names, 0)?;
                    json.insert(name, v);
                }
                Format::Css => {
                    let reference = value.as_str().and_then(token_ref);
                    let text = if let (Aliases::Preserve, Some(key)) = (self.aliases, reference) {
                        format!("var(--{})", included(&names, key)?)
                    } else {
                        css_value(set, path)?
                    };
                    css.push_str(&format!("  --{name}: {text};\n"));
                }
            }
        }
        Ok(match self.format {
            Format::Css => css + "}\n",
            Format::Json => serde_json::to_string_pretty(&json)? + "\n",
        })
    }

    // Composite values can contain aliases below the top-level token.
    fn json_value(
        &self,
        value: &Value,
        set: &TokenSet,
        names: &BTreeMap<&str, String>,
        depth: usize,
    ) -> Result<Value> {
        ensure!(depth < 128, "cyclic or deeply nested token value");
        if let Some(key) = value.as_str().and_then(token_ref) {
            return match self.aliases {
                Aliases::Preserve => Ok(Value::String(format!("{{{}}}", included(names, key)?))),
                Aliases::Resolve => self.json_value(set.resolve(key)?.1, set, names, depth + 1),
            };
        }
        let mut out = value.clone();
        match &mut out {
            Value::Object(fields) => {
                for item in fields.values_mut() {
                    *item = self.json_value(item, set, names, depth + 1)?;
                }
            }
            Value::Array(items) => {
                for item in items {
                    *item = self.json_value(item, set, names, depth + 1)?;
                }
            }
            _ => {}
        }
        Ok(out)
    }
}

fn included<'a>(names: &'a BTreeMap<&str, String>, key: &str) -> Result<&'a str> {
    names
        .get(key)
        .map(String::as_str)
        .with_context(|| format!("alias target {key} was filtered out"))
}

fn css_value(set: &TokenSet, path: &str) -> Result<String> {
    let (number, unit) = match set.kind_of(path)?.as_deref() {
        Some("color") => return Ok(set.color(path)?.to_hex()),
        Some("dimension") => (set.dimension(path)?, "px"),
        Some("number" | "fontWeight") => (set.number(path)?, ""),
        Some("duration") => (set.duration(path)?, "ms"),
        _ => bail!("unsupported CSS token {path}, filter it out or choose JSON"),
    };
    ensure!(number.is_finite(), "non-finite CSS value for {path}");
    Ok(format!("{number}{unit}"))
}
