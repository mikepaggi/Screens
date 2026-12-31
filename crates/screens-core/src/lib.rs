//! Screens core: the open, git-friendly screen design format.
//!
//! Shared by the Mac app, the `screens` CLI and the MCP server, so people and
//! agents read, write and validate designs through the same code.

pub mod a11y;
pub mod agents;
pub mod all_screens;
pub mod breakpoints;
pub mod capture;
pub mod component_states;
pub mod design_system;
pub mod diagnostic;
pub mod diff;
pub mod display;
pub mod edit;
pub mod fixed_layout;
pub mod git;
pub mod import;
pub mod library;
mod measured;
pub mod merge;
pub mod model;
pub mod modes;
pub mod motion;
pub mod part;
pub mod path;
pub mod project;
pub mod resolve;
pub mod review;
pub mod sections;
pub mod setup;
pub mod slots;
pub mod spans;
pub mod states;
pub mod strings;
pub mod svg;
pub mod usages;
pub mod validate;
pub mod views;

pub use color::Color;
pub use colorspace::{ColorSpace, SpaceColor};
pub use diagnostic::Diagnostic;
pub use model::*;
pub use project::Project;
pub use systems_core::{color, colorspace, tokens};

/// JSON Schemas for each file kind, for editors, agents and CI.
pub fn json_schema(kind: SchemaKind) -> serde_json::Value {
    let schema = match kind {
        SchemaKind::Manifest => schemars::schema_for!(Manifest),
        SchemaKind::Screen => schemars::schema_for!(Screen),
        SchemaKind::Component => schemars::schema_for!(Component),
        SchemaKind::Section => schemars::schema_for!(Section),
    };
    serde_json::to_value(schema).expect("schemas serialize")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchemaKind {
    Manifest,
    Screen,
    Component,
    Section,
}
