//! The on-disk document model. Field order here is the order keys are written,
//! so saving a file twice never produces a diff.

use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value as Json};
use std::collections::{BTreeMap, BTreeSet};

pub const FORMAT_VERSION: &str = "screens/0";

/// Returns the token path inside a `{token.path}` reference, if `s` is one.
pub fn token_ref(s: &str) -> Option<&str> {
    let inner = s.strip_prefix('{')?.strip_suffix('}')?;
    (!inner.is_empty() && !inner.contains(['{', '}'])).then_some(inner)
}

/// Collection name to mode name, such as `color-mode` to `dark`.
pub type Modes = BTreeMap<String, String>;

/// Reads modes, where `null` (which a breakpoint uses to clear one) is the
/// same as leaving the collection out.
fn modes_without_null<'de, D: Deserializer<'de>>(d: D) -> Result<Modes, D::Error> {
    let modes = BTreeMap::<String, Option<String>>::deserialize(d)?;
    Ok(modes
        .into_iter()
        .filter_map(|(c, m)| Some((c, m?)))
        .collect())
}

/// A name set to `null` is not there, so that a breakpoint or state can take
/// one away.
fn spans_without_null<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<String, Span>, D::Error> {
    let spans = BTreeMap::<String, Option<Span>>::deserialize(d)?;
    Ok(spans
        .into_iter()
        .filter_map(|(name, span)| Some((name, span?)))
        .collect())
}

/// A color: either a `{token.path}` reference or a literal CSS color, such as
/// `#3a7bd5`, `oklch(0.62 0.19 260)` or `color(display-p3 1 0.2 0.1)`.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
#[serde(transparent)]
pub struct ColorValue(pub String);

/// A number: either a literal or a `{token.path}` reference.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
#[serde(untagged)]
pub enum NumValue {
    Num(f64),
    Ref(String),
}

impl From<f64> for NumValue {
    fn from(v: f64) -> Self {
        NumValue::Num(v)
    }
}

/// `screens.json` at the root of a project folder.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Manifest {
    pub format: String,
    pub name: String,
    /// Token files relative to the project root, or one DTCG resolver file.
    /// Defaults to the `tokens/*.resolver.json` there is, or else every
    /// `tokens/*.tokens.json`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tokens: Vec<String>,
    /// Design systems in other folders to use the tokens, components, images
    /// and fonts of. They are read, never changed. Only one for now.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub libraries: Vec<LibraryRef>,
    /// Folder of the app's source code, relative to this project, used to check
    /// `code.source` paths on components and screens. Usually "..".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code_root: Option<String>,
    /// Token group that holds the design system's breakpoints, as `dimension`
    /// tokens giving each one's minimum width. Default `"breakpoint"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub breakpoints: Option<String>,
    /// Screen ids in the order to show them, e.g. the order of a flow.
    /// Screens not listed follow, by file name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub screens: Vec<String>,
    /// The language the design is written in, as a language tag. Its strings
    /// are in `strings/<tag>.arb`. Default `"en"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_locale: Option<String>,
    /// How the project looks in a design tool, apart from its screens.
    #[serde(default, skip_serializing_if = "Canvas::is_default")]
    pub canvas: Canvas,
    #[serde(default)]
    pub rules: Rules,
}

/// A design system in another folder.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LibraryRef {
    /// Its folder, relative to the project root, with `tokens/`,
    /// `components/` and `assets/` as in a project.
    pub path: String,
}

/// The area around the screens in a design tool. Each person's app settings
/// give the default; a project sets these only to override it for everyone.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Canvas {
    /// Background color behind the screens in light appearance, as any CSS
    /// color, e.g. `"#f5f5f7"`. Also used in dark appearance unless
    /// `backgroundDark` is set. Unset follows each person's app setting.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    /// Background color in dark appearance. Unset uses `background`, or the
    /// app's setting when that is unset too.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_dark: Option<String>,
}

