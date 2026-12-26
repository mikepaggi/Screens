use crate::model::{Modes, Severity};
use serde::{Deserialize, Serialize};
use std::fmt;

/// A problem found while loading, resolving or validating a project.
/// `code` is stable so agents and CI can match on it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    /// The screen breakpoint the problem shows up at, when it is not the base design.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub breakpoint: Option<String>,
    /// The screen state the problem shows up in, when it is not the normal one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    /// The modes the problem shows up in, by collection, when it is not there
    /// in all of them.
    #[serde(default, skip_serializing_if = "Modes::is_empty")]
    pub modes: Modes,
    /// The language the problem shows up in, when it is not the source language.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locale: Option<String>,
}

impl Diagnostic {
    pub fn error(code: &str, message: impl Into<String>) -> Self {
        Diagnostic {
            severity: Severity::Error,
            code: code.into(),
            message: message.into(),
            file: None,
            node: None,
            breakpoint: None,
            state: None,
            modes: Modes::new(),
            locale: None,
        }
    }

    pub fn warning(code: &str, message: impl Into<String>) -> Self {
        Diagnostic {
            severity: Severity::Warning,
            ..Self::error(code, message)
        }
    }

    pub fn new(severity: Severity, code: &str, message: impl Into<String>) -> Self {
        Diagnostic {
            severity,
            ..Self::error(code, message)
        }
    }

    pub fn in_file(mut self, file: impl Into<String>) -> Self {
        self.file = Some(file.into());
        self
    }

    pub fn at_node(mut self, node: impl Into<String>) -> Self {
        self.node = Some(node.into());
        self
    }

    pub fn at_breakpoint(mut self, breakpoint: impl Into<String>) -> Self {
        self.breakpoint = Some(breakpoint.into());
        self
    }

    pub fn in_state(mut self, state: impl Into<String>) -> Self {
        self.state = Some(state.into());
        self
    }

    pub fn in_mode(mut self, collection: &str, mode: &str) -> Self {
        self.modes.insert(collection.into(), mode.into());
        self
    }

    pub fn in_locale(mut self, locale: impl Into<String>) -> Self {
        self.locale = Some(locale.into());
        self
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sev = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        write!(f, "{sev}[{}]", self.code)?;
        if let Some(file) = &self.file {
            write!(f, " {file}")?;
        }
        if let Some(node) = &self.node {
            write!(f, " #{node}")?;
        }
        if let Some(bp) = &self.breakpoint {
            write!(f, " @{bp}")?;
        }
        if let Some(state) = &self.state {
            write!(f, " (state: {state})")?;
        }
        if !self.modes.is_empty() {
            let modes: Vec<String> = self
                .modes
                .iter()
                .map(|(c, m)| format!("{c}: {m}"))
                .collect();
            write!(f, " ({})", modes.join(", "))?;
        }
        if let Some(locale) = &self.locale {
            write!(f, " (language: {locale})")?;
        }
        write!(f, ": {}", self.message)
    }
}

pub fn has_errors(diags: &[Diagnostic]) -> bool {
    diags.iter().any(|d| d.severity == Severity::Error)
}
