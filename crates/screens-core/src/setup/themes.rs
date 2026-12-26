//! Which token files are the dark theme of another one, by their names and by
//! what is in them.

use super::detect::{file_name, parent};
use std::collections::BTreeSet;

const DARK: &str = "dark";

/// For each file, the place of the one whose dark theme it is: a file with the
/// same path but for the word "dark", which is `light` or missing there, and
/// with some of the same tokens. One called only `dark` can also go with the
/// file beside it that has the most of them. `files` are paths with `/`.
pub(super) fn light_files(files: &[(String, &BTreeSet<String>)]) -> Vec<Option<usize>> {
    let shared = |a: usize, b: usize| files[a].1.intersection(files[b].1).count();
    let names: Vec<String> = files.iter().map(|(path, _)| path.to_lowercase()).collect();
    let is_json = |path: &str| path.ends_with(".json");
    let light = |i: usize| {
        let path = &names[i];
        let words = dark_words(path);
        // A stylesheet says in its selectors what is dark.
        if words.is_empty() || !is_json(path) {
            return None;
        }
        let others =
            || (0..files.len()).filter(|j| *j != i && is_json(&names[*j]) && shared(i, *j) > 0);
        let wanted = light_names(path, &words);
        let by_name = wanted.iter().find_map(|w| {
            (0..files.len()).find(|j| names[*j] == *w && *j != i && shared(i, *j) > 0)
        });
        by_name.or_else(|| {
            let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
            let beside = |j: &usize| {
                let (other, _) = names[*j].rsplit_once('/').unwrap_or(("", &names[*j]));
                other == folder && dark_words(&names[*j]).len() < words.len()
            };
            let only_dark = matches!(name, "dark.json" | "dark.tokens.json");
            others()
                .filter(|j| only_dark && beside(j))
                .max_by_key(|j| (shared(i, *j), std::cmp::Reverse(*j)))
        })
    };
    (0..files.len()).map(light).collect()
}

/// Whether a file has another version of the tokens in the file `of` beside it,
/// by its name: `theme-light-hc` of `theme-light`.
pub(super) fn is_variant(path: &str, of: &str) -> bool {
    let (words, plain) = (name_words(path), name_words(of));
    parent(path) == parent(of) && plain.len() < words.len() && plain.is_subset(&words)
}

/// The words in a file's name, in lowercase and without its extension.
pub(super) fn name_words(path: &str) -> BTreeSet<String> {
    let name = file_name(path);
    words(name.rsplit_once('.').map_or(name, |(stem, _)| stem))
}

/// The words in a name, in lowercase: `brandColors` and `brand-colors` have the
/// same.
pub(super) fn words(name: &str) -> BTreeSet<String> {
    let mut spaced = String::new();
    let mut before = ' ';
    for c in name.chars() {
        if c.is_uppercase() && before.is_lowercase() {
            spaced.push(' ');
        }
        spaced.push(c);
        before = c;
    }
    spaced
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Where the word "dark" starts in a path. `darken` and `darkroom` aren't it.
fn dark_words(path: &str) -> Vec<usize> {
    let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
    path.match_indices(DARK)
        .map(|(at, _)| at)
        .filter(|at| {
            edge(path[..*at].chars().next_back()) && edge(path[at + DARK.len()..].chars().next())
        })
        .collect()
}

/// What the light file of a dark one can be called, the likeliest first.
fn light_names(path: &str, words: &[usize]) -> Vec<String> {
    let mut each: Vec<Vec<usize>> = words.iter().map(|w| vec![*w]).collect();
    if words.len() > 1 {
        each.insert(0, words.to_vec());
    }
    let replace = |words: &[usize], with: Option<&str>| {
        let mut path = path.to_owned();
        for at in words.iter().rev() {
            let (mut start, mut end) = (*at, at + DARK.len());
            if with.is_none() {
                // One of the separators around it goes too.
                let before = path[..start].chars().next_back();
                if before.is_some_and(|c| "-_. ".contains(c)) {
                    start -= 1;
                } else if path[end..].starts_with(['-', '_', '.', ' ', '/']) {
                    end += 1;
                }
            }
            path.replace_range(start..end, with.unwrap_or_default());
        }
        path
    };
    let light = each.iter().map(|w| replace(w, Some("light")));
    light.chain(each.iter().map(|w| replace(w, None))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(files: &[&str]) -> Vec<Option<usize>> {
        let tokens = BTreeSet::from(["ink".to_owned()]);
        let files: Vec<_> = files.iter().map(|f| ((*f).to_owned(), &tokens)).collect();
        light_files(&files)
    }

    #[test]
    fn a_dark_file_goes_with_the_light_one_of_its_name() {
        for (dark, light) in [
            ("t/dark.tokens.json", "t/light.tokens.json"),
            ("t/theme-dark.tokens.json", "t/theme-light.tokens.json"),
            ("t/theme.dark.tokens.json", "t/theme.tokens.json"),
            ("t/Dark-Theme.tokens.json", "t/theme.tokens.json"),
            ("finn-dark/a.tokens.json", "finn-light/a.tokens.json"),
            ("dark/a.tokens.json", "a.tokens.json"),
            ("dark/dark.tokens.json", "light/light.tokens.json"),
            ("t/dark.tokens.json", "t/colors.tokens.json"),
        ] {
            assert_eq!(pairs(&[dark, light]), [Some(1), None], "{dark}");
        }
    }

    #[test]
    fn a_variant_has_the_name_of_another_file_and_more() {
        assert!(is_variant("t/theme-light-hc.json", "t/theme-light.json"));
        assert!(is_variant("t/lightContrast.json", "t/light.json"));
        for (path, of) in [
            ("t/theme-light.json", "t/theme-light.json"),
            ("t/theme-light.json", "t/theme-light-hc.json"),
            ("t/theme-light.json", "t/theme-dark.json"),
            ("t/theme-light.json", "u/theme.json"),
        ] {
            assert!(!is_variant(path, of), "{path}");
        }
    }

    #[test]
    fn other_files_go_with_none() {
        for files in [
            ["t/dark-hc.tokens.json", "t/light.tokens.json"],
            ["t/darken.tokens.json", "t/lighten.tokens.json"],
            ["t/brand-dark.tokens.json", "t/colors.tokens.json"],
            ["t/dark.tokens.json", "u/colors.tokens.json"],
            ["t/dark.css", "t/light.css"],
        ] {
            assert_eq!(pairs(&files), [None, None], "{files:?}");
        }
        // Without a token in common, it isn't the same theme's.
        let (a, b) = (BTreeSet::from(["a".into()]), BTreeSet::from(["b".into()]));
        let files = [
            ("dark.tokens.json".into(), &a),
            ("light.tokens.json".into(), &b),
        ];
        assert_eq!(light_files(&files), [None, None]);
    }
}