impl Canvas {
    /// The color set for an appearance, falling back from dark to light.
    pub fn background_for(&self, dark: bool) -> Option<&str> {
        if dark {
            self.background_dark
                .as_deref()
                .or(self.background.as_deref())
        } else {
            self.background.as_deref()
        }
    }
}

impl Canvas {
    pub fn is_default(&self) -> bool {
        *self == Canvas::default()
    }
}

/// Design-system and accessibility rules enforced on every validation.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Rules {
    /// Raw colors and sizes (not token references) are errors instead of warnings.
    pub strict_tokens: bool,
    /// WCAG conformance level used for contrast: "AA" or "AAA".
    pub contrast_level: ContrastLevel,
    /// Severity of accessibility failures.
    pub a11y_severity: Severity,
    /// Recommended minimum size of interactive targets, in points (Apple HIG: 44).
    pub min_touch_target: f64,
    /// Smallest text size allowed without a warning, in points.
    pub min_font_size: f64,
    /// States every production screen has to design, or say it does not need,
    /// such as `["loading", "empty", "error"]`. Others get a warning.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub required_states: Vec<String>,
}

impl Default for Rules {
    fn default() -> Self {
        Rules {
            strict_tokens: false,
            contrast_level: ContrastLevel::AA,
            a11y_severity: Severity::Error,
            min_touch_target: 44.0,
            min_font_size: 12.0,
            required_states: Vec::new(),
        }
    }
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContrastLevel {
    AA,
    AAA,
}

#[derive(
    Serialize, Deserialize, JsonSchema, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord,
)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Warning,
    Error,
}

/// Which rules a screen follows, by the folder its file is in.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Area {
    /// `screens/`: the version to use, which follows all the project's rules.
    Production,
    /// `explorations/`: ideas, which may use raw values.
    Exploration,
}

impl Area {
    pub const ALL: [Area; 2] = [Area::Production, Area::Exploration];

    /// The folder its screens are in.
    pub fn dir(self) -> &'static str {
        match self {
            Area::Production => "screens",
            Area::Exploration => "explorations",
        }
    }

    /// The area of a project file, if it is in a folder of screens.
    pub fn of(path: &str) -> Option<Area> {
        let dir = path.split_once('/')?.0;
        Area::ALL.into_iter().find(|a| a.dir() == dir)
    }
}

/// One file in `screens/` or `explorations/`.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Screen {
    pub format: String,
    pub id: String,
    pub name: String,
    /// Only in `explorations/`: the id of the production screen this one
    /// explores, which is the final version of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explores: Option<String>,
    /// With `explores`: a fingerprint of that screen's design when this copy
    /// of it was made, to tell whether it has changed since. Screens writes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explores_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub width: f64,
    pub height: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<ColorValue>,
    /// The token modes the screen uses, by collection, such as
    /// `"color-mode": "dark"`. Collections left out use their default.
    #[serde(
        default,
        skip_serializing_if = "Modes::is_empty",
        deserialize_with = "modes_without_null"
    )]
    pub modes: Modes,
    /// Where this screen lives in the app's code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<ScreenCode>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Node>,
    /// How the screen changes at the design system's breakpoints, keyed by
    /// breakpoint name. The base design above is the narrowest layout; each
    /// breakpoint layers its overrides on top, mobile-first like CSS
    /// `min-width` media queries.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub breakpoints: BTreeMap<String, ScreenBreakpoint>,
    /// What the screen shows when it is not in its normal state, such as
    /// `loading`, `empty` or `error`, by name. The design above is the state
    /// `default`, a name no entry can have. One state is shown at a time, on
    /// top of the breakpoints for the width.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub states: BTreeMap<String, ScreenState>,
    /// What the screen's controls do, in words, for people and agents who
    /// build it. Screens never runs it.
    #[serde(default, skip_serializing_if = "Behavior::is_empty")]
    pub behavior: Behavior,
    /// Review notes pinned to the screen or one of its layers, for people
    /// and agents to act on. They never change how the screen looks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub comments: Vec<Comment>,
}

