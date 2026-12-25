//! How to connect an agent harness, such as Codex or VS Code, to a project's MCP
//! server: the command to run, or what to put in which config file. This only
//! describes the setup. It writes nothing and starts nothing; [`config`] can
//! write a config file, once a person approves.
//!
//! `docs/mcp.md` says the same with an example path. A test keeps the two in step.

pub mod config;

use crate::git::Repo;
use crate::setup::projects_near;
use serde::Serialize;
use serde_json::{Value as Json, json};
use std::path::{Path, PathBuf};

/// The note for someone who edits a config file by hand.
const KEEP: &str = "If the file is already there, keep what is in it and add only the \
                    \"screens\" entry to its \"mcpServers\".";

const DOCS: &str = "https://github.com/mikepaggi/Screens/blob/main/docs/mcp.md";

/// An agent harness that Screens knows how to connect to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Harness {
    ClaudeCode,
    Codex,
    Grok,
    VsCode,
    Copilot,
    Antigravity,
    Gemini,
}

/// A harness as front ends list it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct HarnessInfo {
    pub id: &'static str,
    pub name: &'static str,
    /// Whether there is a setup a team can commit.
    pub team: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum AgentError {
    #[error("there is no setup for `{0}`. Use one of these: {ids}", ids = ids(|_| true))]
    Unknown(String),
    #[error("there is no folder {}", .0.display())]
    NoFolder(PathBuf),
    #[error("there are several projects for {}: {}. Use `-C` with the folder of the one you mean", .0.display(), list(.1))]
    Several(PathBuf, Vec<PathBuf>),
    #[error("the path {} has characters that can't be written in a setup", .0.display())]
    NotText(PathBuf),
    #[error("Screens has no setup to commit for {0}. These have one: {ids}", ids = ids(|h| h.team_file().is_some()))]
    NoTeamSetup(&'static str),
    #[error("{} isn't in a git repository, so there is nowhere to commit a setup for a team", .0.display())]
    NoRepository(PathBuf),
}

fn ids(which: impl Fn(Harness) -> bool) -> String {
    let known = Harness::ALL.into_iter().filter(|h| which(*h));
    known.map(Harness::id).collect::<Vec<_>>().join(", ")
}

fn list(paths: &[PathBuf]) -> String {
    let paths: Vec<_> = paths.iter().map(|p| p.display().to_string()).collect();
    paths.join(", ")
}

/// What to do to connect one harness to one project.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AgentSetup {
    pub harness: &'static str,
    pub name: &'static str,
    /// The project's folder, or the folder a project can be made for.
    pub project: String,
    /// Whether this is the setup a team commits, with a path from the top of
    /// the repository.
    pub team: bool,
    /// Usually one. With more, each is for another part of the harness.
    pub steps: Vec<Step>,
    /// Sentences to show after the steps.
    pub notes: Vec<String>,
    /// The harness's section of the documentation.
    pub docs: String,
    /// The top of the repository a team's file is in.
    #[serde(skip)]
    base: PathBuf,
}

