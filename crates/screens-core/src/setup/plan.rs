//! Turns what a person decided into a setup to create. For front ends that get
//! the answers in one go, such as command-line flags or an agent's request.

use super::{
    Choices, Content, Found, Platform, SetupError, Suggestion, TokenSource, code_root,
    default_parent, folder_in, in_the_way, suggest,
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// What a person decided. Everything left out is suggested.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Answers {
    pub name: Option<String>,
    /// The project folder itself. A relative one starts at the scanned folder.
    pub folder: Option<PathBuf>,
    /// See [`Choices`].
    pub apps: Vec<String>,
    /// See [`Choices`].
    pub platforms: Vec<Platform>,
    pub tokens: Option<TokenChoice>,
    /// The files to import, as the scan names them. Implies `tokens: import`.
    pub token_files: Vec<String>,
    pub start: Option<Start>,
    /// Whether to link to the code with `codeRoot`. Left out, a project for an
    /// app that was found does.
    pub link_code: Option<bool>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TokenChoice {
    Import,
    Starter,
    None,
}

/// What the project has in it to begin with, as [`Content`] by one name.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Start {
    /// The starter screens.
    Starter,
    Form,
    List,
    Blank,
}

/// The suggestion for what was found, with the answers in it. Its setup is
/// ready for [`super::create`], unless something is `in_the_way`. Writes nothing.
pub fn plan(found: &Found, answers: &Answers) -> Result<Suggestion, SetupError> {
    let choices = Choices {
        apps: answers.apps.clone(),
        platforms: answers.platforms.clone(),
    };
    let parent = default_parent(&found.root);
    let mut s = suggest(found, &parent, &choices)?;
    let mut answered = Vec::new();
    if let Some(name) = &answers.name {
        s.setup.name = name.trim().to_owned();
        answered.push("name");
    }
    s.setup.folder = match &answers.folder {
        Some(folder) => crate::modes::tidy(&found.root.join(folder)),
        None => folder_in(&parent, &s.setup.name),
    };

    let chosen = match (answers.tokens, answers.token_files.is_empty()) {
        (Some(TokenChoice::Starter | TokenChoice::None), false) => {
            return Err(SetupError::invalid(
                "tokenFiles",
                "files are only for importing tokens",
            ));
        }
        (None, false) => Some(TokenChoice::Import),
        (tokens, _) => tokens,
    };
    if let Some(chosen) = chosen {
        s.setup.tokens = match chosen {
            TokenChoice::Starter => TokenSource::Starter,
            TokenChoice::None => TokenSource::None,
            TokenChoice::Import => import(found, &s.setup.tokens, &answers.token_files)?,
        };
        answered.push("tokens");
    }
    // The starter screens and templates are drawn with the starter tokens.
    s.setup.content = match answers.start {
        Some(Start::Starter) => Content::Starter,
        Some(Start::Form) => Content::Template { id: "form".into() },
        Some(Start::List) => Content::Template { id: "list".into() },
        Some(Start::Blank) => Content::Blank,
        None if s.setup.tokens == TokenSource::Starter => Content::Starter,
        None => Content::Blank,
    };
    if s.setup.content != Content::Blank && s.setup.tokens != TokenSource::Starter {
        return Err(SetupError::invalid(
            "start",
            "starter screens and templates need the starter tokens; use `blank`, or the `starter` tokens",
        ));
    }
    if answers.start.is_some() || s.setup.tokens == TokenSource::Starter {
        answered.push("content");
    }

    s.in_the_way = in_the_way(&s.setup.folder);
    s.code_root = code_root(&found.root, &s.setup.folder);
    if answers.link_code == Some(true) && s.code_root.is_none() {
        return Err(SetupError::invalid(
            "linkCode",
            "the code can only be linked from another folder in the same repository",
        ));
    }
    if answers.link_code.unwrap_or(!found.apps.is_empty()) {
        s.setup.code_root = s.code_root.clone();
    }
    s.reasons.retain(|r| !answered.contains(&r.field));
    Ok(s)
}

fn import(
    found: &Found,
    suggested: &TokenSource,
    files: &[String],
) -> Result<TokenSource, SetupError> {
    if found.tokens.is_empty() {
        return Err(SetupError::invalid(
            "tokens",
            "no tokens to import were found",
        ));
    }
    if files.is_empty() {
        return match suggested {
            TokenSource::Import { .. } => Ok(suggested.clone()),
            _ => Err(SetupError::invalid(
                "tokens",
                "the tokens found are another app's; name the files to import",
            )),
        };
    }
    if let Some(unknown) = files
        .iter()
        .find(|file| !found.tokens.iter().any(|t| t.file == **file))
    {
        return Err(SetupError::invalid(
            "tokenFiles",
            format!("no tokens were found in `{unknown}`"),
        ));
    }
    Ok(TokenSource::Import {
        files: files.iter().map(|file| found.root.join(file)).collect(),
    })
}