/// One file in `sections/`: a named group of screens on the canvas, with notes
/// about them. It never changes the rules its screens follow.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Section {
    pub format: String,
    pub id: String,
    pub name: String,
    /// Ids of the screens in it, explorations included. They are shown in the
    /// project's screen order, whatever order they have here.
    #[serde(default)]
    pub screens: BTreeSet<String>,
    /// How many screens to show in a row. Left out, the design tool decides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1))]
    pub columns: Option<u32>,
    /// Notes about the group, for people and agents, by id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub notes: BTreeMap<String, SectionNote>,
}

/// A note in a section.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SectionNote {
    /// Can use Markdown for bold, italics, inline code, links and lists.
    pub text: String,
    /// The screen in the section that it follows, on the canvas and when read
    /// aloud. Left out, it comes before the first one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
}

/// A note on a screen, pinned to a layer (`node`) or a point (`x`, `y`).
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Comment {
    /// Unique within the screen, e.g. `"c1"`.
    pub id: String,
    /// The layer it is about, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    /// Where it is pinned, in screen points, when not on a layer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    /// With `x`, `y`: the size of the area it is about, in screen points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub w: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub h: Option<f64>,
    pub text: String,
    /// Who wrote it: a person's name or an agent's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// When it was written, as an RFC 3339 time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<String>,
    /// Done: kept for history, hidden from the open list.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub resolved: bool,
    /// Answers in the comment's thread, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replies: Vec<Reply>,
}

/// An answer in a comment's thread.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
pub struct Reply {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// RFC 3339.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<String>,
}

/// The override that gives a frame's children another order at a breakpoint: a
/// list of their ids. It is not a node field, as the base order is the order
/// of `children`.
pub const CHILD_ORDER: &str = "childOrder";

/// `overrides[nodeId]` = fields to change on that node at this breakpoint and wider.
pub type NodeOverrides = BTreeMap<String, Map<String, Json>>;

/// One breakpoint of a screen.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScreenBreakpoint {
    /// Frame width to design at. Defaults to the breakpoint's minimum width.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    /// Frame height. Defaults to the base screen's height.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    /// The order of the screen's top-level layers from this breakpoint up, as
    /// their ids. Layers not listed keep their place (see [`CHILD_ORDER`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub child_order: Vec<String>,
    /// Token modes the screen uses from this breakpoint up, by collection.
    /// `null` goes back to the collection's default.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub modes: BTreeMap<String, Option<String>>,
    /// Node fields that change from this breakpoint up. Nested objects such as
    /// `layout`, `style`, `props`, `a11y` and `modes` merge; `null` removes a field.
    /// On a frame, `childOrder` lists its children's ids in the order they
    /// have from this breakpoint up.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub overrides: NodeOverrides,
}

/// One state of a screen: designed (`overrides` or `screen`), only described
/// (`when`), or not needed (`notNeeded`).
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScreenState {
    /// What causes the state, in a sentence. Needed when the name is not one
    /// of the suggested ones.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    /// Instead of everything else: why this screen never has the state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_needed: Option<String>,
    /// Instead of `overrides`: the id of the screen shown in this state, when
    /// it looks completely different.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<String>,
    /// What a screen reader announces when the state appears, without moving
    /// focus. Can refer to strings, such as `{strings.no_rooms}`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub announce: Option<String>,
    /// The layer that gets focus when the state appears. It can be inside an
    /// instance, such as `retry/label`. Left out, focus stays where it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<String>,
    /// Node fields that change in this state, with the rules a breakpoint's
    /// `overrides` have. They win over every breakpoint.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub overrides: NodeOverrides,
}

impl ScreenState {
    /// Whether it has a look, here or on another screen.
    pub fn is_designed(&self) -> bool {
        self.screen.is_some() || !self.overrides.is_empty()
    }
}

/// What a screen does, in words.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Behavior {
    /// About the whole screen, such as what scrolls and what sticks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    /// By layer id, which can be inside an instance, such as `garden/choose`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub layers: BTreeMap<String, LayerBehavior>,
}