impl AgentSetup {
    /// The notes that still matter once Screens has changed the config file.
    pub fn notes_once_written(&self) -> impl Iterator<Item = &String> {
        self.notes.iter().filter(|n| *n != KEEP)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Step {
    /// Run a command in a terminal.
    Command {
        /// What it is for, as a sentence that leads up to it.
        intro: String,
        /// The command line, quoted for the shell.
        command: String,
        /// The same as separate arguments, unquoted.
        argv: Vec<String>,
    },
    /// Add something to a config file.
    File {
        intro: String,
        file: String,
        config: Json,
    },
}

impl Step {
    /// What to paste: the command line, or the JSON as it would look in the file.
    pub fn text(&self) -> String {
        match self {
            Step::Command { command, .. } => command.clone(),
            Step::File { config, .. } => {
                serde_json::to_string_pretty(config).expect("serializable")
            }
        }
    }
}

/// Whose quoting rules a command line follows.
#[derive(Clone, Copy)]
enum Shell {
    Posix,
    /// Quoted for PowerShell, and for cmd where the two agree.
    Windows,
}

impl Shell {
    const HERE: Shell = if cfg!(windows) {
        Shell::Windows
    } else {
        Shell::Posix
    };

    fn quote(self, arg: &str) -> String {
        let plain = match self {
            Shell::Posix => "_-./:=@%+,",
            Shell::Windows => "_-./:=+\\",
        };
        let is_plain = |c: char| c.is_ascii_alphanumeric() || plain.contains(c);
        if !arg.is_empty() && arg.chars().all(is_plain) {
            return arg.to_owned();
        }
        match self {
            Shell::Posix => format!("'{}'", arg.replace('\'', r"'\''")),
            // cmd only knows double quotes, but PowerShell reads `$` in them.
            Shell::Windows if arg.contains(['$', '`']) => {
                format!("'{}'", arg.replace('\'', "''"))
            }
            Shell::Windows => format!("\"{arg}\""),
        }
    }
}

impl Harness {
    pub const ALL: [Harness; 7] = [
        Harness::ClaudeCode,
        Harness::Codex,
        Harness::Grok,
        Harness::VsCode,
        Harness::Copilot,
        Harness::Antigravity,
        Harness::Gemini,
    ];

    /// The harness with this id, or another name people use for it.
    pub fn parse(name: &str) -> Result<Harness, AgentError> {
        Ok(match name.to_ascii_lowercase().as_str() {
            "claude-code" | "claude" => Harness::ClaudeCode,
            "codex" => Harness::Codex,
            "grok" | "grok-build" | "cursor" => Harness::Grok,
            "vscode" | "vs-code" | "code" => Harness::VsCode,
            "copilot" | "copilot-cli" => Harness::Copilot,
            "antigravity" | "antigravity-cli" | "agy" => Harness::Antigravity,
            "gemini" | "gemini-cli" => Harness::Gemini,
            _ => return Err(AgentError::Unknown(name.to_owned())),
        })
    }

    pub fn id(self) -> &'static str {
        match self {
            Harness::ClaudeCode => "claude-code",
            Harness::Codex => "codex",
            Harness::Grok => "grok",
            Harness::VsCode => "vscode",
            Harness::Copilot => "copilot",
            Harness::Antigravity => "antigravity",
            Harness::Gemini => "gemini",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Harness::ClaudeCode => "Claude Code",
            Harness::Codex => "Codex",
            Harness::Grok => "Grok Build (Cursor)",
            Harness::VsCode => "VS Code",
            Harness::Copilot => "Copilot CLI",
            Harness::Antigravity => "Antigravity CLI",
            Harness::Gemini => "Gemini CLI",
        }
    }

    pub fn info(self) -> HarnessInfo {
        HarnessInfo {
            id: self.id(),
            name: self.name(),
            team: self.team_file().is_some(),
        }
    }

    /// The config file a team can commit, from the top of the repository.
    fn team_file(self) -> Option<&'static str> {
        match self {
            Harness::VsCode | Harness::Copilot => Some(".mcp.json"),
            Harness::Antigravity => Some(".agents/mcp_config.json"),
            Harness::Gemini => Some(".gemini/settings.json"),
            Harness::ClaudeCode | Harness::Codex | Harness::Grok => None,
        }
    }

