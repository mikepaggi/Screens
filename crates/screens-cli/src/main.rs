//! `screens`: the command-line interface to a Screens project. Every command
//! that agents use takes `--json` for machine-readable output.

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand, ValueEnum};
use screens_core::a11y::{accessibility_tree, check_screen_in};
use screens_core::breakpoints::system_breakpoints;
use screens_core::component_states;
use screens_core::diagnostic::{Diagnostic, has_errors};
use screens_core::display::display_list;
use screens_core::import::{self, Replace};
use screens_core::model::{Modes, Severity};
use screens_core::part::Part;
use screens_core::project::{Loaded, MANIFEST_FILE, to_canonical_json};
use screens_core::resolve::{View, resolve_view, text_scale};
use screens_core::sections::SectionInfo;
use screens_core::setup::{app_screens, find_app_screens};
use screens_core::states;
use screens_core::strings::canonical;
use screens_core::usages::component_usages;
use screens_core::validate::{check_scaled_text, validate_project_with, validate_screen_with};
use screens_core::{ColorSpace, Project, SchemaKind, json_schema};
use screens_render::export::{ExportOptions, export, safe, scale_label};
use screens_render::{RenderOptions, Renderer, SkiaRasterRenderer};
use std::io::IsTerminal;
use std::path::PathBuf;
use std::process::ExitCode;

mod app_screens;
mod bench;
mod capture;
mod init;
mod look;
mod mcp_setup;
mod usages;

#[derive(Parser)]
#[command(name = "screens", version, about = "Work with Screens design projects")]
struct Cli {
    /// Project folder (the one containing screens.json).
    #[arg(short = 'C', long, global = true, default_value = ".")]
    project: PathBuf,
    /// Print machine-readable JSON.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Create a new project: the starter one, or with `--from` one suggested for an app.
    Init(init::Init),
    /// Check every file against the format, the design system and accessibility rules.
    Validate,
    /// Show what a screen reader announces on a screen, and its accessibility issues.
    A11y {
        screen: String,
        /// Breakpoint to check instead of the base design.
        #[arg(short, long)]
        breakpoint: Option<String>,
        /// State to show instead of the normal design, such as `error`.
        #[arg(long)]
        state: Option<String>,
        /// Token mode to show it in, such as `color-mode=dark`; repeat for more
        /// collections. This changes no file.
        #[arg(short, long = "mode", value_name = "COLLECTION=MODE")]
        modes: Vec<String>,
        /// Language to show it in, such as `de`, or a test
        /// language made from the source text: `en-XA`, longer and accented, or
        /// `ar-XB`, laid out right to left.
        #[arg(short, long)]
        locale: Option<String>,
    },
    /// Render a screen to PNG.
    Render {
        screen: String,
        /// Breakpoint to render instead of the base design.
        #[arg(short, long)]
        breakpoint: Option<String>,
        /// State to show instead of the normal design, such as `error`.
        #[arg(long)]
        state: Option<String>,
        /// Token mode to show it in, such as `color-mode=dark`; repeat for more
        /// collections. This changes no file.
        #[arg(short, long = "mode", value_name = "COLLECTION=MODE")]
        modes: Vec<String>,
        /// Language to show it in, such as `de`, or a test
        /// language made from the source text: `en-XA`, longer and accented, or
        /// `ar-XB`, laid out right to left.
        #[arg(short, long)]
        locale: Option<String>,
        /// How much larger to show all text, such as `2` for 200%, from 0.5 to
        /// 4. The layout makes room for it. This changes no file.
        #[arg(long, value_name = "N")]
        text_scale: Option<f64>,
        #[arg(short, long)]
        out: Option<PathBuf>,
        #[arg(long, default_value_t = 2.0)]
        scale: f32,
    },
    /// Export screenshots of every screen (or the ones named) for review and
    /// handoff: the base design and each breakpoint the screen defines, plus
    /// an index.json listing them.
    Export {
        /// Screens to export; all of them, in screen order, when none are named.
        screens: Vec<String>,
        /// Folder to write into.
        #[arg(short, long, default_value = "screenshots")]
        out: PathBuf,
        #[arg(long, default_value_t = 2.0)]
        scale: f32,
        /// Export only each screen's base design, not its breakpoints.
        #[arg(long)]
        base_only: bool,
        /// State to show every image in, such as `error`. Without screens
        /// named, exports only those that have a design for it.
        #[arg(long)]
        state: Option<String>,
        /// Also export each layout in every state the screen has a design for.
        #[arg(long, conflicts_with = "state")]
        all_states: bool,
        /// Token mode to show every image in, such as `color-mode=dark`;
        /// repeat for more collections. This changes no file.
        #[arg(short, long = "mode", value_name = "COLLECTION=MODE")]
        modes: Vec<String>,
        /// Also export each layout in every other mode, one collection at a
        /// time. Collections given with `--mode` stay in that mode.
        #[arg(long)]
        all_modes: bool,
        /// Language to show every image in, such as `de`, or a test
        /// language made from the source text: `en-XA`, longer and accented, or
        /// `ar-XB`, laid out right to left.
        #[arg(short, long)]
        locale: Option<String>,
        /// Also export each layout in every other language the project has.
        #[arg(long, conflicts_with = "locale")]
        all_locales: bool,
        /// How much larger to show the text in every image, such as `2` for
        /// 200%, from 0.5 to 4. The layout makes room for it. This changes no
        /// file.
        #[arg(long, value_name = "N")]
        text_scale: Option<f64>,
        /// Also export each layout with its text this much larger, such as
        /// `2`; repeat for more sizes.
        #[arg(long = "add-text-scale", value_name = "N")]
        add_text_scales: Vec<f64>,
        /// Also write an accessibility review copy of each image (elements
        /// outlined and numbered in reading order) and a Markdown note of what
        /// a screen reader announces and the accessibility issues.
        #[arg(long)]
        a11y: bool,
    },
    /// Print a screen fully resolved: absolute positions, token values, expanded components.
    Inspect {
        screen: String,
        /// Breakpoint to resolve instead of the base design.
        #[arg(short, long)]
        breakpoint: Option<String>,
        /// State to show instead of the normal design, such as `error`.
        #[arg(long)]
        state: Option<String>,
        /// Token mode to show it in, such as `color-mode=dark`; repeat for more
        /// collections. This changes no file.
        #[arg(short, long = "mode", value_name = "COLLECTION=MODE")]
        modes: Vec<String>,
        /// Language to show it in, such as `de`, or a test
        /// language made from the source text: `en-XA`, longer and accented, or
        /// `ar-XB`, laid out right to left.
        #[arg(short, long)]
        locale: Option<String>,
        /// Print only this layer and what is inside it.
        #[arg(long)]
        node: Option<String>,
        /// Print only this many levels of layers. One whose children are left
        /// out has `childCount` instead.
        #[arg(long)]
        depth: Option<usize>,
    },
    /// List the design system's breakpoints and the screens that use each.
    Breakpoints,
    /// Give the design system what another platform needs: its breakpoints and
    /// a larger smallest touch target. Never lowers or removes a value you set,
    /// and changes no screen.
    AddPlatform {
        #[arg(value_parser = ["ios", "ipados", "android", "macos", "web"])]
        platform: String,
        /// Only show what would change.
        #[arg(long)]
        check: bool,
        /// Make only this change, by the name shown in front of it, such as
        /// `breakpoint.lg`. Repeat for several. Default: all of them.
        #[arg(long, value_name = "CHANGE", value_delimiter = ',')]
        only: Option<Vec<String>>,
    },
    /// Use the design system in another folder, or stop using it. The folder is
    /// read where it is and never changed.
    Library {
        #[command(subcommand)]
        command: LibraryCommand,
    },
    /// List the design system's token collections, such as color mode or
    /// density, their modes, and the screens that set one.
    Modes,
    /// Set the mode a collection has on a screen, or on a frame or instance
    /// and everything in it. Refused when it would add errors.
    SetMode {
        screen: String,
        /// Such as `color-mode`.
        collection: String,
        /// Such as `dark`.
        #[arg(required_unless_present = "inherit")]
        mode: Option<String>,
        /// The frame or instance to set it on; the whole screen if left out.
        #[arg(short, long)]
        node: Option<String>,
        /// Change it from this breakpoint up, and leave narrower layouts alone.
        #[arg(short, long)]
        breakpoint: Option<String>,
        /// Set it only in this state, on a `--node`, at every width.
        #[arg(long, conflicts_with = "breakpoint")]
        state: Option<String>,
        /// Remove the setting, so the mode is inherited again.
        #[arg(long, conflicts_with = "mode")]
        inherit: bool,
        /// Keep the change even if it adds errors.
        #[arg(long)]
        force: bool,
    },
    /// Review comments left on screens, open ones unless --all.
    Comments {
        /// Include resolved comments.
        #[arg(long)]
        all: bool,
    },
    /// List, write and translate the strings layers refer to.
    Strings {
        #[command(subcommand)]
        command: StringsCommand,
    },
    /// List screens, explorations, sections and components.
    List,
    /// Copy a screen into explorations/, to try an idea without changing the
    /// production screen. Raw values are warnings there.
    Explore {
        /// The screen to copy; it stays the final version.
        screen: String,
        /// Id for the exploration, such as `checkout-b`.
        id: String,
        /// Defaults to the id.
        #[arg(long)]
        name: Option<String>,
    },
    /// Make an exploration the production version: it replaces the screen it
    /// explores, which keeps its id, name, code link and comments. Refused
    /// while it breaks a production rule.
    Promote {
        exploration: String,
        /// Add it as a screen of its own instead of replacing one.
        #[arg(long)]
        as_new: bool,
        /// Only list what to fix first, and fail if there is any.
        #[arg(long)]
        check: bool,
    },
    /// Delete screens, components or tokens. Refused while anything else uses one.
    Delete {
        #[arg(value_enum)]
        kind: DeleteKind,
        /// Screen or component ids, or token paths. Those given together can use
        /// each other.
        #[arg(required = true)]
        ids: Vec<String>,
    },
    /// Group screens in sections, with notes about them. `list` shows them.
    Sections {
        #[command(subcommand)]
        command: SectionsCommand,
    },
    /// List the screens of the app the project is for, found by its files, and
    /// which of them the project has. Writes nothing.
    AppScreens {
        /// Look in this folder instead, with no project
        #[arg(long, value_name = "FOLDER")]
        from: Option<PathBuf>,
    },
    /// Add pages of a running web app as screens, from what a browser says about
    /// them.
    Capture {
        #[command(subcommand)]
        command: capture::CaptureCommand,
    },
    /// List every place that uses a component: screens, other components and
    /// templates, with the layers that place it.
    Usages { component: String },
    /// Show and change how a component looks in a state, such as `hover`,
    /// `disabled` or `focus`, everywhere it is used.
    Look {
        #[command(subcommand)]
        command: look::LookCommand,
    },
    /// Show what is open in the Screens app on this project: the screen, the
    /// breakpoint and the selected layers. Exits 0 with nothing to show when
    /// the app isn't running.
    Selection,
    /// Set one field of a layer, in the base design or from a breakpoint up.
    /// Refused when it would add errors, such as failing contrast.
    Set {
        screen: String,
        node: String,
        /// Such as `text`, `layout.wrap`, `layout.gap` or, at a breakpoint,
        /// `childOrder`.
        field: String,
        /// JSON, such as `true`, `16` or `["b","a"]`; anything else is taken
        /// as text. `null` removes the field, or a breakpoint's override.
        #[arg(allow_hyphen_values = true)]
        value: String,
        /// Change it from this breakpoint up, and leave narrower layouts alone.
        #[arg(short, long)]
        breakpoint: Option<String>,
        /// Change it only in this state, at every width.
        #[arg(long, conflicts_with = "breakpoint")]
        state: Option<String>,
        /// Keep the change even if it adds errors.
        #[arg(long)]
        force: bool,
    },
    /// Add a layer, with any layers in it, to a frame, to a slot of an
    /// instance, or to the top level of the screen.
    AddNode {
        screen: String,
        /// The layer as JSON, such as `{"id":"ok","type":"instance",
        /// "component":"button"}`, or `-` to read it from standard input.
        node: String,
        #[command(flatten)]
        place: PlaceArgs,
        /// Show it only from this breakpoint up.
        #[arg(short, long)]
        breakpoint: Option<String>,
        /// Show it only in this state, at every width.
        #[arg(long, conflicts_with = "breakpoint")]
        state: Option<String>,
        /// Keep the change even if it adds errors.
        #[arg(long)]
        force: bool,
    },
    /// Move a layer into another frame or a slot of an instance, or out to the
    /// top level of the screen, in every layout.
    MoveInto {
        screen: String,
        node: String,
        #[command(flatten)]
        place: PlaceArgs,
        /// Read the index in this breakpoint's order.
        #[arg(short, long)]
        breakpoint: Option<String>,
        /// Keep the change even if it adds errors.
        #[arg(long)]
        force: bool,
    },
    /// Move a layer to a position (0 is first) among its siblings, which is
    /// their auto layout, drawing and reading order.
    ReorderNode {
        screen: String,
        node: String,
        #[arg(required_unless_present = "reset")]
        index: Option<usize>,
        /// Change the order from this breakpoint up, and leave narrower
        /// layouts alone.
        #[arg(short, long)]
        breakpoint: Option<String>,
        /// Change the order only in this state, at every width.
        #[arg(long, conflicts_with = "breakpoint")]
        state: Option<String>,
        /// Put the layer and its siblings back in the order they have without
        /// the breakpoint's or state's own.
        #[arg(long, conflicts_with = "index")]
        reset: bool,
        /// Keep the change even if it adds errors.
        #[arg(long)]
        force: bool,
    },
    /// Move a screen to a position (0 is first) in the project's screen
    /// order, saved in screens.json.
    ReorderScreen { screen: String, index: usize },
    /// Turn a layer's raw color or size into a new design token (such as
    /// `color.brand.primary`) and point the field at it.
    PromoteToken {
        screen: String,
        node: String,
        /// The field holding the raw value, such as `fill` or `layout.gap`.
        field: String,
        /// The new token's path.
        token: String,
        /// Promote the value this breakpoint overrides, if it has one.
        #[arg(short, long)]
        breakpoint: Option<String>,
    },
    /// Time loading, layout, validation and rendering on a large generated
    /// project (ignores -C). Use a release build for real numbers.
    Bench {
        /// Generated screens, on top of the starter's.
        #[arg(long, default_value_t = 20)]
        screens: usize,
        /// Layers per generated screen.
        #[arg(long, default_value_t = 200)]
        layers: usize,
        /// Runs per stage; the median is reported.
        #[arg(long, default_value_t = 5)]
        iterations: usize,
        /// JSON file of per-stage budgets in ms (`load_ms`, `layout_ms`,
        /// `validate_ms`, `render_ms`); exits with failure when one is exceeded.
        #[arg(long)]
        budget: Option<PathBuf>,
    },
    /// SVG files in and out.
    Svg {
        #[command(subcommand)]
        command: SvgCommand,
    },
    /// Combine shapes in the same frame into one path. The bottom one becomes
    /// the result and keeps its id and colors.
    Combine {
        screen: String,
        #[arg(value_enum)]
        op: Combining,
        /// Rects, ellipses and paths.
        #[arg(required = true, num_args = 2..)]
        nodes: Vec<String>,
        /// Keep the change even if it adds errors.
        #[arg(long)]
        force: bool,
    },
    /// Design tokens.
    Tokens {
        #[command(subcommand)]
        command: TokensCommand,
    },
    /// Print the JSON Schema for a file kind.
    Schema { kind: Kind },
    /// Rewrite every screen and component file in canonical form.
    Fmt {
        /// Report files that would change and fail, without writing.
        #[arg(long)]
        check: bool,
    },
    /// Serve the project to AI agents over MCP (stdio). `screens mcp setup` prints
    /// how to connect Claude Code, Codex and others to it.
    Mcp {
        #[command(subcommand)]
        command: Option<McpCommand>,
    },
}