impl Behavior {
    pub fn is_empty(&self) -> bool {
        *self == Behavior::default()
    }
}

/// What one layer does. It has one result, with no conditions.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LayerBehavior {
    /// What happens when the control is used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    /// The id of the screen that opens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goes_to: Option<String>,
    /// The state this screen changes to. `default` is its normal design.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shows: Option<String>,
    /// What input is accepted, one rule in each entry.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<String>,
    /// Anything else, such as what animates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScreenCode {
    /// App route, e.g. "/settings/profile", or in a native app the view's type, e.g.
    /// "SettingsView".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    /// Source file relative to `codeRoot`, e.g. "app/settings/profile/page.tsx".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// Links a component to its implementation in one framework, so agents can
/// generate or check code against the design.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodeBinding {
    /// Exported symbol, e.g. "Button".
    pub name: String,
    /// Module to import from, e.g. "@acme/ui" or "AcmeUI".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub import: Option<String>,
    /// Source file relative to `codeRoot`, e.g. "packages/ui/src/button.tsx".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Screens prop name to code prop name, where they differ.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub props: BTreeMap<String, String>,
    /// Screens slot name to the prop or slot that takes its content in code,
    /// where they differ, such as `"content": "children"`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub slots: BTreeMap<String, String>,
    /// The prop that sets a state the app decides on, such as
    /// `"invalid": "isInvalid"`. The platform sets `hover`, `pressed` and
    /// `focus`, so they have none.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub states: BTreeMap<String, String>,
}

/// `variants[prop][value][nodeId]` = fields to override on that node.
pub type Variants = BTreeMap<String, BTreeMap<String, BTreeMap<String, Map<String, Json>>>>;

/// How a component looks in one state, such as `hover` or `disabled`, or in
/// several at once, such as `invalid+focus`.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ComponentState {
    /// What causes the state, in a sentence. Needed when the name is not one
    /// of the suggested ones.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    /// What a screen reader announces when the state appears. Can refer to
    /// props and strings, such as `{props.error}`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub announce: Option<String>,
    /// Node fields that change in this state, whatever the variant. Nested
    /// objects such as `style` merge; `null` removes a field.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub overrides: NodeOverrides,
    /// What a variant needs instead, on top of `overrides`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub variants: Variants,
}

/// One file in `components/`.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Component {
    pub format: String,
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub props: BTreeMap<String, PropDef>,
    /// Places where an instance can put layers of its own, by name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub slots: BTreeMap<String, SlotDef>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub variants: Variants,
    /// How it looks in a state, by name: `hover`, `pressed`, `selected`,
    /// `invalid`, `disabled`, `focus` or another. They apply in that order,
    /// later ones winning, then combinations such as `invalid+focus`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub states: BTreeMap<String, ComponentState>,
    /// Implementations keyed by framework: "react", "swiftui", "vue", "compose", "web".
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub code: BTreeMap<String, CodeBinding>,
    pub root: Node,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PropDef {
    #[serde(rename = "type")]
    pub kind: PropType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Json>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// A place in a component for an instance's own layers, like a named slot on
/// the web or `@ViewBuilder` content in SwiftUI.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SlotDef {
    /// The frame in the component that the layers go in, and whose auto layout
    /// places them. Its own children are shown while the slot is not filled.
    pub node: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Ids of the only components meant to go in it. Empty allows any layer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allow: Vec<String>,
    /// The most layers meant to go in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1))]
    pub max: Option<u32>,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PropType {
    String,
    Number,
    Boolean,
    Enum,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum NodeType {
    Frame,
    Rect,
    Ellipse,
    Text,
    Image,
    Instance,
    Path,
}

/// Which parts of a path that crosses itself, or has several outlines, are
/// inside it (SVG `fill-rule`).
#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum FillRule {
    #[default]
    Nonzero,
    Evenodd,
}

/// How the ends of a path's stroke look (SVG `stroke-linecap`).
#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum StrokeCap {
    #[default]
    Butt,
    Round,
    Square,
}