    /// The heading in `docs/mcp.md` about this harness, as a link to it.
    fn anchor(self) -> &'static str {
        match self {
            Harness::ClaudeCode => "connect-a-client",
            Harness::Codex => "using-codex",
            Harness::Grok => "using-cursor-or-grok-build",
            Harness::VsCode | Harness::Copilot => "using-vs-code-or-github-copilot",
            Harness::Antigravity | Harness::Gemini => "using-antigravity-cli-or-gemini-cli",
        }
    }

    /// The setup for one person, for a project at the full path `project`.
    fn personal(self, project: &str, shell: Shell) -> (Vec<Step>, Vec<String>) {
        let command = |intro: &str, start: &str| {
            let argv: Vec<String> = start
                .split(' ')
                .chain(["screens", "mcp", "-C", project])
                .map(str::to_owned)
                .collect();
            let quoted: Vec<_> = argv.iter().map(|a| shell.quote(a)).collect();
            Step::Command {
                intro: intro.into(),
                command: quoted.join(" "),
                argv,
            }
        };
        let file = |intro: &str, file: &str| Step::File {
            intro: intro.into(),
            file: file.into(),
            config: self.config(project),
        };
        let run = "Run this command:";
        let adds_to = |file: &str| format!("The command adds Screens to {file}.");
        let keep = KEEP.to_owned();
        match self {
            Harness::ClaudeCode => (
                vec![command(
                    "Run this command in the folder where you use Claude Code:",
                    "claude mcp add screens --",
                )],
                vec![
                    "This adds Screens for that folder only. For every folder, put \
                      \"--scope user\" after \"add\"."
                        .into(),
                ],
            ),
            Harness::Codex => (
                vec![command(run, "codex mcp add screens --")],
                vec![adds_to("~/.codex/config.toml")],
            ),
            Harness::Grok => (
                vec![
                    file(
                        "For the desktop app, add this to ~/.cursor/mcp.json:",
                        "~/.cursor/mcp.json",
                    ),
                    command(
                        "For the grok command, run this command:",
                        "grok mcp add screens --",
                    ),
                ],
                vec![keep],
            ),
            Harness::VsCode => (
                vec![file(
                    "Add this to ~/.copilot/mcp-config.json:",
                    "~/.copilot/mcp-config.json",
                )],
                vec![
                    keep,
                    "VS Code shares this file with Copilot CLI, so this sets up both.".into(),
                ],
            ),
            Harness::Copilot => (
                vec![command(run, "copilot mcp add screens --")],
                vec![
                    adds_to("~/.copilot/mcp-config.json"),
                    "Copilot CLI shares this file with VS Code, so this sets up both.".into(),
                ],
            ),
            Harness::Antigravity => (
                vec![command(run, "agy mcp add screens --")],
                vec![adds_to("~/.gemini/config/mcp_config.json")],
            ),
            Harness::Gemini => (
                vec![command(run, "gemini mcp add -s user screens")],
                vec![
                    adds_to("~/.gemini/settings.json"),
                    "Gemini CLI starts Screens only in folders you trust.".into(),
                ],
            ),
        }
    }

    /// The setup a team commits. `top` is the top of the repository, and
    /// `project` the path from there.
    fn team(self, top: &Path, project: &str) -> Option<(Vec<Step>, Vec<String>)> {
        // Rebuilt from its parts, as git writes `/` on Windows too.
        let file: PathBuf = top.join(self.team_file()?).components().collect();
        let file = file.display().to_string();
        // Otherwise it would read as an option.
        let project = match project {
            "" => ".".to_owned(),
            p if p.starts_with('-') => format!("./{p}"),
            p => p.to_owned(),
        };
        let mut notes = vec![
            KEEP.to_owned(),
            format!(
                "The project's path starts at the top of the repository, so open that folder in {}.",
                self.name()
            ),
        ];
        if matches!(self, Harness::Copilot | Harness::Gemini) {
            notes.push("Screens starts once each person trusts the folder.".into());
        }
        let step = Step::File {
            intro: format!("Add this to {file} and commit it:"),
            config: self.config(&project),
            file,
        };
        Some((vec![step], notes))
    }

    /// What goes in a JSON config file. Never anything that skips approval.
    fn config(self, project: &str) -> Json {
        let args = json!(["mcp", "-C", project]);
        let server = if matches!(self, Harness::Grok | Harness::VsCode | Harness::Copilot) {
            json!({ "type": "stdio", "command": "screens", "args": args })
        } else {
            json!({ "command": "screens", "args": args })
        };
        json!({ "mcpServers": { "screens": server } })
    }
}

