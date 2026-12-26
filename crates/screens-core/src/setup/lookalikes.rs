//! Files that look like they have an app's colors and sizes in a form Screens
//! can't import, by their names alone. Nothing in them is read, so what is said
//! about them is what they look like, not what they are.

use super::detect::file_name;
use crate::import::GUIDE;
use serde::Serialize;

/// Files of one kind that look like tokens.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LooksLikeTokens {
    pub kind: Kind,
    /// The first few, or the asset catalogs with color sets, relative to the
    /// scanned folder.
    pub files: Vec<String>,
    /// All of them: files, or color sets.
    pub count: usize,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    XcodeColorSets,
    AndroidResources,
    Sass,
    JavaScript,
    Swift,
    Kotlin,
}

/// What to tell someone whose tokens can't be imported.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TokenHelp {
    pub text: String,
    /// A page with what to do.
    pub link: String,
}

const MOST_FILES: usize = 3;

/// A color set in an asset catalog, by its folder: the catalog's path.
pub(super) fn color_set(folder: &str) -> Option<&str> {
    folder.strip_suffix(".colorset")?;
    let end = folder.find(".xcassets/")? + ".xcassets".len();
    Some(&folder[..end])
}

/// What a file looks like, from its path.
pub(super) fn looks_like(path: &str) -> Option<Kind> {
    let (stem, extension) = file_name(path).rsplit_once('.')?;
    let folder = path.rsplit('/').nth(1).unwrap_or_default();
    let name: String = stem
        .chars()
        .filter(|c| !"-_+ ".contains(*c))
        .collect::<String>()
        .to_lowercase();
    let is = |names: &[&str]| names.contains(&name.as_str());
    let ends = |names: &[&str]| names.iter().any(|n| name.ends_with(n));
    let common = is(&[
        "theme",
        "themes",
        "color",
        "colors",
        "colours",
        "typography",
        "spacing",
        "designsystem",
    ]) || ends(&["tokens", "palette"]);
    match extension {
        "xml" => {
            (folder == "values" || folder.starts_with("values-"))
                && is(&[
                    "color", "colors", "dimen", "dimens", "theme", "themes", "tokens",
                ])
        }
        "scss" | "sass" => common || is(&["vars"]) || ends(&["variables", "colors"]),
        "js" | "mjs" | "cjs" | "ts" | "mts" | "jsx" | "tsx" => {
            common || stem == "tailwind.config" || ends(&["colors"])
        }
        "swift" | "kt" => common || ends(&["theme", "colors"]),
        _ => false,
    }
    .then_some(match extension {
        "xml" => Kind::AndroidResources,
        "scss" | "sass" => Kind::Sass,
        "swift" => Kind::Swift,
        "kt" => Kind::Kotlin,
        _ => Kind::JavaScript,
    })
}

/// Counts one more of a kind. `file` is what to name it by.
pub(super) fn add(found: &mut Vec<LooksLikeTokens>, kind: Kind, file: &str) {
    let at = match found.binary_search_by_key(&kind, |f| f.kind) {
        Ok(at) => at,
        Err(at) => {
            let none = LooksLikeTokens {
                kind,
                files: Vec::new(),
                count: 0,
            };
            found.insert(at, none);
            at
        }
    };
    let entry = &mut found[at];
    entry.count += 1;
    if entry.files.len() < MOST_FILES && !entry.files.iter().any(|f| f == file) {
        entry.files.push(file.to_owned());
    }
}

impl LooksLikeTokens {
    fn text(&self) -> String {
        let first = &self.files[0];
        if self.kind == Kind::XcodeColorSets {
            let sets = match self.count {
                1 => "1 color set".into(),
                n => format!("{n} color sets"),
            };
            return match self.files.len() {
                1 => format!("{first} has {sets}."),
                _ => format!("{first} and other asset catalogs have {sets}."),
            };
        }
        let what = match self.kind {
            Kind::XcodeColorSets | Kind::AndroidResources => "Android resources",
            Kind::Sass => "Sass variables",
            Kind::JavaScript => "a JavaScript or TypeScript theme",
            Kind::Swift => "a Swift theme",
            Kind::Kotlin => "a Kotlin theme",
        };
        match self.count {
            1 => format!("{first} looks like {what}."),
            2 => format!("{first} and 1 other file look like {what}."),
            n => format!("{first} and {} other files look like {what}.", n - 1),
        }
    }
}

/// What to say about them, when there is nothing to import.
pub(super) fn help(found: &[LooksLikeTokens]) -> Option<TokenHelp> {
    if found.is_empty() {
        return None;
    }
    let mut text: Vec<String> = found.iter().map(LooksLikeTokens::text).collect();
    text.push(
        "Screens can’t read tokens from these. Ask an agent to convert them, or start without tokens."
            .into(),
    );
    Some(TokenHelp {
        text: text.join(" "),
        link: GUIDE.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_known_by_name() {
        for (path, kind) in [
            ("app/src/main/res/values/colors.xml", Kind::AndroidResources),
            ("res/values-night/themes.xml", Kind::AndroidResources),
            ("styles/_variables.scss", Kind::Sass),
            ("a/_brand-colors.sass", Kind::Sass),
            ("src/theme.ts", Kind::JavaScript),
            ("src/design-tokens.js", Kind::JavaScript),
            ("tailwind.config.mjs", Kind::JavaScript),
            ("App/AppTheme.swift", Kind::Swift),
            ("ui/theme/Color.kt", Kind::Kotlin),
        ] {
            assert_eq!(looks_like(path), Some(kind), "{path}");
        }
        for path in [
            "res/values/strings.xml",
            "res/layout/colors.xml",
            "src/useTheme.ts",
            "src/theme.test.ts",
            "src/ThemeProvider.tsx",
            "theme.json",
            "README",
            "styles/button.scss",
        ] {
            assert_eq!(looks_like(path), None, "{path}");
        }
        assert_eq!(
            color_set("App/A.xcassets/Brand/Ink.colorset"),
            Some("App/A.xcassets")
        );
        assert_eq!(color_set("App/Ink.colorset"), None);
        assert_eq!(color_set("App/A.xcassets/Logo.imageset"), None);
    }
}