/// How the corners of a path's stroke look (SVG `stroke-linejoin`).
#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum StrokeJoin {
    #[default]
    Miter,
    Round,
    Bevel,
}

/// A layer. One flat struct for every type keeps files uniform and diffs small;
/// validation checks which fields each type needs.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Node {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: NodeType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// On a layer directly in an instance: the slot of its component that the
    /// layer goes in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<NumValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<NumValue>,
    /// Inside an auto layout frame, take this node out of the flow and place it
    /// at `x`/`y` (CSS `position: absolute`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub absolute: Option<bool>,
    /// A number, a token, `"hug"` (fit content) or `"fill"` (take remaining space
    /// in an auto layout parent).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<NumValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<NumValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<ColorValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<ColorValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke_width: Option<NumValue>,
    /// A line around the layer, outside it. It takes no space, and the frames
    /// around the layer don't cut it off (CSS `outline`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline: Option<Outline>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<NumValue>,
    /// A path's shape as SVG path data. Its bounds are placed at `x`, `y`, and
    /// stretched to `width` and `height` when those are set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub d: Option<String>,
    /// Paths only. Default `nonzero`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill_rule: Option<FillRule>,
    /// Paths only. Default `butt`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke_cap: Option<StrokeCap>,
    /// Paths only. Default `miter`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke_join: Option<StrokeJoin>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f64>,
    /// `false` leaves the node out entirely: not drawn, not laid out, not read
    /// by assistive technology (CSS `display: none`). Usually set per breakpoint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
    /// In right-to-left languages, turn this drawing around, with every path
    /// and image in it: for icons that point along the line, such as a back
    /// arrow. `false` leaves out a layer inside one that is turned around.
    /// Paths, images, frames and instances only. Default: as the layer around
    /// it, and `false` outside any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirror: Option<bool>,
    /// Token modes for this frame or instance and everything in it, by
    /// collection. Collections left out follow the parent.
    #[serde(
        default,
        skip_serializing_if = "Modes::is_empty",
        deserialize_with = "modes_without_null"
    )]
    pub modes: Modes,
    /// Frames clip their children to their bounds unless this is false.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip: Option<bool>,
    /// Auto layout for a frame's children (CSS flexbox, SwiftUI stacks).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<Layout>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<TextStyle>,
    /// Text only: parts of the text that look different or are links, by name.
    /// The text marks each as `<name>words</name>`. Names not listed here are
    /// plain text.
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "spans_without_null"
    )]
    pub spans: BTreeMap<String, Span>,
    /// An image's file, as a path from the project root, or a `{token}` of type
    /// `file`, which can be another file in each mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub src: Option<String>,
    /// Images only: how a file that moves, such as a Lottie animation, plays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playback: Option<Playback>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub props: Option<Map<String, Json>>,
    /// Instances only: the states of the component to show, such as
    /// `["invalid", "focus"]`, in any order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub a11y: Option<A11y>,
    /// The layers in a frame, or the ones an instance puts in the slots of its
    /// component.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Node>,
}

impl Node {
    pub fn new(id: impl Into<String>, kind: NodeType) -> Self {
        Node {
            id: id.into(),
            kind,
            name: None,
            slot: None,
            x: None,
            y: None,
            absolute: None,
            width: None,
            height: None,
            fill: None,
            stroke: None,
            stroke_width: None,
            outline: None,
            radius: None,
            d: None,
            fill_rule: None,
            stroke_cap: None,
            stroke_join: None,
            opacity: None,
            visible: None,
            mirror: None,
            modes: Modes::new(),
            clip: None,
            layout: None,
            text: None,
            style: None,
            spans: BTreeMap::new(),
            src: None,
            playback: None,
            component: None,
            props: None,
            states: Vec::new(),
            a11y: None,
            children: Vec::new(),
        }
    }
}

/// A line drawn around a layer, outside it.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Outline {
    pub color: ColorValue,
    /// Default 2.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<NumValue>,
    /// The space between the layer and the line. Default 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<NumValue>,
}