/// Where a layer goes.
#[derive(clap::Args)]
struct PlaceArgs {
    /// The frame it goes in, or an instance whose component has slots. The top
    /// level of the screen if left out.
    #[arg(long)]
    parent: Option<String>,
    /// The slot of the instance. Can be left out when it has only one.
    #[arg(long, requires = "parent")]
    slot: Option<String>,
    /// Its position among the layers there (0 is first). The end if left out.
    #[arg(long)]
    index: Option<usize>,
}

#[derive(Clone, Copy, ValueEnum)]
enum Combining {
    /// Everything any of them covers.
    Union,
    /// The bottom one without what the others cover.
    Subtract,
    /// Only what all of them cover.
    Intersect,
    /// What an odd number of them cover.
    Exclude,
}

#[derive(Subcommand)]
enum SvgCommand {
    /// Write a screen, or one layer with everything in it, as an SVG file.
    Export {
        screen: String,
        /// The layer to export; the whole screen if left out.
        node: Option<String>,
        /// Breakpoint to export instead of the base design.
        #[arg(short, long)]
        breakpoint: Option<String>,
        /// State to show instead of the normal design, such as `error`.
        #[arg(long)]
        state: Option<String>,
        /// Defaults to the layer's or screen's id with `.svg`.
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// Add an SVG file to a screen, as a frame with a path layer for each
    /// shape. Refused when it would add errors.
    Import {
        screen: String,
        file: PathBuf,
        /// Id for the new frame. Defaults to the file's name.
        #[arg(long)]
        id: Option<String>,
        /// The frame to put it in, or an instance whose component has slots;
        /// the screen's top level if left out.
        #[arg(long)]
        parent: Option<String>,
        /// The slot of the instance. Can be left out when it has only one.
        #[arg(long, requires = "parent")]
        slot: Option<String>,
        /// What a screen reader says for it. Leave it out for decoration.
        #[arg(long)]
        label: Option<String>,
        /// The color for `currentColor` and black, such as
        /// `{color.text.primary}`.
        #[arg(long)]
        ink: Option<String>,
        /// Keep the change even if it adds errors.
        #[arg(long)]
        force: bool,
    },
}

#[derive(Subcommand)]
enum SectionsCommand {
    /// Make a section, with screens that leave any section they were in.
    New {
        /// What people call it, such as "Onboarding flow".
        name: String,
        screens: Vec<String>,
        /// Defaults to one made from the name, such as `onboarding-flow`.
        #[arg(long)]
        id: Option<String>,
        /// Screens in a row on the canvas.
        #[arg(long)]
        columns: Option<u32>,
    },
    /// Rename a section, or change its screens or how many are in a row.
    Set {
        section: String,
        #[arg(long)]
        name: Option<String>,
        /// Screen to put in it, out of any other section; repeat for more.
        #[arg(long, value_name = "SCREEN")]
        add: Vec<String>,
        /// Screen to take out of it, which stays in the project; repeat for more.
        #[arg(long, value_name = "SCREEN")]
        remove: Vec<String>,
        /// Screens in a row on the canvas.
        #[arg(long)]
        columns: Option<u32>,
        /// Leave the screens in a row to the app.
        #[arg(long, conflicts_with = "columns")]
        auto_columns: bool,
    },
    /// Add a note to a section, or change one.
    Note {
        section: String,
        /// Id of the note, such as `goal`.
        note: String,
        /// Can be left out to only move a note.
        #[arg(required_unless_present_any = ["remove", "after", "first"])]
        text: Option<String>,
        /// The screen in the section that the note follows.
        #[arg(long, value_name = "SCREEN")]
        after: Option<String>,
        /// Put the note before the first screen, where a new one goes too.
        #[arg(long, conflicts_with = "after")]
        first: bool,
        /// Delete the note.
        #[arg(long, conflicts_with_all = ["text", "after", "first"])]
        remove: bool,
    },
    /// Add a note to a section, with an id made for it.
    AddNote {
        section: String,
        text: String,
        /// The screen in the section that the note follows. Before the first
        /// one if left out.
        #[arg(long, value_name = "SCREEN")]
        after: Option<String>,
    },
    /// Put a screen at a place in a section, or outside all sections.
    #[command(group(clap::ArgGroup::new("target").required(true)))]
    Place {
        screen: String,
        /// Where it goes among the other screens there; 0 is first. Outside
        /// all sections, each section counts as one screen.
        index: usize,
        /// The section to put it in, out of any other.
        #[arg(long, group = "target")]
        section: Option<String>,
        /// Take it out of its section.
        #[arg(long, group = "target")]
        no_section: bool,
    },
    /// Move a section, by moving its screens together in the screen order.
    Move {
        section: String,
        /// Where its first screen goes among the other screens; 0 is first.
        index: usize,
    },
    /// Delete a section and its notes. Its screens stay.
    Remove { section: String },
}

#[derive(Subcommand)]
enum LibraryCommand {
    /// Use the tokens, components, images and fonts in a folder. It replaces
    /// the library the project uses now, if any.
    Attach {
        /// The folder with `tokens/` and `components/`.
        folder: PathBuf,
        /// Only show what would change.
        #[arg(long)]
        check: bool,
        /// Attach it even if that adds errors.
        #[arg(long, conflicts_with = "check")]
        force: bool,
    },
    /// Stop using the library. Its folder is left as it is.
    Detach {
        /// Only show what would change.
        #[arg(long)]
        check: bool,
        /// Detach it even if that adds errors.
        #[arg(long, conflicts_with = "check")]
        force: bool,
    },
}

#[derive(Subcommand)]
enum StringsCommand {
    /// List every string, with its translation in one language.
    List {
        /// Language to list translations in, such as `de`.
        #[arg(short, long)]
        locale: Option<String>,
        /// Only strings with no translation, or one of text that has changed.
        #[arg(long, requires = "locale")]
        todo: bool,
    },
    /// Set a string's text, everywhere it is used, or its translation.
    Set {
        id: String,
        text: String,
        /// Language of the text, such as `de`; the source language if left out.
        #[arg(short, long)]
        locale: Option<String>,
        /// What the string is for, to help translators.
        #[arg(long, conflicts_with = "locale")]
        description: Option<String>,
        /// Keep the change even if it adds errors.
        #[arg(long)]
        force: bool,
    },
    /// Remove a string and its translations, or one translation.
    Remove {
        id: String,
        /// Remove only the translation in this language.
        #[arg(short, long)]
        locale: Option<String>,
        /// Remove it even if layers still use it.
        #[arg(long)]
        force: bool,
    },
    /// Turn a layer's plain text into a string.
    Extract {
        screen: String,
        node: String,
        /// Id for the string, such as `settings_title`.
        id: String,
        /// `text`, `a11y.label`, `a11y.hint` or a text prop such as `props.label`.
        #[arg(long, default_value = "text")]
        field: String,
        /// Turn the text this breakpoint overrides.
        #[arg(short, long)]
        breakpoint: Option<String>,
        /// Keep the change even if it adds errors.
        #[arg(long)]
        force: bool,
    },
    /// Turn a component's own plain text into a string, on every screen that uses it.
    #[command(group(clap::ArgGroup::new("from").required(true)))]
    ExtractComponent {
        component: String,
        /// Id for the string, such as `nav_back`.
        id: String,
        /// The layer with the text.
        #[arg(long, group = "from")]
        node: Option<String>,
        /// The text prop whose default is the text.
        #[arg(long, group = "from")]
        prop: Option<String>,
        /// The layer's `text` (the default), `a11y.label`, `a11y.hint` or a text prop such as `props.label`.
        #[arg(long, conflicts_with = "prop")]
        field: Option<String>,
        /// Keep the change even if it adds errors.
        #[arg(long)]
        force: bool,
    },
}

#[derive(Subcommand)]
enum McpCommand {
    /// Print how to connect an agent to the project. Changes nothing without `--write`.
    Setup(mcp_setup::Setup),
}

/// What `delete` deletes.
#[derive(clap::ValueEnum, Clone, Copy)]
enum DeleteKind {
    Screen,
    Component,
    Token,
}

#[derive(Subcommand)]
enum TokensCommand {
    /// Create tokens, each in the token file and group of its nearest neighbors.
    /// Refused when one exists already.
    Create {
        /// Such as `color.surface.success=#dcf5e4`. The value is a CSS color, a
        /// number of points, another token such as `{color.green.100}`, or a DTCG
        /// token as JSON, with a `$type` and `$value`.
        #[arg(required = true, value_name = "TOKEN=VALUE")]
        tokens: Vec<String>,
        /// Keep the change even if it adds errors.
        #[arg(long)]
        force: bool,
    },
    /// Change the value of tokens, everywhere they are used. A mode that has a
    /// value of its own keeps it: see `set-mode`.
    Set {
        /// Such as `color.surface.success=#dcf5e4`, with a value as for `create`.
        #[arg(required = true, value_name = "TOKEN=VALUE")]
        tokens: Vec<String>,
        /// Keep the change even if it adds errors.
        #[arg(long)]
        force: bool,
    },
    /// Import DTCG or older Style Dictionary JSON (Figma, Tokens Studio, Style
    /// Dictionary), or CSS custom properties.
    Import {
        /// One file, or all the JSON or all the CSS files of a design system together.
        #[arg(required = true)]
        files: Vec<PathBuf>,
        /// A JSON file with the same tokens for the dark theme, which becomes a
        /// mode; repeat for more. Needs --name.
        #[arg(long, value_name = "FILE")]
        dark: Vec<PathBuf>,
        /// Save them as `tokens/NAME.tokens.json`. Several files need it; one
        /// keeps its own name.
        #[arg(long)]
        name: Option<String>,
        /// Only show what would change. Writes nothing.
        #[arg(long)]
        check: bool,
        /// Replace the file even if that loses changes made since it was
        /// imported, or tokens it doesn't say were imported.
        #[arg(long, conflicts_with = "check")]
        overwrite: bool,
    },
    /// Give a token a value of its own in one mode, such as a lighter red in
    /// dark mode. Refused when it would add errors, such as failing contrast.
    SetMode {
        /// The token's path, such as `color.border.invalid`.
        token: String,
        /// The mode, such as `color-mode=dark`.
        #[arg(value_name = "COLLECTION=MODE")]
        mode: String,
        /// A CSS color, a number of points, another token such as
        /// `{color.red.300}`, or JSON. `null` goes back to the ordinary value.
        #[arg(allow_hyphen_values = true)]
        value: String,
        /// Another token to change in the same edit; repeat for more. Colors
        /// used together, such as a text and what is behind it, can fail the
        /// contrast check when changed one at a time.
        #[arg(long, value_name = "TOKEN=VALUE")]
        also: Vec<String>,
        /// Keep the change even if it adds errors.
        #[arg(long)]
        force: bool,
    },
    /// List every token with its type and resolved value.
    List {
        /// Token mode to resolve them in, such as `color-mode=dark`; repeat for more
        /// collections. This changes no file.
        #[arg(short, long = "mode", value_name = "COLLECTION=MODE")]
        modes: Vec<String>,
        /// Only the tokens meant for this field, such as `radius` or
        /// `layout.gap`, those scoped to it first.
        #[arg(long)]
        field: Option<String>,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum Kind {
    Manifest,
    Screen,
    Component,
    Section,
}

/// Runs on a thread with the stack macOS and Linux give a program. Windows
/// gives 1 MB, too little for a debug build to read this many commands.
fn main() -> ExitCode {
    let thread = std::thread::Builder::new().stack_size(8 * 1024 * 1024);
    let running = thread.spawn(start).expect("a thread to run on");
    running
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

fn start() -> ExitCode {
    let cli = Cli::parse();
    match run(&cli) {
        Ok(code) => code,
        Err(e) => {
            if cli.json {
                println!("{}", serde_json::json!({ "error": format!("{e:#}") }));
            } else {
                eprintln!("error: {e:#}");
            }
            ExitCode::from(2)
        }
    }
}

fn open(cli: &Cli) -> Result<Project> {
    Project::open(&cli.project).with_context(|| format!("opening {}", cli.project.display()))
}

/// Reads `--mode collection=mode` options against the project's collections.
fn modes_in(project: &Project, options: &[String]) -> Result<Modes> {
    let mut modes = Modes::new();
    for o in options {
        let Some((collection, mode)) = o.split_once('=') else {
            bail!("`--mode {o}` should be `--mode collection=mode`, such as `color-mode=dark`");
        };
        modes.insert(collection.trim().into(), mode.trim().into());
    }
    project.modes.named(&modes).map_err(anyhow::Error::msg)
}

/// Reads a `--locale` option against the project's languages.
fn locale_in(project: &Project, option: &Option<String>) -> Result<Option<String>> {
    let locale = option.as_deref().map(|l| project.strings.locale(l));
    locale.transpose().map_err(anyhow::Error::msg)
}

/// A value given as an argument: JSON, or else the text it is.
fn json_or_text(value: &str) -> serde_json::Value {
    serde_json::from_str(value).unwrap_or_else(|_| value.into())
}

/// Adds `token=value` pairs from the command line to values by token.
fn add_values(
    values: &mut serde_json::Map<String, serde_json::Value>,
    pairs: &[String],
) -> Result<()> {
    for pair in pairs {
        let Some((token, value)) = pair.split_once('=') else {
            bail!("`{pair}` should be `token=value`, such as `color.text.primary=#fafafa`");
        };
        let token = token.trim();
        let value = json_or_text(value.trim());
        if values.insert(token.into(), value).is_some() {
            bail!("`{token}` is given twice");
        }
    }
    Ok(())
}

/// Runs an edit that isn't of one screen through the same guarded commands as
/// the app and MCP, and reports what the reply says is left to fix, with the
/// `file` or `files` it changed if it says that.
fn change(cli: &Cli, request: serde_json::Value) -> Result<ExitCode> {
    let mut session = screens_ffi::Session::open(&cli.project).map_err(anyhow::Error::msg)?;
    let reply = session.handle(&request);
    if reply["ok"] != true {
        bail!("{}", reply["error"].as_str().unwrap_or("failed"));
    }
    let removed = reply["removed"].as_array().into_iter().flatten();
    for file in removed.filter_map(|f| f.as_str()).filter(|_| !cli.json) {
        println!("Deleted {file}.");
    }
    let several = reply["files"].as_array().into_iter().flatten();
    let files = several.chain(reply.get("file")).filter_map(|f| f.as_str());
    for file in files.filter(|_| !cli.json) {
        println!("Changed {file}.");
    }
    let diags: Vec<Diagnostic> = serde_json::from_value(reply["diagnostics"].clone())?;
    // The edit is saved, whatever is left to fix.
    let _ = report(cli, &diags);
    Ok(ExitCode::SUCCESS)
}

/// Runs an edit through the same guarded commands as the app and MCP, and
/// reports what is left to fix on the screen.
fn edit(cli: &Cli, request: serde_json::Value) -> Result<ExitCode> {
    let mut session = screens_ffi::Session::open(&cli.project).map_err(anyhow::Error::msg)?;
    let reply = session.handle(&request);
    if reply["ok"] != true {
        bail!("{}", reply["error"].as_str().unwrap_or("failed"));
    }
    let screen = request["screen"].as_str().unwrap_or_default();
    let diags = validate_screen_with(&session.project, screen, &session.fonts);
    // The edit is saved, whatever was already wrong on the screen.
    let _ = report(cli, &diags);
    Ok(ExitCode::SUCCESS)
}

fn add_platform(
    cli: &Cli,
    platform: &str,
    check: bool,
    only: Option<&[String]>,
) -> Result<ExitCode> {
    let cmd = if check {
        "plan_platform"
    } else {
        "add_platform"
    };
    let mut session = screens_ffi::Session::open(&cli.project).map_err(anyhow::Error::msg)?;
    let reply =
        session.handle(&serde_json::json!({ "cmd": cmd, "platform": platform, "changes": only }));
    if reply["ok"] != true {
        bail!("{}", reply["error"].as_str().unwrap_or("failed"));
    }
    if cli.json {
        print_json(&reply);
        return Ok(ExitCode::SUCCESS);
    }
    let text = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_owned();
    let list = |key: &str| reply[key].as_array().cloned().unwrap_or_default();
    let label = text(&reply["label"]);
    let changes = list("changes");
    for c in &changes {
        let left_out = if c["included"] == true {
            ""
        } else {
            " (left out)"
        };
        println!("{}: {}{left_out}", text(&c["id"]), text(&c["message"]));
    }
    for note in list("notes") {
        println!("Note: {}", text(&note));
    }
    for file in list("problems") {
        println!(
            "New problems in {} ({}):",
            text(&file["name"]),
            text(&file["file"])
        );
        for d in file["diagnostics"].as_array().into_iter().flatten() {
            println!("  {}", serde_json::from_value::<Diagnostic>(d.clone())?);
        }
    }
    if changes.is_empty() {
        println!("Nothing needs to change for {label}.");
    } else if check {
        println!("Nothing was written. Run it again without --check to add {label}.");
    } else if reply["applied"] == true {
        println!("Added {label}.");
    }
    Ok(ExitCode::SUCCESS)
}

/// The most errors to list: without its design system, a project can have one
/// for each use of a token.
const LISTED: usize = 20;

fn library(cli: &Cli, command: &LibraryCommand) -> Result<ExitCode> {
    use serde_json::json;
    let (path, check, force) = match command {
        LibraryCommand::Attach {
            folder,
            check,
            force,
        } => {
            // From here, not from the project.
            let full = std::path::absolute(folder)?;
            let full = full.to_str().context("the folder's name is not text")?;
            (Some(full.to_owned()), *check, *force)
        }
        LibraryCommand::Detach { check, force } => (None, *check, *force),
    };
    let mut session = screens_ffi::Session::open(&cli.project).map_err(anyhow::Error::msg)?;
    let mut run = |cmd: &str| {
        let reply = session.handle(&json!({ "cmd": cmd, "path": path, "force": force }));
        if reply["ok"] != true {
            bail!("{}", reply["error"].as_str().unwrap_or("failed"));
        }
        Ok(reply)
    };
    let mut reply = run("plan_library")?;
    let problems: Vec<Diagnostic> = serde_json::from_value(reply["problems"].clone())?;
    let apply = !check && (force || problems.is_empty());
    if apply {
        run(match path {
            Some(_) => "attach_library",
            None => "detach_library",
        })?;
    }
    let code = if apply || problems.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    };
    if cli.json {
        reply["applied"] = json!(apply);
        print_json(&reply);
        return Ok(code);
    }

    let text = |key: &str| reply[key].as_str().unwrap_or_default();
    let count = |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
    let length = |key: &str| reply[key].as_array().map_or(0, Vec::len);
    let tokens = reply["tokens"].as_u64().unwrap_or_default() as usize;
    let what = format!(
        "{} and {}",
        count(tokens, "token"),
        count(length("components"), "component")
    );
    match (&path, reply["replaces"].as_str()) {
        (Some(_), None) => println!("{} has {what}.", text("path")),
        (Some(_), Some(old)) => println!("{} has {what}. It replaces {old}.", text("path")),
        (None, _) => println!("The project uses {what} from {}.", text("replaces")),
    }
    let overrides = length("overrides");
    if overrides > 0 {
        println!("The project has its own value for {overrides} of these tokens.");
    }
    if !problems.is_empty() {
        println!("{}:", count(problems.len(), "new error"));
        for d in problems.iter().take(LISTED) {
            println!("  {d}");
        }
        if problems.len() > LISTED {
            println!("  and {} more", problems.len() - LISTED);
        }
    }
    let done = if path.is_some() {
        "Attached"
    } else {
        "Detached"
    };
    if apply {
        println!(
            "{done} {}.",
            text(if path.is_some() { "path" } else { "replaces" })
        );
    } else if check {
        println!("Nothing was written.");
    } else {
        println!("Nothing was written. Fix the errors, or run it again with --force.");
    }
    Ok(code)
}

fn sections(cli: &Cli, command: &SectionsCommand) -> Result<ExitCode> {
    use serde_json::{Value, json};
    let request = match command {
        SectionsCommand::New {
            name,
            screens,
            id,
            columns,
        } => {
            json!({ "cmd": "new_section", "name": name, "screens": screens, "id": id, "columns": columns })
        }
        SectionsCommand::Set {
            section,
            name,
            add,
            remove,
            columns,
            auto_columns,
        } => {
            let mut request = json!({ "cmd": "set_section", "section": section, "name": name, "add": add, "remove": remove });
            if columns.is_some() || *auto_columns {
                request["columns"] = json!(columns);
            }
            request
        }
        SectionsCommand::Note {
            section,
            note,
            text,
            after,
            first,
            remove,
        } => {
            let mut change = json!({ "text": text });
            if after.is_some() || *first {
                change["after"] = json!(after);
            }
            let change = if *remove { Value::Null } else { change };
            json!({ "cmd": "set_section", "section": section, "notes": { note: change } })
        }
        SectionsCommand::AddNote {
            section,
            text,
            after,
        } => {
            json!({ "cmd": "set_section", "section": section, "addNote": { "text": text, "after": after } })
        }
        SectionsCommand::Place {
            screen,
            index,
            section,
            no_section: _,
        } => {
            json!({ "cmd": "place_screen", "screen": screen, "section": section, "index": index })
        }
        SectionsCommand::Move { section, index } => {
            json!({ "cmd": "reorder_section", "section": section, "index": index })
        }
        SectionsCommand::Remove { section } => {
            json!({ "cmd": "remove_section", "section": section })
        }
    };
    let mut session = screens_ffi::Session::open(&cli.project).map_err(anyhow::Error::msg)?;
    let mut reply = session.handle(&request);
    if reply["ok"] != true {
        bail!("{}", reply["error"].as_str().unwrap_or("failed"));
    }
    if cli.json {
        if let Some(reply) = reply.as_object_mut() {
            reply.remove("ok");
        }
        print_json(&reply);
        return Ok(ExitCode::SUCCESS);
    }
    let id = reply["section"]["id"].as_str().unwrap_or_default();
    match (session.project.section(id), command) {
        (Some(section), _) => print_section(&section),
        (None, SectionsCommand::Place { screen, .. }) => println!("{screen} is in no section"),
        (None, _) => println!("Removed {}", reply["removed"].as_str().unwrap_or_default()),
    }
    for d in reply["diagnostics"].as_array().into_iter().flatten() {
        println!("{}", serde_json::from_value::<Diagnostic>(d.clone())?);
    }
    Ok(ExitCode::SUCCESS)
}

/// Adds the view a screen is a version of and its platform, if it has them.
fn with_view(project: &Project, screen: &str, mut row: serde_json::Value) -> serde_json::Value {
    if let Some(version) = project.version_of(screen) {
        row["view"] = version.view.into();
        row["platform"] = version.platform.into();
    }
    row
}

/// A section with its screens, and its notes where they are read.
fn print_section(section: &SectionInfo) {
    println!("  {:<20} {}  ({})", section.id, section.name, section.file);
    let notes = |after: Option<&String>| {
        for note in section.notes.iter().filter(|n| n.after.as_ref() == after) {
            println!("    {}: \"{}\"", note.id, note.text);
        }
    };
    notes(None);
    for screen in &section.screens {
        println!("    {screen}");
        notes(Some(screen));
    }
}

fn strings(cli: &Cli, command: &StringsCommand) -> Result<ExitCode> {
    let request = match command {
        StringsCommand::List { locale, todo } => {
            serde_json::json!({ "cmd": "strings", "locale": locale, "todo": todo })
        }
        StringsCommand::Set {
            id,
            text,
            locale,
            description,
            force,
        } => {
            let about = description.iter().map(|d| (id.clone(), d.clone()));
            let descriptions: std::collections::BTreeMap<_, _> = about.collect();
            serde_json::json!({ "cmd": "set_strings", "strings": { id: text }, "locale": locale, "descriptions": descriptions, "force": force })
        }
        StringsCommand::Remove { id, locale, force } => {
            serde_json::json!({ "cmd": "set_strings", "strings": { id: null }, "locale": locale, "force": force })
        }
        StringsCommand::Extract {
            screen,
            node,
            id,
            field,
            breakpoint,
            force,
        } => {
            let list = [serde_json::json!({ "node": node, "field": field, "id": id })];
            return edit(
                cli,
                serde_json::json!({ "cmd": "extract_strings", "screen": screen, "strings": list, "breakpoint": breakpoint, "force": force }),
            );
        }
        StringsCommand::ExtractComponent {
            component,
            id,
            node,
            prop,
            field,
            force,
        } => {
            let list =
                [serde_json::json!({ "node": node, "prop": prop, "field": field, "id": id })];
            serde_json::json!({ "cmd": "extract_strings", "component": component, "strings": list, "force": force })
        }
    };
    let mut session = screens_ffi::Session::open(&cli.project).map_err(anyhow::Error::msg)?;
    let reply = session.handle(&request);
    if reply["ok"] != true {
        bail!("{}", reply["error"].as_str().unwrap_or("failed"));
    }
    if !matches!(command, StringsCommand::List { .. }) {
        let diagnostics: Vec<Diagnostic> = serde_json::from_value(reply["diagnostics"].clone())?;
        // The edit is saved, whatever is left to fix.
        let _ = report(cli, &diagnostics);
        return Ok(ExitCode::SUCCESS);
    }
    let list = &reply["strings"];
    if cli.json {
        print_json(list);
        return Ok(ExitCode::SUCCESS);
    }
    for entry in list.as_array().into_iter().flatten() {
        let part = |key: &str| entry[key].as_str().unwrap_or_default();
        println!("{}: {}", part("id"), part("text"));
        match (part("translation"), part("todo")) {
            ("", "") => {}
            ("", todo) => println!("  {todo}"),
            (translation, "") => println!("  {translation}"),
            (translation, todo) => println!("  {translation} ({todo})"),
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn svg(cli: &Cli, command: &SvgCommand) -> Result<ExitCode> {
    match command {
        SvgCommand::Export {
            screen,
            node,
            breakpoint,
            state,
            out,
        } => {
            let mut session =
                screens_ffi::Session::open(&cli.project).map_err(anyhow::Error::msg)?;
            let name = node.as_ref().unwrap_or(screen).replace('/', "-");
            let out = out
                .clone()
                .unwrap_or_else(|| PathBuf::from(format!("{name}.svg")));
            let reply = session.handle(&serde_json::json!({ "cmd": "export_svg", "screen": screen, "node": node, "breakpoint": breakpoint, "state": state }));
            let Some(text) = reply["svg"].as_str() else {
                bail!("{}", reply["error"].as_str().unwrap_or("failed"));
            };
            std::fs::write(&out, text).with_context(|| format!("writing {}", out.display()))?;
            if cli.json {
                print_json(&serde_json::json!({ "written": out }));
            } else {
                println!("Wrote {}", out.display());
            }
            Ok(ExitCode::SUCCESS)
        }
        SvgCommand::Import {
            screen,
            file,
            id,
            parent,
            slot,
            label,
            ink,
            force,
        } => {
            let text = std::fs::read_to_string(file)
                .with_context(|| format!("reading {}", file.display()))?;
            let stem = file.file_stem().unwrap_or_default().to_string_lossy();
            let id = id.clone().unwrap_or_else(|| {
                let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
                stem.replace(|c| !plain(c), "-")
            });
            let mut session =
                screens_ffi::Session::open(&cli.project).map_err(anyhow::Error::msg)?;
            let reply = session.handle(&serde_json::json!({
                "cmd": "import_svg", "screen": screen, "svg": text, "id": id, "name": stem,
                "parent": parent, "slot": slot, "label": label, "ink": ink, "force": force
            }));
            if reply["ok"] != true {
                bail!("{}", reply["error"].as_str().unwrap_or("failed"));
            }
            if cli.json {
                print_json(
                    &serde_json::json!({ "node": id, "warnings": reply["warnings"], "diagnostics": reply["diagnostics"] }),
                );
            } else {
                for w in reply["warnings"].as_array().into_iter().flatten() {
                    eprintln!("note: {}", w.as_str().unwrap_or_default());
                }
                println!("Added `{id}` to {screen}");
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn print_selection(state: &serde_json::Value) {
    if state["running"] != true {
        println!(
            "{}",
            state["message"].as_str().unwrap_or("The app isn't open")
        );
        return;
    }
    let Some(id) = state["screen"]["id"].as_str() else {
        println!("No screen open");
        return;
    };
    let at = state["breakpoint"]
        .as_str()
        .map(|b| format!(" at {b}"))
        .unwrap_or_else(|| " (base design)".into());
    let at = match state["state"].as_str() {
        Some(s) => format!(" in {s}{at}"),
        None => at,
    };
    let name = state["screen"]["name"].as_str().unwrap_or(id);
    println!("Screen: {name} ({id}){at}");
    match state["selection"].as_array().map(Vec::as_slice) {
        None | Some([]) => println!("Nothing selected"),
        Some(nodes) => {
            println!("Selected:");
            for n in nodes {
                let r = &n["rect"];
                let label = n["name"].as_str().or(n["id"].as_str()).unwrap_or("?");
                println!(
                    "  {:<20} {:<9} {label}  at {}, {}  {} × {}",
                    n["id"].as_str().unwrap_or("?"),
                    n["type"].as_str().unwrap_or(""),
                    r["x"],
                    r["y"],
                    r["w"],
                    r["h"],
                );
            }
        }
    }
    if let Some(gone) = state["missing"].as_array() {
        let ids: Vec<&str> = gone.iter().filter_map(|v| v.as_str()).collect();
        println!("No longer on the screen: {}", ids.join(", "));
    }
    if let Some(n) = state["windows"].as_u64().filter(|n| *n > 1) {
        println!("{} windows open; showing the one used last", n);
    }
}

/// Prints JSON indented for a person at a terminal, and on one line for the
/// agents and scripts that read it through a pipe or from a file.
fn print_json(v: &impl serde::Serialize) {
    if std::io::stdout().is_terminal() {
        print_indented_json(v);
    } else {
        println!("{}", serde_json::to_string(v).expect("serializable"));
    }
}

fn print_indented_json(v: &impl serde::Serialize) {
    println!("{}", serde_json::to_string_pretty(v).expect("serializable"));
}

fn report(cli: &Cli, diags: &[Diagnostic]) -> ExitCode {
    let errors = diags
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .count();
    let warnings = diags.len() - errors;
    if cli.json {
        print_json(
            &serde_json::json!({ "ok": errors == 0, "errors": errors, "warnings": warnings, "diagnostics": diags }),
        );
    } else {
        for d in diags {
            println!("{d}");
        }
        println!("{errors} error(s), {warnings} warning(s)");
    }
    if has_errors(diags) {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn run(cli: &Cli) -> Result<ExitCode> {
    match &cli.command {
        Command::Init(options) => init::run(options, cli.json),
        Command::Mcp {
            command: Some(McpCommand::Setup(options)),
        } => mcp_setup::run(options, &cli.project, cli.json),
        Command::Mcp { command: None } => {
            screens_mcp::run_stdio(&cli.project).map_err(anyhow::Error::msg)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Validate => {
            let project = open(cli)?;
            Ok(report(
                cli,
                &validate_project_with(&project, &SkiaRasterRenderer::for_project(&project.root)),
            ))
        }
        Command::A11y {
            screen,
            breakpoint,
            state,
            modes,
            locale,
        } => {
            let project = open(cli)?;
            let (resolved, _) = resolve_view(
                &project,
                screen,
                &View {
                    breakpoint: breakpoint.as_deref(),
                    state: state.as_deref(),
                    modes: modes_in(&project, modes)?,
                    locale: locale_in(&project, locale)?.as_deref(),
                    ..View::default()
                },
                &SkiaRasterRenderer::for_project(&project.root),
            )?;
            let tree = accessibility_tree(&resolved);
            let diags = check_screen_in(&project, &resolved);
            let arrival = states::arrival(&project, &resolved);
            if cli.json {
                let mut reply = serde_json::json!({ "readingOrder": tree, "diagnostics": diags });
                if let Some(arrival) = &arrival {
                    reply["arrival"] = serde_json::json!(arrival);
                }
                print_json(&reply);
                return Ok(if has_errors(&diags) {
                    ExitCode::FAILURE
                } else {
                    ExitCode::SUCCESS
                });
            }
            if let Some(arrival) = &arrival {
                println!("When `{}` appears: {arrival}\n", arrival.state);
            }
            println!("Reading order for {}:", resolved.name);
            for (i, e) in tree.iter().enumerate() {
                let level = e.level.map(|l| format!(" {l}")).unwrap_or_default();
                let role = format!("{:?}", e.role).to_lowercase();
                // Untranslated text, which is read in another language.
                let lang = e
                    .lang
                    .as_ref()
                    .filter(|l| Some(*l) != resolved.locale.as_ref());
                let lang = lang.map(|l| format!(" ({l})")).unwrap_or_default();
                let states: String = e.states.iter().map(|s| format!(", {s}")).collect();
                println!(
                    "{:>3}. [{role}{level}{states}] {}{lang}",
                    i + 1,
                    if e.name.is_empty() {
                        "(no name)"
                    } else {
                        &e.name
                    }
                );
            }
            println!();
            Ok(report(cli, &diags))
        }
        Command::Render {
            screen,
            breakpoint,
            state,
            modes,
            locale,
            text_scale: larger,
            out,
            scale,
        } => {
            let project = open(cli)?;
            let modes = modes_in(&project, modes)?;
            let locale = locale_in(&project, locale)?;
            let larger = text_scale(larger.unwrap_or(1.0)).map_err(anyhow::Error::msg)?;
            let mut renderer = SkiaRasterRenderer::for_project(&project.root);
            let (resolved, mut diags) = resolve_view(
                &project,
                screen,
                &View {
                    breakpoint: breakpoint.as_deref(),
                    state: state.as_deref(),
                    modes: modes.clone(),
                    locale: locale.as_deref(),
                    text_scale: larger,
                },
                &renderer,
            )?;
            diags.extend(check_scaled_text(&resolved, &renderer));
            for d in &diags {
                eprintln!("{d}");
            }
            let list = display_list(&resolved);
            let opts = RenderOptions {
                scale: *scale,
                assets_root: project.root.clone(),
            };
            let png = renderer.render_png(&list, &opts)?;
            let out = out.clone().unwrap_or_else(|| {
                let mut name = screen.clone();
                if let Some(bp) = breakpoint {
                    name.push_str(&format!("@{bp}"));
                }
                if let Some(state) = &resolved.state {
                    name.push_str(&format!("+{}", safe(state)));
                }
                if let Some(locale) = &locale {
                    name.push_str(&format!(".{locale}"));
                }
                for mode in modes.values() {
                    name.push_str(&format!(".{mode}"));
                }
                if let Some(label) = scale_label(larger) {
                    name.push_str(&format!(".{label}"));
                }
                PathBuf::from(format!("{name}.png"))
            });
            std::fs::write(&out, png).with_context(|| format!("writing {}", out.display()))?;
            if cli.json {
                print_json(&serde_json::json!({ "written": out, "diagnostics": diags }));
            } else {
                println!("Wrote {}", out.display());
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Export {
            screens,
            out,
            scale,
            base_only,
            state,
            all_states,
            modes,
            all_modes,
            locale,
            all_locales,
            text_scale,
            add_text_scales,
            a11y,
        } => {
            let project = open(cli)?;
            let opts = ExportOptions {
                dir: out.clone(),
                screens: screens.clone(),
                scale: *scale,
                breakpoints: !base_only,
                state: state.clone(),
                all_states: *all_states,
                modes: modes_in(&project, modes)?,
                all_modes: *all_modes,
                locale: locale.clone(),
                all_locales: *all_locales,
                text_scale: *text_scale,
                add_text_scales: add_text_scales.clone(),
                a11y: *a11y,
            };
            let report = export(
                &project,
                &mut SkiaRasterRenderer::for_project(&project.root),
                &opts,
            )?;
            if cli.json {
                print_json(&report);
            } else {
                for image in &report.images {
                    for d in &image.diagnostics {
                        // The same problem can be in one image or in several.
                        if image.modes.is_empty()
                            && image.locale.is_none()
                            && image.text_scale.is_none()
                        {
                            eprintln!("{d}");
                        } else {
                            eprintln!("{}: {d}", image.image);
                        }
                    }
                    match &image.a11y {
                        Some(a) => println!("Wrote {}, {}, {}", image.image, a.image, a.notes),
                        None => println!("Wrote {}", image.image),
                    }
                }
                println!(
                    "Exported {} image{} to {}",
                    report.images.len(),
                    if report.images.len() == 1 { "" } else { "s" },
                    out.join(screens_render::export::INDEX_FILE).display()
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Inspect {
            screen,
            breakpoint,
            state,
            modes,
            locale,
            node,
            depth,
        } => {
            let project = open(cli)?;
            let (resolved, diags) = resolve_view(
                &project,
                screen,
                &View {
                    breakpoint: breakpoint.as_deref(),
                    state: state.as_deref(),
                    modes: modes_in(&project, modes)?,
                    locale: locale_in(&project, locale)?.as_deref(),
                    ..View::default()
                },
                &SkiaRasterRenderer::for_project(&project.root),
            )?;
            let progress = states::progress(&project.screens[screen].doc);
            let mut reply =
                serde_json::json!({ "screen": resolved, "diagnostics": diags, "states": progress });
            let part = Part {
                node: node.clone(),
                depth: *depth,
            };
            part.keep(&mut reply).map_err(anyhow::Error::msg)?;
            print_json(&reply);
            Ok(ExitCode::SUCCESS)
        }
        Command::AddPlatform {
            platform,
            check,
            only,
        } => add_platform(cli, platform, *check, only.as_deref()),
        Command::Library { command } => library(cli, command),
        Command::Breakpoints => {
            let project = open(cli)?;
            let (system, diags) = system_breakpoints(&project);
            let rows: Vec<_> = system
                .iter()
                .map(|b| {
                    let screens: Vec<&str> = project
                        .screens
                        .values()
                        .filter(|s| s.doc.breakpoints.contains_key(&b.name))
                        .map(|s| s.doc.id.as_str())
                        .collect();
                    serde_json::json!({ "name": b.name, "token": b.token, "minWidth": b.min_width, "description": b.description, "default": b.default, "screens": screens })
                })
                .collect();
            if cli.json {
                print_json(&serde_json::json!({ "breakpoints": rows, "diagnostics": diags }));
            } else {
                if system.iter().any(|b| b.default) {
                    let group = project
                        .manifest
                        .breakpoints
                        .as_deref()
                        .unwrap_or(screens_core::breakpoints::DEFAULT_GROUP);
                    println!(
                        "The design system has no breakpoints, so these defaults apply. Add `{group}.<name>` dimension tokens to set your own."
                    );
                }
                for r in &rows {
                    let screens: Vec<&str> = r["screens"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter_map(|v| v.as_str())
                        .collect();
                    println!(
                        "{:<10} {:>6}pt and wider   {}",
                        r["name"].as_str().unwrap(),
                        r["minWidth"].as_f64().unwrap_or(0.0),
                        if screens.is_empty() {
                            "(no screens)".to_owned()
                        } else {
                            screens.join(", ")
                        }
                    );
                }
            }
            for d in &diags {
                eprintln!("{d}");
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Modes => {
            let project = open(cli)?;
            let rows: Vec<_> = project
                .modes
                .collections
                .iter()
                .map(|c| {
                    let screens: std::collections::BTreeMap<&str, &str> = project
                        .ordered_screens()
                        .into_iter()
                        .filter_map(|s| {
                            Some((s.doc.id.as_str(), s.doc.modes.get(&c.name)?.as_str()))
                        })
                        .collect();
                    let mut row = serde_json::json!(c);
                    row["screens"] = serde_json::json!(screens);
                    row
                })
                .collect();
            if cli.json {
                print_json(
                    &serde_json::json!({ "collections": rows, "resolver": project.modes.file }),
                );
            } else if rows.is_empty() {
                println!(
                    "The design system has no token collections. Add a tokens/<name>.resolver.json to define some."
                );
            } else {
                for (c, r) in project.modes.collections.iter().zip(&rows) {
                    let modes: Vec<String> = c
                        .modes
                        .iter()
                        .map(|m| {
                            let default = if *m == c.default { " (default)" } else { "" };
                            format!("{m}{default}")
                        })
                        .collect();
                    let by_width = if c.by_width {
                        "  (picked by width)"
                    } else {
                        ""
                    };
                    println!("{:<16} {}{by_width}", c.name, modes.join(", "));
                    for (screen, mode) in r["screens"].as_object().into_iter().flatten() {
                        println!("  {screen} is set to {}", mode.as_str().unwrap_or_default());
                    }
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::SetMode {
            screen,
            collection,
            mode,
            node,
            breakpoint,
            state,
            inherit: _,
            force,
        } => edit(
            cli,
            serde_json::json!({ "cmd": "set_mode", "screen": screen, "node": node, "collection": collection, "mode": mode, "breakpoint": breakpoint, "state": state, "force": force }),
        ),
        Command::Svg { command } => svg(cli, command),
        Command::Strings { command } => strings(cli, command),
        Command::Combine {
            screen,
            op,
            nodes,
            force,
        } => {
            let op = op.to_possible_value().expect("none are skipped");
            edit(
                cli,
                serde_json::json!({ "cmd": "combine", "screen": screen, "op": op.get_name(), "nodes": nodes, "force": force }),
            )
        }
        Command::Bench {
            screens,
            layers,
            iterations,
            budget,
        } => {
            let dir = std::env::temp_dir().join(format!("screens-bench-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir)?;
            let results = bench::generate(&dir, *screens, *layers)
                .and_then(|_| bench::run(&dir, *screens, *layers, *iterations));
            let _ = std::fs::remove_dir_all(&dir);
            let results = results?;
            let over = match budget {
                Some(path) => {
                    let budgets: serde_json::Value = serde_json::from_str(
                        &std::fs::read_to_string(path)
                            .with_context(|| format!("reading {}", path.display()))?,
                    )?;
                    bench::over_budget(&results, &budgets)
                }
                None => Vec::new(),
            };
            if cli.json {
                print_json(&serde_json::json!({ "results": results, "overBudget": over }));
            } else {
                println!(
                    "{} generated screens x {} layers (+ starter), median of {}:",
                    results.screens, results.layers_per_screen, results.iterations
                );
                for (name, ms) in results.stages() {
                    println!("  {:<12} {ms:>9.1} ms", name.trim_end_matches("_ms"));
                }
                for o in &over {
                    eprintln!("{o}");
                }
            }
            Ok(if over.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }
        Command::Comments { all } => {
            let project = open(cli)?;
            let rows: Vec<_> = project
                .screens
                .values()
                .flat_map(|s| s.doc.comments.iter().map(move |c| (s, c)))
                .filter(|(_, c)| *all || !c.resolved)
                .collect();
            if cli.json {
                let list: Vec<_> = rows
                    .iter()
                    .map(|(s, c)| serde_json::json!({ "screen": s.doc.id, "comment": c }))
                    .collect();
                print_json(&serde_json::json!({ "comments": list }));
            } else if rows.is_empty() {
                println!("No {}comments", if *all { "" } else { "open " });
            } else {
                for (s, c) in rows {
                    let at = c
                        .node
                        .as_deref()
                        .map(|n| format!(" on {n}"))
                        .unwrap_or_default();
                    let done = if c.resolved { " (resolved)" } else { "" };
                    let by = c
                        .author
                        .as_deref()
                        .map(|a| format!(" by {a}"))
                        .unwrap_or_default();
                    println!("{}/{}{at}{by}{done}: {}", s.doc.id, c.id, c.text);
                    for r in &c.replies {
                        let by = r.author.as_deref().unwrap_or("someone");
                        println!("    {by}: {}", r.text);
                    }
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Set {
            screen,
            node,
            field,
            value,
            breakpoint,
            state,
            force,
        } => {
            let value = json_or_text(value);
            edit(
                cli,
                serde_json::json!({ "cmd": "set", "screen": screen, "node": node, "field": field, "value": value, "breakpoint": breakpoint, "state": state, "force": force, "keepStrings": true }),
            )
        }
        Command::Explore { screen, id, name } => edit(
            cli,
            serde_json::json!({ "cmd": "new_screen", "area": "exploration", "from": screen, "id": id, "screen": id, "name": name.as_ref().unwrap_or(id) }),
        ),
        Command::Promote {
            exploration,
            as_new,
            check,
        } => {
            let mut session =
                screens_ffi::Session::open(&cli.project).map_err(anyhow::Error::msg)?;
            let reply = session.handle(&serde_json::json!({ "cmd": "promote", "screen": exploration, "asNew": as_new, "check": check }));
            if reply["ok"] != true {
                bail!("{}", reply["error"].as_str().unwrap_or("failed"));
            }
            let ready = !check || reply["ready"] == true;
            if cli.json {
                print_json(&reply);
            } else {
                let diags = reply["diagnostics"].as_array().into_iter().flatten();
                for d in diags {
                    println!("{}", serde_json::from_value::<Diagnostic>(d.clone())?);
                }
                let screen = reply["screen"].as_str().unwrap_or_default();
                if reply["replacedChanged"] == true {
                    println!(
                        "note: {screen} was changed after {exploration} was copied from it; replacing it drops those changes"
                    );
                }
                match (
                    *check,
                    ready,
                    reply["replaces"] == true || reply["replaced"] == true,
                ) {
                    (true, false, _) => println!("{exploration} is not ready for production"),
                    (true, true, true) => println!("{exploration} is ready to replace {screen}"),
                    (true, true, false) => println!("{exploration} is ready to be a new screen"),
                    (false, _, true) => println!("{screen} is now the design from {exploration}"),
                    (false, _, false) => println!("{screen} is now a production screen"),
                }
            }
            Ok(if ready {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }
        Command::AddNode {
            screen,
            node,
            place,
            breakpoint,
            state,
            force,
        } => {
            let text = match node.as_str() {
                "-" => std::io::read_to_string(std::io::stdin()).context("reading the layer")?,
                json => json.to_owned(),
            };
            let node: serde_json::Value =
                serde_json::from_str(&text).context("the layer must be JSON")?;
            edit(
                cli,
                serde_json::json!({ "cmd": "add_node", "screen": screen, "node": node, "parent": place.parent, "slot": place.slot, "index": place.index, "breakpoint": breakpoint, "state": state, "force": force }),
            )
        }
        Command::MoveInto {
            screen,
            node,
            place,
            breakpoint,
            force,
        } => edit(
            cli,
            serde_json::json!({ "cmd": "move_into", "screen": screen, "node": node, "parent": place.parent, "slot": place.slot, "index": place.index, "breakpoint": breakpoint, "force": force }),
        ),
        Command::ReorderNode {
            screen,
            node,
            index,
            breakpoint,
            state,
            force,
            reset: _,
        } => edit(
            cli,
            serde_json::json!({ "cmd": "reorder_node", "screen": screen, "node": node, "index": index, "breakpoint": breakpoint, "state": state, "force": force }),
        ),
        Command::ReorderScreen { screen, index } => {
            let mut project = open(cli)?;
            screens_core::edit::reorder_screen(&mut project, screen, *index)?;
            let order = project.screen_order();
            if cli.json {
                print_json(&serde_json::json!({ "screens": order }));
            } else {
                println!("{}", order.join(", "));
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::PromoteToken {
            screen,
            node,
            field,
            token,
            breakpoint,
        } => {
            let mut project = open(cli)?;
            let file = screens_core::edit::promote_to_token(
                &mut project,
                screen,
                node,
                field,
                token,
                breakpoint.as_deref(),
            )?;
            let file = file
                .strip_prefix(&project.root)
                .unwrap_or(&file)
                .to_string_lossy()
                .replace('\\', "/");
            if cli.json {
                print_json(&serde_json::json!({ "token": token, "file": file }));
            } else {
                println!("{node}.{field} now uses {{{token}}} (added to {file})");
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Selection => {
            let session = screens_ffi::Session::open(&cli.project).map_err(anyhow::Error::msg)?;
            let state = session.app_state_reply();
            if cli.json {
                print_json(&state);
            } else {
                print_selection(&state);
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::List => {
            let project = open(cli)?;
            let screens: Vec<_> = project
                .ordered_screens()
                .into_iter()
                .map(|s| with_view(&project, &s.doc.id, serde_json::json!({ "id": s.doc.id, "name": s.doc.name, "file": s.path, "code": s.doc.code })))
                .collect();
            let explorations: Vec<_> = project
                .explorations()
                .into_iter()
                .map(|s| with_view(&project, &s.doc.id, serde_json::json!({ "id": s.doc.id, "name": s.doc.name, "file": s.path, "explores": s.doc.explores })))
                .collect();
            let sections = project.ordered_sections();
            let components: Vec<_> = project
                .components
                .values()
                .map(|c| serde_json::json!({ "id": c.doc.id, "name": c.doc.name, "file": c.path, "props": c.doc.props, "slots": c.doc.slots, "states": component_states::in_order(&c.doc), "code": c.doc.code }))
                .collect();
            if cli.json {
                print_json(
                    &serde_json::json!({ "name": project.manifest.name, "screens": screens, "explorations": explorations, "sections": sections, "components": components }),
                );
            } else {
                println!("{}", project.manifest.name);
                println!("Screens:");
                for s in project.ordered_screens() {
                    let of = match project.version_of(&s.doc.id) {
                        Some(v) => format!(", {} for {}", v.view, v.platform),
                        None => String::new(),
                    };
                    println!("  {:<20} {}  ({}){of}", s.doc.id, s.doc.name, s.path);
                }
                if !explorations.is_empty() {
                    println!("Explorations:");
                }
                for s in project.explorations() {
                    let of = match &s.doc.explores {
                        Some(id) => format!("explores {id}"),
                        None => "no final screen yet".to_owned(),
                    };
                    println!("  {:<20} {}  ({}), {of}", s.doc.id, s.doc.name, s.path);
                }
                if !sections.is_empty() {
                    println!("Sections:");
                }
                sections.iter().for_each(print_section);
                println!("Components:");
                for c in project.components.values() {
                    let code: Vec<String> = c
                        .doc
                        .code
                        .iter()
                        .map(|(f, b)| format!("{f}: {}", b.name))
                        .collect();
                    let code = if code.is_empty() {
                        String::new()
                    } else {
                        format!("  [{}]", code.join(", "))
                    };
                    let slots: Vec<&str> = c.doc.slots.keys().map(String::as_str).collect();
                    let slots = match slots.len() {
                        0 => String::new(),
                        1 => format!("  slot: {}", slots[0]),
                        _ => format!("  slots: {}", slots.join(", ")),
                    };
                    println!("  {:<20} {}{code}{slots}", c.doc.id, c.doc.name);
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Sections { command } => sections(cli, command),
        Command::Look { command } => look::run(cli, command),
        Command::AppScreens { from } => {
            let found = match from {
                Some(folder) => find_app_screens(folder)?,
                None => app_screens(&open(cli)?)?,
            };
            if cli.json {
                print_json(&found);
            } else {
                app_screens::print(&found);
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Capture { command } => capture::run(cli, command),
        Command::Usages { component } => {
            let uses = component_usages(&open(cli)?, component)?;
            if cli.json {
                print_json(&serde_json::json!({ "uses": uses }));
            } else {
                usages::print(component, &uses);
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Tokens {
            command:
                TokensCommand::Import {
                    files,
                    dark,
                    name,
                    check,
                    overwrite,
                },
        } => {
            if !cli.project.join(MANIFEST_FILE).is_file() {
                bail!(
                    "{} is not a Screens project (no {MANIFEST_FILE})",
                    cli.project.display()
                );
            }
            let replace = match (check, overwrite) {
                (true, _) => Replace::Check,
                (_, true) => Replace::Always,
                _ => Replace::Safely,
            };
            let sources = import::read_sources(files, dark)?;
            let name = import::saved_name(&sources, name.as_deref())?;
            let r = import::import_sources(&name, &sources, &cli.project, replace);
            let r = match r {
                Err(e @ import::ImportError::LosesEdits(_)) => {
                    bail!("{e}. See them with --check, or go ahead with --overwrite")
                }
                r => r?,
            };
            if cli.json {
                print_json(
                    &serde_json::json!({ "written": r.written, "tokens": r.tokens, "skipped": r.skipped, "listedIn": r.listed_in, "changes": r.changes, "dark": r.dark.as_ref().map(|d| serde_json::json!({
                        "written": d.written, "tokens": d.tokens, "collection": d.collection, "mode": d.mode, "from": d.from
                    })), "keepsDark": r.keeps_dark }),
                );
            } else {
                let done = if *check { "Would import" } else { "Imported" };
                println!("{done} {} tokens into {}", r.tokens, r.written.display());
                if let Some(d) = &r.dark {
                    println!(
                        "  {} dark values into {}, as `{}` in `{}`, from {}",
                        d.tokens,
                        d.written.display(),
                        d.mode,
                        d.collection,
                        d.from.join("; ")
                    );
                }
                for path in &r.keeps_dark {
                    println!(
                        "  kept the project's dark value of {path}; the files give none to use"
                    );
                }
                if let Some(changes) = &r.changes {
                    print_changes(changes, *check);
                }
                for s in &r.skipped {
                    println!("  skipped {s}");
                }
                if let Some(resolver) = &r.listed_in {
                    println!("  added to {}", resolver.display());
                }
                if *check {
                    println!("Nothing was written.");
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Tokens {
            command: TokensCommand::Create { tokens, force },
        } => {
            let mut values = serde_json::Map::new();
            add_values(&mut values, tokens)?;
            change(
                cli,
                serde_json::json!({ "cmd": "create_tokens", "tokens": values, "force": force }),
            )
        }
        Command::Tokens {
            command: TokensCommand::Set { tokens, force },
        } => {
            let mut values = serde_json::Map::new();
            add_values(&mut values, tokens)?;
            change(
                cli,
                serde_json::json!({ "cmd": "set_tokens", "tokens": values, "force": force }),
            )
        }
        Command::Delete { kind, ids } => {
            let kind = match kind {
                DeleteKind::Screen => "screen",
                DeleteKind::Component => "component",
                DeleteKind::Token => "token",
            };
            change(
                cli,
                serde_json::json!({ "cmd": "delete", "kind": kind, "ids": ids }),
            )
        }
        Command::Tokens {
            command:
                TokensCommand::SetMode {
                    token,
                    mode,
                    value,
                    also,
                    force,
                },
        } => {
            let Some((collection, name)) = mode.split_once('=') else {
                bail!("`{mode}` should be `collection=mode`, such as `color-mode=dark`");
            };
            let mut values = serde_json::Map::new();
            values.insert(token.clone(), json_or_text(value));
            add_values(&mut values, also)?;
            change(
                cli,
                serde_json::json!({ "cmd": "set_token_mode", "collection": collection.trim(), "mode": name.trim(), "values": values, "force": force }),
            )
        }
        Command::Tokens {
            command: TokensCommand::List { modes, field },
        } => {
            let project = open(cli)?;
            let tokens = project.tokens_in(&modes_in(&project, modes)?);
            let listed: Vec<&screens_core::tokens::Token> = match field {
                None => tokens.tokens.values().collect(),
                Some(field) => tokens.for_field(field).ok_or_else(|| {
                    let fields: Vec<&str> = screens_core::tokens::SCOPES
                        .iter()
                        .flat_map(|s| s.fields.iter().copied())
                        .collect();
                    anyhow::anyhow!(
                        "`{field}` takes no scoped tokens; fields are {}",
                        fields.join(", ")
                    )
                })?,
            };
            let mut rows = Vec::new();
            for token in listed {
                let path = &token.path;
                let mut row = serde_json::json!({ "path": path, "description": token.description });
                if let Some(scopes) = &token.scopes {
                    row["scopes"] = serde_json::json!(scopes);
                }
                if let Some(how) = tokens.inferred(path) {
                    row["inferred"] = how.into();
                }
                let kind = tokens
                    .kind_of(path)
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| "?".into());
                let value = match kind.as_str() {
                    "color" => tokens
                        .space_color(path)
                        .map(|c| {
                            // Hex stays the value for scripts; wider colors add their own form.
                            let hex = c.to_color().to_hex();
                            let in_srgb = c.in_gamut(ColorSpace::Srgb);
                            row["inSrgb"] = in_srgb.into();
                            let mut shown = hex.clone();
                            if c.space != ColorSpace::Srgb {
                                row["css"] = c.to_css().into();
                                shown = format!("{hex}  {}", c.to_css());
                            }
                            if !in_srgb {
                                shown.push_str("  (outside sRGB)");
                            }
                            row["shown"] = shown.into();
                            hex
                        })
                        .map_err(|e| e.to_string()),
                    "dimension" => tokens
                        .dimension(path)
                        .map(|v| format!("{v}pt"))
                        .map_err(|e| e.to_string()),
                    "file" => tokens
                        .image(path)
                        .map(|(file, _)| file)
                        .map_err(|e| e.to_string()),
                    "duration" => tokens
                        .duration(path)
                        .map(|v| format!("{v}ms"))
                        .map_err(|e| e.to_string()),
                    "cubicBezier" | "transition" => tokens
                        .motion(path)
                        .map(|v| v.unwrap_or_default().to_string())
                        .map_err(|e| e.to_string()),
                    _ => tokens
                        .resolve(path)
                        .map(|(_, v)| v.to_string())
                        .map_err(|e| e.to_string()),
                };
                let value = value.unwrap_or_else(|e| format!("error: {e}"));
                row["type"] = kind.into();
                row["value"] = value.into();
                // The modes that change this token.
                let varies = project.modes.varies_with(path);
                if !varies.is_empty() {
                    row["modes"] = serde_json::json!(varies);
                }
                rows.push(row);
            }
            let shown: Vec<_> = rows
                .iter_mut()
                .map(|r| r.as_object_mut().unwrap().remove("shown"))
                .collect();
            if cli.json {
                print_json(&rows);
            } else {
                for (r, shown) in rows.iter().zip(&shown) {
                    let varies = match r["modes"].as_object() {
                        Some(m) => {
                            let names: Vec<&str> = m.keys().map(String::as_str).collect();
                            format!("  (varies by {})", names.join(", "))
                        }
                        None => String::new(),
                    };
                    let inferred = match r["inferred"].as_str() {
                        Some(how) => format!("  (inferred: {how})"),
                        None => String::new(),
                    };
                    println!(
                        "{:<36} {:<12} {}{varies}{inferred}",
                        r["path"].as_str().unwrap(),
                        r["type"].as_str().unwrap(),
                        shown.as_ref().unwrap_or(&r["value"]).as_str().unwrap()
                    );
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Schema { kind } => {
            let kind = match kind {
                Kind::Manifest => SchemaKind::Manifest,
                Kind::Screen => SchemaKind::Screen,
                Kind::Component => SchemaKind::Component,
                Kind::Section => SchemaKind::Section,
            };
            // The files in `spec/schema/` are written from this.
            print_indented_json(&json_schema(kind));
            Ok(ExitCode::SUCCESS)
        }
        Command::Fmt { check } => {
            let project = open(cli)?;
            let mut changed = Vec::new();
            let mut fmt_file = |rel: &str, canonical: String| -> Result<()> {
                let path = project.root.join(rel);
                if std::fs::read_to_string(&path)? != canonical {
                    changed.push(rel.to_owned());
                    if !check {
                        std::fs::write(&path, canonical)?;
                    }
                }
                Ok(())
            };
            for s in project.screens.values().chain(project.templates.values()) {
                fmt_file(&s.path, to_canonical_json(&s.doc))?;
            }
            // The library's are not the project's to change.
            let own = |c: &&Loaded<_>| !project.in_library(&c.path);
            for c in project.components.values().filter(own) {
                fmt_file(&c.path, to_canonical_json(&c.doc))?;
            }
            for s in project.sections.values() {
                fmt_file(&s.path, to_canonical_json(&s.doc))?;
            }
            for f in project.strings.files.values() {
                let text = std::fs::read_to_string(project.root.join(&f.path))?;
                fmt_file(&f.path, canonical(&serde_json::from_str(&text)?))?;
            }
            if cli.json {
                print_json(&serde_json::json!({ "changed": changed, "check": check }));
            } else {
                for c in &changed {
                    println!("{} {c}", if *check { "would format" } else { "formatted" });
                }
            }
            Ok(if *check && !changed.is_empty() {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            })
        }
    }
}

/// What an import did to the tokens in the files it replaced, `all` of them or
/// the first few.
fn print_changes(changes: &import::Changes, all: bool) {
    println!("  {}", changes.summary());
    let most = if all { usize::MAX } else { 10 };
    let kinds = [
        ("added", &changes.added),
        ("changed", &changes.changed),
        ("removed", &changes.removed),
    ];
    for (kind, list) in kinds {
        for c in list.iter().take(most) {
            let mode = c.mode.as_ref().map(|m| format!(" in {m}"));
            let value = match (&c.from, &c.to) {
                (Some(from), Some(to)) if from == to => format!("{to}, {}", c.also.join(" and ")),
                (Some(from), Some(to)) => format!("{from} → {to}"),
                (from, to) => from.as_ref().or(to.as_ref()).cloned().unwrap_or_default(),
            };
            let used = match c.used_by.is_empty() {
                true => String::new(),
                false => format!("  (used by {})", c.used_by.join(", ")),
            };
            println!(
                "    {kind:<8} {}{}  {value}{used}",
                c.path,
                mode.unwrap_or_default()
            );
        }
        if list.len() > most {
            println!("    and {} more {kind}", list.len() - most);
        }
    }
    for file in &changes.edited {
        println!("  {file} was changed since it was imported");
    }
    for file in &changes.unknown {
        println!("  {file} doesn't say it was imported, so its tokens may be someone's own");
    }
}
