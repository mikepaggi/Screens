# Architecture

Screens has one rule that shapes everything else: **people, agents and code all
read and write designs through the same Rust core.** The Mac canvas, the
`screens` CLI and the MCP server are thin front ends over it, so an edit is
checked against the design system and accessibility rules the same way no
matter who makes it.

```
 Mac app (Swift)        screens CLI          MCP clients (agents)
   │  C ABI, JSON          │                      │  JSON-RPC over stdio
   ▼                       │                      ▼
 screens-ffi ◄─────────────┼──────────────── screens-mcp
 (JSON command set,        │
  undo, write guard)       │
   │                       │
   ├──────────► screens-render ◄─┘
   │            (Skia: CPU raster, Metal)
   ▼                       ▲
 screens-core ─────────────┘
 (format, layout, validation, accessibility)
   ├──────────► systems-core (tokens, colors and modes)
   │
   ▼
 project folder on disk: JSON files in git
```

The project folder is the only shared state. There is no server process or
database: the app, the CLI and each MCP server open the folder, and each notices
when the others (or git) change it.

## Crates

The two `systems-` crates come from the [Systems repository](https://github.com/mikepaggi/Systems), at the
commit that `Cargo.toml` pins. Change them there first, then update the pin.

| Crate | Depends on | Role |
| --- | --- | --- |
| `systems-core` | — | Token conversion, DTCG tokens, colors, resolver files, mode selection, component contracts and component updates. |
| `systems-mcp-stdio` | serde_json | Both servers use the same JSON-RPC framing, version negotiation and tool discovery. Each owns its tool list and dispatch. |
| `screens-core` | systems-core | The format and everything that understands it. No graphics or I/O beyond the project folder. |
| `screens-render` | core | Turns a display list into pixels with Skia. |
| `screens-ffi` | core, render | The JSON command set, edit guard and undo history, exposed as a C library for native shells. |
| `screens-mcp` | core, ffi, systems-mcp-stdio | MCP server that maps tools onto the ffi command set. |
| `screens-cli` | core, render, mcp | The `screens` binary. `screens mcp` runs the MCP server. |

Outside the crates:

| Path | What |
| --- | --- |
| `spec/format-v0.md` | The file format |
| `spec/schema/` | JSON Schemas for each file kind |
| `apps/mac` | The Mac app (SwiftUI + AppKit, canvas drawn by Skia on Metal) |
| `apps/ipad` | The iPad app, for looking at a project (SwiftUI + UIKit, the same canvas renderer) |
| `apps/ipad-spike` | Tests a project in a folder picked in Files on an iPad ([how](../apps/ipad-spike/README.md)), for the [iPad decision](decisions/ipad.md). Not the app |
| `examples/starter.screens` | Starter project used by `screens init`, guided setup and the tests |
| `examples/multi-brand.screens` | Two brands that share screens and components ([how it works](brands.md)) |
| `design/screens.screens` | The design of our own apps, with the platforms of a view side by side ([how it works](design/README.md#our-own-project)) |

### systems-core

[`systems-core`](https://github.com/mikepaggi/Systems/tree/main/core/src) builds independently of Screens.
Screens keeps its existing import paths, including `model::token_ref`.
Project loading, screen overrides, whole-project validation and undo still live in Screens.
Both readers share resolver parsing, mode selection and file discovery.
The [standalone reader](https://github.com/mikepaggi/Systems/blob/main/core/README.md) reports a broken resolver
as an error. Screens can still open the project with diagnostics and flat
tokens so its owner can fix it.
See the [Systems plan](decisions/design-system-package.md) for the next steps.

| Module | Role |
| --- | --- |
| `components` | Inspect library references, export [component contracts](https://github.com/mikepaggi/Systems/blob/main/components.md) and [compare revisions or check application calls](https://github.com/mikepaggi/Systems/blob/main/compatibility.md). [Preview and apply definitions and images](https://github.com/mikepaggi/Systems/blob/main/updates.md). Screens supplies its own typed root node. |
| `build` | Plan and write [Systems CSS and JSON targets](https://github.com/mikepaggi/Systems/blob/main/build.md) from validated tokens. |
| `import` | Convert CSS custom properties, DTCG and legacy Style Dictionary JSON in memory. Compare dark sources, translate Figma and Tailwind scopes and report skipped values. |
| `tokens` | DTCG groups, type inheritance, aliases, motion values and field scopes. |
| `color` | sRGB colors, hex parsing and contrast math. |
| `colorspace` | Wide-gamut color parsing and conversion. |
| `modes` | Read a library or a DTCG resolver and merge layers for the selected modes. |
| `paths` | Sorted file discovery and relative paths. |
| `edit` | DTCG names, groups, values and usability checks shared with Screens. Standalone libraries use `Plan` for previews, validation and rollback. Screens project writes still use the session guard. |

### screens-core

`crates/screens-core/src/`:

| Module | What it does |
| --- | --- |
| `model` | The on-disk document types (manifest, screen, node, component, section). Field order is the order keys are written. |
| `project` | Loads a project folder, saves files in canonical form. `screens` holds production screens and explorations; `Loaded::area` tells them apart by folder. |
| `library` | The design system in another folder that a project uses: finds it, makes its image paths relative to the project, says which files are the project's own to write (`Project::is_own`), and attaches or detaches one, with a plan to show first. |
| `views` | Which screens are the same view on different platforms, and their checks. |
| `sections` | Sections as they are shown: which one a screen is in, and the order of sections, their screens and notes, from the project's screen order. |
| `all_screens` | Where every screen, section and note sits on a canvas that shows them all, in rows, from the screen order and the sections. |
| `modes` | Apply screen and breakpoint choices to Systems collections. Report project diagnostics across modes. |
| `design_system` | What the design system is made of (its name and token files), and one token's value in each mode, the layers that use it and the tokens that refer to it. |
| `strings` | Strings layers refer to, read from one ARB file per language: references, placeholders, the `en-XA` and `ar-XB` test languages, which languages are right to left, checks between languages, canonical form. |
| `spans` | Links and styles inside a text: reads the marks in it, and checks them. `resolve` gives each part its look. |
| `import` | Use Systems conversion with the project's existing tokens. Handle resolver updates, dark overrides, re-import checks (`import/changes.rs`) and source tracking (`import/source.rs`). Setup pairs theme files by name (`setup/themes.rs`). |
| `capture` | Pages of a running web app as screens. `page.js` reads a page in any browser; `watch.js` tells when a page is done; `build.rs` makes layers of it, `layout.rs` finds the auto layout by laying out and correcting, `align.rs` finds the same layers at several widths, `merge.rs` makes breakpoints of those, `dark.rs` gives tokens the colors of a dark capture, `link.rs` finds tokens, and `pictures.rs` the files. What comes from a page is never trusted. |
| `breakpoints` | Reads breakpoints from the design system's tokens and cascades a screen's per-breakpoint overrides and layer order onto its base design. |
| `resolve` | Turns a screen into absolute geometry: runs auto layout, resolves tokens and props, expands component instances. Takes a `TextMeasurer` so text is measured with real fonts. |
| `slots` | Component slots: puts an instance's layers in its component's frames, which slot a layer placed in an instance goes in, and their checks. |
| `part` | Cuts a screen or document, as JSON, down to one layer or a few levels, for agents reading large screens. |
| `states` | Checks a screen's `states` and `behavior`. `breakpoints::screen_in_state` applies a state, on top of the breakpoints. `edit` functions take an `edit::At`: the base design, a breakpoint or a state. |
| `component_states` | The order a component's states apply in, their checks, and the drawing of each look to check its contrast. `resolve::fill_component` applies them. |
| `usages` | Finds every place that uses a component: screens, other components and templates, directly or through another component, in each breakpoint, state and variant. |
| `display` | Flattens a resolved screen into a `DisplayList` of draw operations. Every renderer draws from this. |
| `path` | Vector shapes as anchors and handles: reads and writes SVG path data, bounds, hit testing, point edits (`PathEdit`) and fitting curves to freehand strokes. Boolean operations go through its `PathOps` trait, which the renderer implements. |
| `motion` | Image files that move: which kinds there are, and reading a Lottie or `.lottie` file. The renderer plays them. |
| `svg` | SVG files: imports one as a frame of path layers (parsed by `usvg`, which never opens what the file links to), and writes a screen or layer from its display list. |
| `edit` | Edits used by every front end: set a field, move, insert, remove, write a screen, add or remove a breakpoint, in `edit/sections` group screens, in `edit/delete` delete screens, components and tokens that nothing uses, in `edit/strings` write string files and turn text into strings, in `edit/spans` mark words of a text as a link or a style, and in `edit/vector` draw, reshape, convert and combine paths. Edits write files but do not validate; the caller does. |
| `measured` | Remembers what text measured while `validate` lays the same text out for every mode, breakpoint, state and language. |
| `validate` | Whole-project validation: structure, sections, design-system rules, code links, accessibility and text that does not fit. |
| `fixed_layout` | The warning for layers placed by hand that fit in rows and columns, on screens linked to code. |
| `a11y` | WCAG 2.2 checks and the accessibility tree a screen reader would see. |
| `diff` | Compares two resolved screens layer by layer, matched by id: added, removed and changed layers with the old and new value of each field, and which ones only moved to make room. Knows nothing about git, so it works for any two versions |
| `merge` | Merges two versions of a project file by layer, token and field (and a section's screens and notes), and lists the clashes a person has to pick a side for. Knows nothing about git. |
| `git` | Runs the person's own `git`: status, diffs, commits, branches, remotes, pulls with conflicts (through `merge`), and a temporary checkout of the project at a commit. `git::local` gives a project outside any repository one of its own, and switches it to a repository it is moved into; `git::synced` spots folders that a service such as iCloud Drive syncs. `git::pulls` runs `gh` for pull requests, and `git::process` starts both and makes sure they end. |
| `review` | The project against its last commit, or one commit against another: which screens look different and why, each version of a screen, and its layers through `diff`. A library that git has no older version of stands in as it is now. |
| `setup` | First-time project setup: finds apps and tokens in a folder, suggests a setup, and creates the project. See [Project setup](#project-setup). |
| `agents` | How to connect each agent harness to a project's MCP server: the command, or the config file and its JSON. `agents::config` plans a change to that file, and writes it once the person approves; only the CLI offers it. |
| `diagnostic` | The `Diagnostic` type: stable `code`, severity, file and node. |

The pipeline for showing a screen is always the same:

```
screen JSON ──resolve──► ResolvedScreen ──display_list──► DisplayList ──Renderer──► pixels
                              │
                              ├──► validate / a11y checks
                              └──► inspect output for agents
```

#### Project setup

`setup` has three steps, for a front end to run in order. The Mac app runs them
through the [`setup_` commands](ffi.md#project-setup), and so does the MCP server.
`screens init --from` calls the core itself; without `--from` it only writes the
starter files (`setup::starter`).

1. `scan(root)` reads a folder and returns `Found`: apps with their platforms,
   token files, and Screens projects already there, each with the file it came
   from. JSON files are chosen by name (`may_have_tokens`) and then by what is in
   them, last and with a limit of their own, so that a large repo stays quick.
2. `suggest(found, folder, choices)` returns a `Setup` to show, with a reason for
   each value and what is in the way in that folder. `Choices` narrows it to some
   apps or platforms, so a front end can make one project for a repo or one for
   each app.
3. `create(setup)` writes the project the person confirmed, with any value
   changed.

`projects_near(root)` finds the project that goes with an app's folder, for the
MCP server, which is often started there.

`plan(found, answers)` does the second step when the answers come all at once, as
options or in a tool call. It checks that they go together. The Mac app, where a
person changes one value at a time, keeps the answers itself.

The front end gives the folder to scan, and nothing outside it is read. The
project's folder is the front end's choice too, or
`suggest_in_default_folder` puts `<name>.screens` at the top of the git
repository around the scanned folder, or in that folder outside one. Detected
platforms are returned but not saved, since the format has no field for them.
`codeRoot` is offered next to the setup rather than in it, and never leads out of
the repository. The Mac app uses it when it found an app, unless the person
turns it off.

A project that exists is never set up again. `plan_platform(project, platform,
only)` compares it with a platform's `Profile` and returns the breakpoints to add
and a larger touch target, with the problems those bring, found by trying them on
a detached copy. `add_platform` makes the changes, through `Session::guarded_paths`
like any edit. Which platforms a project is for isn't saved, so both go by its
breakpoints, touch target and screens. `docs/cli.md` has the rules.

- **Scanning** writes nothing and runs nothing, not even `git`, whose config in
  an untrusted repo can name programs to run. The `ignore` crate reads
  `.gitignore` rules. Hidden, dependency and build folders are skipped, links are
  never followed, and `Limits` bounds depth, entries and bytes. A file that can't
  be read is listed in `skipped`; it never fails the scan.
- **App screens** (`setup/pages.rs`) are found apart from the scan, by
  `app_screens(project)` or `find_app_screens(root)`, with the same walk and
  rules. Where a page is a file, only names are used, and each framework is a row
  in `ROUTERS`. For SwiftUI, `setup/swiftui.rs` reads the source and follows its
  brackets to the views that something opens. A screen counts as in the project
  when one has its file as `code.source`, so nothing else is saved.
- **Creating** builds the project in a temporary folder next to its place,
  validates it, and then moves it in. It refuses if the folder has a manifest or
  any of a project's own folders, and leaves nothing behind when it fails.
- **Starter screens** need the starter tokens, so imported tokens start with a
  blank screen. Their controls are made taller where the platform's touch target
  asks for it. For a wide first platform, the starter's widest layout that fits
  becomes the base design.

### screens-render

The `Renderer` trait is the seam between the format and graphics.
`SkiaRasterRenderer` draws on the CPU and is used by the CLI, the MCP server and
the tests. With the `metal` feature on macOS and iOS, `MetalRenderer` draws the same
display list straight into a Metal texture for the canvas.
On Windows the optional `d3d` feature lets `D3dRenderer` draw into a
Direct3D 12 composition swap chain. The CPU draws immediately. A worker
records the view under the session lock, then releases the lock before
creating the device and warming shaders from the immutable Skia picture.
Rust owns the Skia context and wraps the two back buffers. WinUI redraws
the latest view and attaches the chain to a `SwapChainPanel`
under the same selection outline and accessibility controls as the CPU
bitmap. The canvas uses premultiplied BGRA in sRGB on both Windows paths.
`canvas.rs` has what the canvas adds: `ScreenCache` keeps each screen laid out
and recorded, and compares documents to find which ones an edit changed. A
change to a component, token or string drops them all, as does another mode,
language or set of fonts. `paint` leaves out screens that are out of view. A screen with images
that move is recorded in parts, cut at each of them, so only those are drawn anew for each frame.
Another backend can be added by implementing the trait, without touching the core. The canvas also
shows vector paths past a screen's edges (`DisplayList::beyond_edges`); PNG and
SVG output stops there. `SkiaRasterRenderer`
also implements the core's `PathOps`, so boolean operations use Skia's geometry.

`fonts.rs` loads the font files in the project's `assets/`, which come before
installed ones. Measuring and drawing share them, through
`SkiaRasterRenderer::for_project`, and the renderer tells the core which
families are missing (`TextMeasurer::has_font`) and how text fits its box
(`TextMeasurer::fit`). A session lists the files again
when it checks for outside changes.

`motion.rs` plays images that move, one frame at a time as an image: Lottie through
[ThorVG](https://www.thorvg.org), on the CPU, and GIF through Skia. Skia has a Lottie player
too, but no prebuilt Skia includes it on macOS or Windows. ThorVG is built without its
expressions, which are scripts in the file, and without access to files. The core's
`motion` says which files move, and reads Lottie files. A Lottie file plays at its own
frame rate, and `canvas::paint` says when the next frame of anything in view is due, so
the app draws no more often than that.

`export` renders a whole project for review and handoff (`screens export`, the
MCP `screens_export` tool): each screen and breakpoint as PNG, in chosen
token modes or every mode, in other languages and with larger text
(`resolve_screen_scaled`), an `index.json`, and optionally accessibility review
copies drawn with the core's `display::a11y_annotations` overlay plus Markdown
reading-order notes.

The first build downloads a prebuilt Skia through the `skia-safe` crate.

### screens-ffi

The JSON command set the Mac app and the MCP server use, behind a small C
interface. Every write goes through `Session::guarded`, which validates the
result and puts the file back if the edit added errors. The session also holds
undo and tracks changes made outside the app. The functions, the command table
and how undo, outside changes and git work are in [ffi.md](ffi.md).

### screens-mcp

A JSON-RPC server over stdio. Each MCP tool calls one ffi command, so agents get
the same guard and canonical writes as the app. The server reloads the project
before each call. It speaks both the `initialize` handshake and the stateless
2026-07-28 protocol. See [mcp.md](mcp.md).

### screens-cli

The `screens` command, built with `clap`. It calls the core and the raster
renderer directly, the same session as the app for edits such as `set`, `combine` and `svg import` (so
an edit that adds errors is refused), and `screens-mcp` for `screens mcp`. See [cli.md](cli.md).

## The Mac app

`apps/mac` is a Swift package (SwiftUI with AppKit where needed) that links the
Rust library as a static library through a system-library target
(`Sources/CScreens`).

`Sources/Screens/Shared` is the code the [iPad app](#the-ipad-app) uses
too. It is a folder rather than a module: each app compiles it into its own
target, so nothing in it has to be `public`. The rules for it:

- State, replies from the core, edits, and words for people and VoiceOver go in
  `Shared`, which can't use AppKit, UIKit or SwiftUI, or anything outside the folder
  except `Host`. For something only the system can do, add it to `HostApp`, which each
  app provides as an enum named `Host`.
- SwiftUI views that suit both apps go in `Shared/Views`, which can't use AppKit or
  UIKit either. Look here, and for a Mac view that could move here, before writing one
  for the iPad app. Where the systems differ, such as in what Escape does, use
  `#if os(macOS)` for those lines only. What such a view asks about text size, such as
  `Font.ui` and `Font.control()`, each app has in its own `TextSize.swift`.
- The canvas, menus, panels, colors, and views that only one app needs stay outside.
- `apps/mac/check-shared.sh` builds the folder alone for iPad, which fails when
  one of these is broken. Run it when you change the folder.

| File | Role |
| --- | --- |
| `Shared/Core.swift` | Wraps the C interface: opens the project, sends commands, decodes replies |
| `Shared/DocumentModel.swift` | App state: the open screen, selection, breakpoint, state, tools. Opens projects in the background. Polls `reload_if_changed` every half second to show outside edits, and has changed files read in the background |
| `Shared/LayerDragModel.swift` | Dragging layers, in both apps: where one would land, moving and resizing as one undo step, moving and resizing by steps, and the line that shows where it drops |
| `Shared/SpacingOverlay.swift`, `Shared/SpacingHandlesModel.swift`, `Shared/Views/SpacingMenu.swift` | Changing the selected auto layout frame's gap and padding on the canvas, in both apps: where the handles are for a pointer or a finger, how they look, drags that snap to tokens (and rest between them when raw values are allowed), and the Layer menu's Spacing items |
| `Shared/CanvasTypingModel.swift` | Typing in a text on the canvas, in both apps: which words it edits, in which language, where the editor goes, its font, and what VoiceOver says. Each app has its own `CanvasTextEditor.swift`, around the system's text view |
| `Shared/FlowSlot.swift` | Where a layer dragged over an auto layout frame drops, including between the lines of a wrapping one |
| `Shared/GitReader.swift` | Compares the project with its history in the background, in a session of its own |
| `Shared/GitChecks.swift` | Reads the git state in the background, one check at a time, and drops answers that are out of date |
| `Shared/HostApp.swift` | What the shared code needs from the app it is in, such as the alert sound, the clipboard and VoiceOver announcements |
| `Shared/CanvasWords.swift` | What VoiceOver reads on the canvas, in both apps: each layer, screen, section and note, in reading order |
| `Shared/…Model.swift` | The part of a file below, such as `States.swift`, that has no interface: replies from the core, edits, and the words VoiceOver says |
| `Shared/LayerRows.swift` | The rows of the layers list, in both apps |
| `Shared/LayerFields.swift` | The fields of a layer that the inspectors of both apps change: their names, when a layer has them, what there is to choose and what is saved. Add a field here, and each app draws it |
| `Shared/SelectionOutline.swift` | The selected layer's outline on the canvas, in both apps, and making the accent color dark enough for marks on a design |
| `Shared/NestingOutlines.swift` | Broken outlines on the canvas around the frames the selection is in, in both apps |
| `Shared/TextBoxOutlines.swift` | Outlining every text's box on the canvas, and marking text that doesn't fit, in both apps |
| `Shared/MotionPlayer.swift` | Playing images that move, in both apps: the canvas's clock, which Reduce Motion stops |
| `Shared/OutsideOutlines.swift` | Outlines on the canvas for what was changed outside the app, in both apps |
| `Shared/AppSettings.swift`, `Shared/LayerSymbols.swift`, `Shared/Text.swift` | What is kept in Settings, the symbol for each kind of layer, and small helpers for wording |
| `Shared/Views/CommitField.swift` | The inspector's text field, in both apps: saves on Return and when it loses the keyboard, and shows what is typed on the canvas |
| `Shared/Views/TextRow.swift` | In both apps: the field for a text that can be a string, in the language shown, with what needs knowing about its translation |
| `Shared/Views/ModesSection.swift`, `Shared/Views/SizedPicker.swift` | In both apps: the modes a frame or component always uses, and a menu whose value follows the text size |
| `Shared/Views/CommentViews.swift`, `Shared/Views/TokenLabel.swift` | In both apps: the comments button, a comment in the list, what a thread says and its Resolve button, and a token in a list with its color or easing |
| `Shared/Views/LanguagePicker.swift`, `Shared/Views/FontPicker.swift` | In both apps: the menus for the language that screens are shown in, and for a font or its weight. Also `FontPickers`, a text's font, weight and italic, or a part's |
| `Shared/Views/SpanViews.swift` | In both apps: links and styles inside a text, in the inspector. Styling the words selected on the canvas is in each app's text editor |
| `Shared/Views/RefusalLabel.swift`, `Shared/Views/ListDivider.swift` | In both apps: why a change was refused, and the line to drag between the screens and the layers |
| `Shared/Views/LibraryRows.swift`, `Shared/Views/LibraryPage.swift` | In both apps: the rows of the sidebar's library, and the header, rows and way back that the pages below have in common |
| `Shared/Views/ComponentView.swift`, `Shared/Views/ComponentSection.swift` | In both apps: what the canvas shows for a component picked in the library, a list of the places that use it and a picture of the one picked, and the component in the inspector |
| `Shared/Views/DesignSystemView.swift` | In both apps: what the canvas shows for the design system or a token picked in the library, and their inspector sections |
| `Shared/Views/CanvasControls.swift`, `Shared/Views/LayerShortcut.swift` | In both apps: the buttons over the canvas for zooming and for pausing images that move, and the keys of layer actions in menus |
| `Shared/Views/ToolBar.swift` | In both apps: the bar of tools over the canvas, and their menu items |
| `Shared/Views/ChecksViews.swift`, `Shared/Views/ViewChoices.swift`, `Shared/Views/EditPlace.swift` | In both apps: what the checks found, the states, breakpoints and modes that the canvas can show, and where changes go in a state or at a breakpoint |
| `Shared/Views/SidebarRows.swift` | In both apps: how the rows of the sidebar look and read: screens, sections, notes and layers, with the mark for what was changed outside the app. Also `spokenRow`, how any list row reads |
| `Shared/Views/NewNameField.swift`, `Shared/Views/OutsideNoteWords.swift` | In both apps: naming a new token or string, and what the note about outside changes says |
| `Shared/Views/RawValueEditor.swift`, `Shared/Views/ViewCommands.swift` | In both apps: typing or picking a raw value in the token picker, and what their View menus have in common |
| `Shared/Views/FormSheet.swift` | In both apps: a sheet with a few fields and a button that saves, with each app's way of naming the sheet and its fields |
| `Shared/Views/CreateComponentSheet.swift` | In both apps: the sheet that names a component made from a layer |
| `Shared/Views/NewScreenSheet.swift`, `Shared/Views/Sections.swift` | In both apps: the New Screen sheet, and sections and their notes: moving screens in, out and around, the Screen menu, and the sheet that names a section or writes a note |
| `Shared/Views/StateViews.swift`, `Shared/Views/BreakpointEditItems.swift` | In both apps: the menus that make, change and remove a screen's states and breakpoints, the sheet that names a state, and its inspector section |
| `Shared/Views/BehaviorViews.swift` | In both apps: the inspector's sections for what a layer does when it is used, and for notes on the whole screen |
| `MacHost.swift` | The Mac app's answer to `HostApp`, and its panels for choosing files and folders |
| `NewProject.swift` | The welcome screen, and the New Project sheet: what the core found in a folder, the setup it suggests, and what the person changed |
| `AddPlatform.swift` | The Add Platform sheet: what another platform would change in the project, and which of it to leave out |
| `AttachLibrary.swift` | Attaching, replacing or detaching the design system in another folder: the sheet with what would change, and its part of the design system's page |
| `ConnectAgent.swift` | The Connect an Agent sheet: how to connect an agent to the open project, from the core's `agents`, with Copy buttons |
| `ImportScreens.swift` | The Import Screens from App sheet: the app's screens from the core's `app_screens`, and Copy for Agent with its `import_request` |
| `CapturePages.swift` | The running web app in that sheet: opens it, runs the core's `capture_script` in it, gets the pictures the page may not read, and gives it all to `import_capture` |
| `CanvasView.swift` | The canvas: a `CAMetalLayer` drawn by `screens_render_metal`, plus pointer, keyboard and VoiceOver handling |
| `SpacingHandles.swift` | The spacing handles' pointers, and their sliders for VoiceOver. The rest is in `Shared/SpacingOverlay.swift` |
| `PathEditing.swift` | Vector paths in the app: which path and points are being edited, the pen's draft, combining shapes, SVG files, and the Layer menu's Points items |
| `PathCanvas.swift` | The pen and pencil on the canvas, dragging points and handles, their keys, overlay and VoiceOver elements |
| `NestingCues.swift` | Indent guides in the layers panel, which show how deep the selection is nested |
| `Slots.swift` | Component slots: a row in the layers panel and an outline on the canvas for each, which slot a layer is in, and what the inspector says about one |
| `Announcements.swift` | The one place that has VoiceOver say something that isn't on the screen; the UI tests listen there |
| `States.swift` | The menu of states beside the breakpoints. The rest about states is in `Shared/Views/StateViews.swift` |
| `Platforms.swift` | One view on several platforms: the bar that switches between them, the strip of small ones, and their items in the View menu. `Shared/PlatformsModel.swift` also decides which screens share a sidebar row |
| `Looks.swift` | How a component looks in each of its states, edited in the inspector on its page |
| `AllScreens.swift` | Every screen and section note on the canvas: names and outlines, picking and opening one, its keys and VoiceOver elements |
| `SectionCanvas.swift` | Dragging screens, sections and notes on that canvas, and the handle on a section's edge for its screens per row |
| `NoteText.swift` | A section note's Markdown, as styled text and as words for VoiceOver, and the card it is drawn on |
| `ContentView.swift` | Window layout, toolbar, and the glass bars over the canvas: states and breakpoints. Zoom is in `Shared/Views/CanvasControls.swift`, and the tools in `Shared/Views/ToolBar.swift` |
| `Sidebar.swift` | Screens, sections, explorations and layers, and the library of components and tokens, whose rows are in `Shared/Views/LibraryRows.swift` |
| `Explorations.swift` | Explore a Copy, which screen is the final one, and the sheet that promotes an exploration to production |
| `TextSize.swift` | The text size from Settings, as fonts (`Font.ui`), lengths and control sizes, and versions of buttons, pop-up menus, form rows, list sections and empty states that follow it |
| `Inspector.swift` | Properties and checks for the selection. Most of a layer's fields are in `Shared/LayerFields.swift` |
| `Languages.swift` | Showing the canvas in another language: the Design tab's and View menu's Language |
| `StringEditing.swift` | The button beside a text for the string behind it, and making strings from plain text. The field is in `Shared/Views/TextRow.swift` |
| `Motion.swift` | Playback in the inspector, for an image that moves. Pause Motion is in `Shared/Views/CanvasControls.swift` |
| `Modes.swift` | Previewing token modes, on the Design tab |
| `Tokens.swift` | The token picker and its search field. Rows and swatches are in `Shared/Views/TokenLabel.swift` |
| `Repository.swift` | Which repository the project uses: starting a local history, the row in the Changes popover, and the sheet that asks when the project was moved into another repository |
| `Git.swift` | The window toolbar's Changes button (branch, lines added and removed) and popover: switch or create a branch, push and pull, changed files with line counts, screens they affect, commit and discard |
| `Compare.swift` | The comparison opened from the Changes popover: a screen before and after, outlines and a list of the layers that differ, and the JSON diff |
| `Conflicts.swift` | The sheet a conflicting pull opens: both versions side by side, and a choice for each layer, token or setting both sides changed |
| `PullRequests.swift` | The pull requests sheet: open one from the current branch, see what one changes with the comparison from `Compare.swift`, and review or merge it |
| `OutsideChanges.swift` | What was changed outside the app: the note over the canvas with Undo, outlines on the canvas, marks in the sidebar, and what VoiceOver says |
| `ScreensApp.swift` | App entry point, menus and commands |
| `UITests/` | The app testing its own keyboard use and accessibility. Does nothing except in the copy `test-ui.sh` makes ([how it works](building.md#testing-the-mac-app)) |

The app holds no design logic of its own. If a feature could also be useful to
an agent or the CLI, it goes in Rust and the app calls it.

## The iPad app

`apps/ipad` is an Xcode project that compiles `apps/mac/Sources/Screens/Shared`
and its own `Sources`, and links the Rust library built for iPad. It shows a
project, handles its comments, changes what its inspector has fields for, edits text on the canvas, adds,
moves, resizes, copies, groups, orders and deletes layers, and creates and arranges screens, sections, notes,
states and breakpoints. It edits what layers do when used. It has no git. [The decision](decisions/ipad.md) says
why, and what comes next. [What each app supports](platform-support.md) compares it with
the Mac app.

- Reading a project goes through `ProjectFolder.swift` and `Host.read`, and every save
  the app offers through `Host.write`, mostly by `Core.save`, so that there is one place to change if Files on an
  iPad behaves differently from the simulator. Both coordinate with other apps that
  use the files.
- The View button chooses the breakpoint (or all of them side by side), state,
  modes and language to show, and several can be combined. As on the Mac, these
  are ways of looking: none is saved in the project. The modes and language are
  kept by the app for each project. The panel's Edit menus do change the screen's
  breakpoints and states. A sheet waits until the panel is closed, as iPadOS shows
  only one of them.
- The inspector shows what a layer has, what VoiceOver gets, and the checks. A row that
  can be changed has a `LayerProperty.Edit`. The rest are to read. A problem leads to its
  layer, at the breakpoint and in the state it is about. The inspector and the comments
  take turns beside the canvas.
- Tokens are chosen on a page over the inspector's list, not in a popover as on the Mac.
  With the keyboard on screen, iPadOS resizes a popover without end, and closes it when the
  row it is from scrolls off.
- A tap in a list doesn't take the keyboard from a field, so what was typed can be saved
  after another screen, breakpoint or state is shown. A field keeps the `EditPlace` it was
  started in, and saves there.
- What is picked in the sidebar's Library is shown in place of the canvas, which is hidden and
  gets no keys meanwhile, and in the inspector. A tap on a token's use opens it. A tap on a
  component's use shows its picture, as a click does on the Mac, with Open beside it.
- Undo and Redo are over the canvas, or in the inspector while it is open, as that can cover
  the canvas. They are in the Edit menu too. While text is being typed, the
  keys belong to it. The note about outside changes has its own Undo, then Redo.
- What can be done to a layer is the list in `Shared/LayerAction.swift`, with the Mac app's
  names and keys. Each app's menus are built from it. iPadOS asks the person before the app
  reads what another app copied, so nothing reads the clipboard until they choose Paste.
- One finger moves around the canvas, except on the selected layer and its handles, which it
  drags. So a layer is tapped first. One that covers the whole screen or view doesn't move, or
  there would be nowhere to move the canvas from. A trackpad or mouse has other ways to move
  around, so its pointer drags any layer at once, as on the Mac. Two fingers always move the
  canvas. A second finger, or Escape, cancels a drag, and nothing is saved.
- A frame's handles for its padding and gaps never take the place of those for its size: each
  moves along its edge to stay clear of them, or isn't there when it can't. None are in a
  frame so small that a finger would have nowhere to take it to move it. The Spacing menu, its keys and the sliders
  for VoiceOver work at any size.
- Typing in a text starts with a double tap, Return or Edit Text in its menu. Return, Escape,
  Done and a tap elsewhere save it, as on the Mac. The text view is inside the canvas, so the
  canvas gives up its own keys meanwhile, or they would take letters such as T. One finger
  in the text is for its cursor, and anywhere else moves the canvas.
- While typing, the canvas doesn't fit the design in view again as it grows, and only moves to
  keep the text above the keyboard. The design goes back to where it was after.
- UIKit asks for the menu of a held layer as soon as a finger rests, which can also be the
  start of a slow drag. So nothing is selected until the menu opens.
- Comments and edits are saved in their screen's file. The core takes in what changed on disk
  before it writes, so they keep an edit made to that screen on the computer.
  Two copies of the file that both changed, such as on two git branches, still have
  to be merged.
- iPadOS gives permission for the folder that was picked and what is in it. A
  project whose design system is in a folder beside it needs the folder around
  both to be picked. The app then offers the projects in that folder.

| File | Role |
| --- | --- |
| `ScreensApp.swift` | The app and its menu commands, with the Mac app's keys |
| `ContentView.swift` | The window: opening, and the More menu that large text and narrow windows get |
| `LibraryList.swift` | The sidebar's library of components and tokens. Its rows, and the pages they open, are in `Shared/Views` |
| `ScreenList.swift` | The sidebar, laid out like the Mac's with Layers and Library tabs and a divider to drag, and its list of screens, sections with their notes, and explorations |
| `LayerMenus.swift` | What can be done to a layer: its menu on the canvas and in the list, the Layer button, the Layer menu and VoiceOver's actions |
| `LayerList.swift` | The sidebar's list of the open screen's layers. Which rows it has is in `Shared/LayerRows.swift`, and how they look in `Shared/Views/SidebarRows.swift` |
| `InspectorView.swift` | The inspector: properties, accessibility and checks |
| `LayerProperties.swift` | What the inspector says about a layer or screen, in words, and in which groups. The fields that can be changed are in `Shared/LayerFields.swift` |
| `EditFields.swift` | The inspector's rows. The text fields are in `Shared/Views/CommitField.swift` and `Shared/Views/TextRow.swift`, and why a change was refused in `Shared/Views/RefusalLabel.swift` |
| `FieldOrder.swift` | Tab and Shift-Tab between text fields that wrap, where iPadOS types a tab |
| `TextSize.swift` | What the views in `Shared/Views` ask about text size, and the color for components. Dynamic Type does the rest |
| `TokenPicker.swift` | The page of the inspector that a token or raw value is chosen on. Which tokens it lists is in `Shared/TokensModel.swift`, and the choice of fonts in `Shared/FontsModel.swift` |
| `UndoCommands.swift` | Undo and Redo, over the canvas and in the Edit and More menus |
| `ProjectFolder.swift` | The folder picked in Files, permission for it, and opening it again at the next launch |
| `CanvasUIView.swift` | The canvas: drawing with `screens_render_metal`, comment pins and areas, touch, trackpad, keyboard and VoiceOver elements |
| `CanvasEditing.swift` | Adding, moving, resizing and spacing layers on the canvas: what a finger or pointer takes hold of, the handles, and the labels that say what a drag does and where it is saved. What a drag changes is in `Shared/LayerDragModel.swift` |
| `CanvasTyping.swift`, `CanvasTextEditor.swift` | Typing in a text on the canvas: starting and ending it, keeping it above the keyboard, and the bar with styles, New Line and Done. What it edits is in `Shared/CanvasTypingModel.swift` |
| `Comments.swift` | The comments panel, writing a comment, and the name put on comments. What it shares with the Mac app is in `Shared/CommentsModel.swift` and `Shared/Views/CommentViews.swift` |
| `OutsideNote.swift` | The note about outside changes, with Undo, and Redo after it. The outlines on the canvas are from `Shared/OutsideOutlines.swift` |
| `Export.swift` | The Export menu: writes a PNG or SVG to a temporary file, and gives it to the share sheet |
| `ViewPanel.swift` | The View button and its panel, and the line under the title that says what is shown |
| `BoardNames.swift` | Names over the layouts when every breakpoint is shown |
| `AllScreensOverlay.swift` | Names, outlines and notes over All Screens |
| `IPadHost.swift` | The iPad app's answer to `HostApp` |
| `TestProject.swift` | Opens the project a UI test made. Only in the simulator |

## Adding something

- **A new field or node type:** `model` (with field order), `resolve`, `display`
  if it draws, `validate` and `a11y` if it can be wrong, the spec, and the JSON
  Schemas.
- **A new project folder:** `DESIGN_DIRS` in `project`, which setup and undo of
  outside changes use, loading in `Project::open`, and the spec's folder layout.
  Check `review` and `git` too, which name the folders they treat differently.
- **A new edit:** a function in `core::edit`, a command in `screens-ffi` that
  goes through `guarded`, then an MCP tool and the app UI.
- **A new check:** `validate` or `a11y`, with a new stable diagnostic code
  listed in the spec.
- **A new platform in project setup:** a `Platform` variant with its `Profile`
  in `setup.rs` (screen size, touch target, breakpoints), and an entry in `APPS`
  in `setup/detect.rs` that recognizes one of its files. If its projects can be
  part of another app, `whole_apps` there counts them as one. The CLI, the MCP
  server and the Mac app's `Platform` each list the names.
- **A new platform shell:** link `screens-ffi` and drive it with JSON commands,
  as the Mac app does. A renderer for that platform's GPU API goes in
  `screens-render` behind a feature.