/// How an image that moves plays.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Playback {
    /// Start again at the end. `false` plays once and stays on the last frame.
    /// Default `true`.
    #[serde(rename = "loop", default, skip_serializing_if = "Option::is_none")]
    pub repeat: Option<bool>,
    /// The time, in seconds, of the frame shown where nothing moves: in
    /// exported images, and for people who turned on Reduce Motion. Default:
    /// halfway through a Lottie animation, as many start empty, and a GIF's
    /// first frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub still: Option<f64>,
}

/// Width/height keyword: size to content.
pub const HUG: &str = "hug";
/// Width/height keyword: take the remaining space in an auto layout parent.
pub const FILL: &str = "fill";

/// Flex layout. Maps to `display: flex` in CSS, `HStack`/`VStack` in SwiftUI
/// and `Row`/`Column` in Compose.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Layout {
    pub direction: Direction,
    /// Children that do not fit flow onto new lines (CSS `flex-wrap: wrap`).
    /// Default `false`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrap: Option<bool>,
    /// Space between children, and between lines when they wrap.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<NumValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padding: Option<Padding>,
    /// Cross-axis alignment (CSS `align-items`). Default `start`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<Align>,
    /// Main-axis distribution (CSS `justify-content`). Default `start`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub justify: Option<Justify>,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Row,
    Column,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
    Stretch,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Justify {
    #[default]
    Start,
    Center,
    End,
    SpaceBetween,
}

/// One value for all sides, or each side separately.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
#[serde(untagged)]
pub enum Padding {
    All(NumValue),
    Sides(Sides),
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Sides {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<NumValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub right: Option<NumValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bottom: Option<NumValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<NumValue>,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TextStyle {
    /// A DTCG typography token; the fields below override parts of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub typography: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<NumValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_weight: Option<NumValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_style: Option<FontStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_height: Option<NumValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<ColorValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<TextAlign>,
    /// A line under the text. Default `false`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub underline: Option<bool>,
}

/// Part of a layer's text, marked in it by name.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Span {
    /// Whether it is a link, which a screen reader announces and the keyboard
    /// reaches. What it opens is in the screen's `behavior`, under the layer's
    /// id and this name, such as `legal/terms`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<SpanStyle>,
}

/// How part of a text differs from the text around it. What is left out is as
/// it is there.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SpanStyle {
    /// A DTCG typography token, for its family, size and weight. The line
    /// height stays the layer's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub typography: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_weight: Option<NumValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_style: Option<FontStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<ColorValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub underline: Option<bool>,
}

/// Whether text is upright or italic. DTCG typography tokens have no part for
/// it, so it is set on the layer.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum FontStyle {
    #[default]
    Normal,
    Italic,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum TextAlign {
    #[default]
    Start,
    Center,
    End,
}

/// Accessibility semantics, mapped later to NSAccessibility, UIA and AT-SPI roles
/// and to ARIA when exporting to web.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct A11y {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
    /// The accessible name. Text nodes use their text when this is absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Extra description read after the name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    /// Decorative: hidden from assistive technology and exempt from checks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hidden: Option<bool>,
    /// Heading level 1 to 6, for role "heading".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<u8>,
    /// Reading/focus order within the screen; lower comes first. Defaults to layer order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<i32>,
}

#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Button,
    Link,
    Heading,
    Image,
    Text,
    TextField,
    Checkbox,
    Switch,
    Radio,
    Slider,
    Tab,
    List,
    ListItem,
    Navigation,
    Header,
    Main,
    Footer,
    Group,
    None,
}

impl Role {
    /// Roles a user can activate or focus, which need a name and a usable target size.
    pub fn is_interactive(self) -> bool {
        matches!(
            self,
            Role::Button
                | Role::Link
                | Role::TextField
                | Role::Checkbox
                | Role::Switch
                | Role::Radio
                | Role::Slider
                | Role::Tab
        )
    }
}