/// How to connect `harness` to the project in `folder`, or to the one that
/// belongs with it, as the server itself would find it. With `team`, the setup a
/// team can commit.
pub fn agent_setup(harness: Harness, folder: &Path, team: bool) -> Result<AgentSetup, AgentError> {
    let full = std::path::absolute(folder).map(|f| crate::modes::tidy(&f));
    let full = full.ok().filter(|f| f.is_dir());
    let full = full.ok_or_else(|| AgentError::NoFolder(folder.to_path_buf()))?;
    let mut near = projects_near(&full);
    if near.len() > 1 {
        return Err(AgentError::Several(full, near));
    }
    let found = near.pop();
    let missing = found.is_none();
    let root = found.unwrap_or(full);
    let project = root
        .to_str()
        .ok_or_else(|| AgentError::NotText(root.clone()))?;

    let mut base = PathBuf::new();
    let (steps, mut notes) = if team {
        if harness.team_file().is_none() {
            return Err(AgentError::NoTeamSetup(harness.name()));
        }
        let repo = Repo::open(&root).map_err(|_| AgentError::NoRepository(root.clone()))?;
        base = repo.top().to_path_buf();
        let setup = harness.team(repo.top(), repo.prefix().trim_end_matches('/'));
        setup.ok_or(AgentError::NoTeamSetup(harness.name()))?
    } else {
        harness.personal(project, Shell::HERE)
    };
    if missing {
        notes.push(
            "There is no Screens project in this folder yet. Once connected, ask the agent to set one up."
                .into(),
        );
    }
    if project.contains('$') {
        notes.push(
            "The path has a dollar sign, which some agents read as the start of a variable. \
             If the agent can't find the project, rename the folder."
                .into(),
        );
    }
    notes.push("The agent needs the screens command on your PATH.".into());
    Ok(AgentSetup {
        harness: harness.id(),
        name: harness.name(),
        project: project.to_owned(),
        team,
        steps,
        notes,
        docs: format!("{DOCS}#{}", harness.anchor()),
        base,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn docs() -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/mcp.md");
        std::fs::read_to_string(path).unwrap()
    }

    /// Every JSON example in a Markdown file.
    fn json_blocks(markdown: &str) -> Vec<Json> {
        let blocks = markdown.split("```json").skip(1);
        blocks
            .map(|b| serde_json::from_str(b.split("```").next().unwrap()).unwrap())
            .collect()
    }

    #[test]
    fn the_docs_have_the_same_setups() {
        let docs = docs();
        let examples = json_blocks(&docs);
        for harness in Harness::ALL {
            let (mut steps, _) = harness.personal("/path/to/project.screens", Shell::Posix);
            if let Some((team, _)) = harness.team(Path::new(""), "design/my-app.screens") {
                steps.extend(team);
            }
            for step in steps {
                match step {
                    Step::Command { command, .. } => assert!(docs.contains(&command), "{command}"),
                    Step::File { file, config, .. } => {
                        let file = file.replace('\\', "/");
                        assert!(docs.contains(&format!("`{file}`")), "{file}");
                        assert!(examples.contains(&config), "{file}: {config}");
                    }
                }
            }
            let headings = docs.lines().filter(|l| l.starts_with('#'));
            let mut anchors = headings.map(|h| {
                let words = h.trim_start_matches(['#', ' ']).to_lowercase();
                words.replace(' ', "-")
            });
            assert!(anchors.any(|a| a == harness.anchor()), "{harness:?}");
        }
    }

    #[test]
    fn harnesses_are_found_by_their_own_id() {
        for harness in Harness::ALL {
            assert_eq!(Harness::parse(harness.id()).unwrap(), harness);
        }
        assert_eq!(Harness::parse("Cursor").unwrap(), Harness::Grok);
    }

    #[test]
    fn arguments_are_quoted_for_each_shell() {
        let posix = |arg| Shell::Posix.quote(arg);
        assert_eq!(posix("/a/b-c.screens"), "/a/b-c.screens");
        assert_eq!(posix("/My App"), "'/My App'");
        assert_eq!(posix("/Ana's \"$HOME\""), r#"'/Ana'\''s "$HOME"'"#);
        assert_eq!(posix(""), "''");
        let windows = |arg| Shell::Windows.quote(arg);
        assert_eq!(windows(r"C:\a\b.screens"), r"C:\a\b.screens");
        assert_eq!(windows(r"C:\Ana's App"), r#""C:\Ana's App""#);
        assert_eq!(windows(r"C:\Ana's $App"), r"'C:\Ana''s $App'");
    }

    #[test]
    fn a_team_path_never_reads_as_an_option() {
        let args = |project| {
            let (steps, _) = Harness::VsCode.team(Path::new("/repo"), project).unwrap();
            let Step::File { config, .. } = &steps[0] else {
                panic!("not a file")
            };
            config["mcpServers"]["screens"]["args"].clone()
        };
        assert_eq!(args("-odd"), json!(["mcp", "-C", "./-odd"]));
        assert_eq!(args(""), json!(["mcp", "-C", "."]));
    }
}
