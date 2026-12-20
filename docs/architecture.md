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
 (format, tokens, layout, validation, accessibility)
   │
   ▼
 project folder on disk: JSON files in git
```

The project folder is the only shared state. There is no server process or
database: the app, the CLI and each MCP server open the folder, and each notices
when the others (or git) change it.

## Crates

| Crate | Depends on | Role |
| --- | --- | --- |
| `screens-core` | — | The format and everything that understands it. No graphics or I/O beyond the project folder. |
| `screens-render` | core | Turns a display list into pixels with Skia. |
| `screens-ffi` | core, render | The JSON command set, edit guard and undo history, exposed as a C library for native shells. |
| `screens-mcp` | ffi | MCP server that maps tools onto the ffi command set. |
| `screens-cli` | core, render, mcp | The `screens` binary. `screens mcp` runs the MCP server. |

### screens-core

`crates/screens-core/src/`:

| Module | What it does |
| --- | --- |
| `model` | The on-disk document types (manifest, screen, node, component). Field order is the order keys are written. |
| `project` | Loads a project folder, saves files in canonical form. |
| `tokens` | W3C DTCG tokens: groups, `$type` inheritance, `{alias}` references. |
| `modes` | Token collections and modes, read from a DTCG resolver file: merges the token layers of one combination of modes, and checks them. |
| `import` | Imports DTCG files (Figma variables, Tokens Studio, Style Dictionary) and CSS custom properties. |
| `breakpoints` | Reads breakpoints from the design system's tokens and cascades a screen's per-breakpoint overrides and layer order onto its base design. |
| `resolve` | Turns a screen into absolute geometry: runs auto layout, resolves tokens and props, expands component instances. Takes a `TextMeasurer` so text is measured with real fonts. |
| `display` | Flattens a resolved screen into a `DisplayList` of draw operations. Every renderer draws from this. |
| `edit` | Edits used by every front end: set a field, move, insert, remove, write a screen, add or remove a breakpoint. Edits write files but do not validate; the caller does. |
| `validate` | Whole-project validation: structure, design-system rules, code links and accessibility. |
| `a11y` | WCAG 2.2 checks and the accessibility tree a screen reader would see. |
| `color` | sRGB colors, hex parsing and contrast math. |
| `diff` | Compares two resolved screens layer by layer, matched by id: added, removed and changed layers with the old and new value of each field, and which ones only moved to make room. Knows nothing about git, so it works for any two versions |
| `git` | Runs the person's own `git`: status, diffs, commits, branches, remotes, and a temporary checkout of the project at a commit. |
| `review` | The project against its last commit: which screens look different and why, each version of a screen, and its layers through `diff`. |
| `diagnostic` | The `Diagnostic` type: stable `code`, severity, file and node. |

The pipeline for showing a screen is always the same:

```
screen JSON ──resolve──► ResolvedScreen ──display_list──► DisplayList ──Renderer──► pixels
                              │
                              ├──► validate / a11y checks
                              └──► inspect output for agents
```

### screens-render

The `Renderer` trait is the seam between the format and graphics.
`SkiaRasterRenderer` draws on the CPU and is used by the CLI, the MCP server and
the tests. With the `metal` feature on macOS, `MetalRenderer` draws the same
display list straight into a Metal texture for the canvas. Another backend can
be added by implementing the trait, without touching the core.

`export` renders a whole project for review and handoff (`screens export`, the
MCP `screens_export` tool): each screen and breakpoint as PNG, an `index.json`,
and optionally accessibility review copies drawn with the core's
`display::a11y_annotations` overlay plus Markdown reading-order notes.

The first build downloads a prebuilt Skia through the `skia-safe` crate.

### screens-ffi

The C interface is four functions, declared in
[`include/screens.h`](../crates/screens-ffi/include/screens.h):

- `screens_open(path, &error)` opens a project and returns a handle.
- `screens_call(handle, request_json)` runs one JSON command and returns a JSON
  reply. Free it with `screens_string_free`.
- `screens_render_metal(...)` draws a screen into a Metal texture.
- `screens_close(handle)` releases it.

Strings are UTF-8 and NUL-terminated. Every request is `{"cmd": "...", ...}`
and every reply is `{"ok": true, ...}` or `{"ok": false, "error": "..."}`. The
commands are in
[`src/commands.rs`](../crates/screens-ffi/src/commands.rs):

| Command | Writes | Purpose |
| --- | --- | --- |
| `project` | | Name, breakpoints, token collections, screens, components, canvas background |
| `screen` | | Everything the canvas needs for one screen: resolved tree, document, overrides, reading order, diagnostics |
| `document`, `component`, `tokens`, `breakpoints` | | Stored documents and token values |
| `validate`, `a11y` | | Diagnostics and reading order |
| `hit` | | The node at a point |
| `board` | | Where each breakpoint's frame sits when all are shown side by side |
| `render`, `export_png` | | A PNG as base64, or written to a path |
| `set`, `move`, `add_node`, `remove_node`, `write_screen` | yes | Edits |
| `set_mode` | yes | Set the `mode` of a token `collection` on a screen, or on a frame or instance (`node`); a null `mode` inherits again |
| `reorder_node` | yes | Move a layer to `index` among its siblings; at a `breakpoint`, stored as its `childOrder`, and a null `index` removes that |
| `templates` | | Templates for new screens |
| `new_screen` | yes | A new screen from a template, at a size |
| `add_breakpoint`, `remove_breakpoint` | yes | Breakpoints on a screen |
| `comments` | | Open (or all) comments across the project |
| `add_comment`, `reply_comment`, `resolve_comment`, `remove_comment` | yes | Review comments and their threads on a screen |
| `create_component` | yes | Turn a layer into a component and an instance, as one undo step over both files |
| `set_canvas_background` | yes | Set or clear (`null`) the project's canvas color for `appearance` `light` or `dark` in `screens.json`; not an undo step |
| `promote_to_token` | yes | Turn a layer's raw color or size (`field`) into a new token (`token`) and point the field at it, as one undo step over the screen and the token file; replies with `file` and `reference` |
| `reorder_screen` | yes | Move a screen to `index` in the screen order in `screens.json`; an undo step |
| `set_strict_tokens` | yes | Turn the `strictTokens` rule `on` or off in `screens.json`; not an undo step |
| `parse_color` | no | A CSS color (`css`) as the sRGB `hex` the canvas draws |
| `undo`, `redo` | yes | Step through this session's edits and the outside changes it picked up; replies with `outside` (whether the step was an outside change) and `files` |
| `reload_if_changed` | | Reload if any project file changed on disk. A change made outside the app (an agent, the CLI, git) becomes one undo step, and earlier steps still undo after it; `outside` lists its `files`, or is null. With `track: true`, as the Mac app sends, the session also keeps what is needed for the commands below |
| `outside_changes` | | What the outside changes a person has not seen yet did, as one `group` (`id`, `steps`, `files`, `undoable`) and the `screens` that look different, with how many layers were changed, added, removed or only moved. Compares for about `budget` milliseconds at a time: call it again until `done` |
| `outside_layers` | | The layers of `group` to point out on `screen`, at a `breakpoint` and in `modes`: each `id`, `title`, `state` and `rect`, a removed layer where it used to be |
| `close_outside` | | The person has seen `group`: the next outside change starts another. Writes nothing |
| `undo_outside` | yes | Undo every step of `group` at once. Refused when `steps` is not how many there are (more came in), or after a later edit in the app |
| `git_status` | | The project folder's git state: `branch`, `upstream`, `remote` (where a first push goes, without an upstream), `ahead`, `behind`, `added` and `removed` lines, and `changes` (each `path`, `oldPath`?, `state`, `kind`, `staged`, `added`, `removed`). `repo` is false outside a repo |
| `git_diff` | | One changed file (`path`) as a unified diff against the last commit |
| `git_screens` | | Screens that look different from the last commit: `commit` and `screens` (each `path`, `oldPath`?, `name`, `state`, how many `layers` differ, and whether the design is `different` at all). `affected` ones have an unchanged file but look different; `causes` lists the changed components, tokens and images they use |
| `git_compare` | | One screen (`path`) against the last commit: its `layouts` (the base design and each breakpoint, and whether it is the same), and, at `breakpoint`, both versions' sizes or errors, the screen's own changed `fields`, and the `layers` that differ with where each one is in `before` and `after` |
| `git_render` | | A PNG (base64) of a screen (`path`) as `version` `before` (the last commit) or `after` (now), at `breakpoint` and `scale` |
| `git_commit` | git | Commit every change in the project folder, and nothing outside it, with `message`; replies with the short `commit` hash |
| `git_discard` | yes | Put `paths` (or, without it, every changed file) back as they are in the last commit; new files are deleted. One undo step, so undo brings the changes back, but not in `outside_changes` |
| `git_branches` | | Local `branches`, and remote ones with no local branch (each `name`, `current`, `remote`, `worktree`?), most recently committed to first |
| `git_switch` | git | Switch to `branch`, keeping uncommitted changes; refused when that would lose some, or when the project is not on that branch. Not an undo step: undo steps on files the switch changed are dropped |
| `git_create_branch` | git | Make `branch` from the current commit and switch to it, with any uncommitted changes |
| `git_fetch`, `git_push` | git | Get the current branch's new commits without changing files, or send its commits (and make the branch on the remote the first time; never forced). These use the network, so they go through `screens_remote_call`, which takes no session and runs on any thread |
| `git_pull` | git | Bring in what `git_fetch` got, keeping uncommitted changes: merges, or rebases where git is set up to. A conflict is taken back, so it either works completely or changes nothing. Not an undo step, like `git_switch` |

Screen commands take an optional `breakpoint`. Edits at a breakpoint are stored
as overrides that apply from that breakpoint up.

Commands that show a screen or tokens (`screen`, `preview`, `a11y`, `hit`,
`board`, `tokens`, `render`, `export_png`, `git_compare`, `git_render`) take
optional `modes`, such as `{"color-mode": "dark"}`, to preview in place of the
screen's own. The Mac app passes the same to `screens_render_metal`. Nothing
about a preview is stored; `set_mode` is the edit.

**The write guard.** Every write runs through `Session::guarded`: it records the
screen's errors, applies the edit, and validates again. If the edit added any
errors, the file is restored and the command fails with the new diagnostics,
unless the request has `force: true`. This is how the design system is
enforced for the canvas and agents alike.

**Undo.** Each session keeps its own undo stack of file snapshots. If the file
has changed outside the session since (an agent, the CLI, git), undo leaves it
alone rather than overwrite that work.

**Outside changes.** `reload_if_changed` sees that files changed, not who
changed them, so everything says "outside the app". Outside changes join one
group (`outside.rs`) until the person has seen them, undoes one, or edits the
project themself; a discard, pull or branch switch made in the app drops the
group and never starts one. The session keeps the project as it was before the
group and compares it, through `core::review`, with how the group left it, so a
layer written five times counts once and one put back doesn't count. Nothing is
compared while no file changes. Each write stays an undo step of its own;
`undo_outside` undoes the group's together, only while they are the last steps,
so it never takes an edit made in the app with it. When the group counts as
seen is the app's choice: ten seconds with its window in front, or when the
note is dismissed.

**Git.** `core::git` runs the person's own `git` (so their identity,
credentials, hooks and signing apply) and limits everything to the project
folder, which can be a subfolder of a bigger repo. Paths in and out are
relative to the project folder.

`core::review` shows how a screen looked at the last commit. It writes that
commit's project files to a temporary folder, through an index of its own, and
opens them as a normal project, so the old screen is drawn with the old tokens,
components and images. The repo's working tree, index and the session's undo
history are never touched, and the folder is kept until the commit changes.
The same comparison runs between two projects in memory for outside changes
(`Review::between`, and `review::glance` for the short version).

Layers are compared after layout, so a change in a component, token or
breakpoint shows up wherever it has an effect. A change that only
shows in a token mode the screen isn't set to, such as a new dark color, is
found by comparing each other mode too, one collection at a time, and listed in
the screen's `modes`. A screen whose own file is
unchanged but that looks different is reported as `affected`, with the changed
files it uses. When either version can't be read, the comparison says so
instead of reporting every layer as added or removed.

### screens-mcp

A JSON-RPC server over stdio. Each MCP tool calls one ffi command, so agents get
the same guard and canonical writes as the app. The server reloads the project
before each call. It speaks both the `initialize` handshake and the stateless
2026-07-28 protocol. See [mcp.md](mcp.md).

### screens-cli

The `screens` command, built with `clap`. It calls the core and the raster
renderer directly, the same session as the app for `set` and `reorder-node` (so
an edit that adds errors is refused), and `screens-mcp` for `screens mcp`. See [cli.md](cli.md).

## The Mac app

`apps/mac` is a Swift package (SwiftUI with AppKit where needed) that links the
Rust library as a static library through a system-library target
(`Sources/CScreens`).

| File | Role |
| --- | --- |
| `Core.swift` | Wraps the C interface: opens the project, sends commands, decodes replies |
| `DocumentModel.swift` | App state: the open screen, selection, breakpoint, tools. Polls `reload_if_changed` every half second to show outside edits |
| `CanvasView.swift` | The canvas: a `CAMetalLayer` drawn by `screens_render_metal`, plus pointer, keyboard and VoiceOver handling |
| `FlowSlot.swift` | Where a layer dragged over an auto layout frame drops, including between the lines of a wrapping one |
| `ContentView.swift` | Window layout, toolbar, and the glass bars over the canvas: breakpoints, tools and zoom |
| `Sidebar.swift` | Screens and layers |
| `Inspector.swift` | Properties and checks for the selection |
| `Modes.swift` | Previewing token modes over the canvas, and setting them in the inspector |
| `Tokens.swift` | Token swatches and labels used by the pickers |
| `Git.swift` | The window toolbar's Changes button (branch, lines added and removed) and popover: switch or create a branch, push and pull, changed files with line counts, screens they affect, commit and discard |
| `Compare.swift` | The comparison opened from the Changes popover: a screen before and after, outlines and a list of the layers that differ, and the JSON diff |
| `OutsideChanges.swift` | What was changed outside the app: the note over the canvas with Undo, outlines on the canvas, marks in the sidebar, and what VoiceOver says |
| `ScreensApp.swift` | App entry point, menus and commands |

The app holds no design logic of its own. If a feature could also be useful to
an agent or the CLI, it goes in Rust and the app calls it.

## Adding something

- **A new field or node type:** `model` (with field order), `resolve`, `display`
  if it draws, `validate` and `a11y` if it can be wrong, the spec, and the JSON
  Schemas.
- **A new edit:** a function in `core::edit`, a command in `screens-ffi` that
  goes through `guarded`, then an MCP tool and the app UI.
- **A new check:** `validate` or `a11y`, with a new stable diagnostic code
  listed in the spec.
- **A new platform shell:** link `screens-ffi` and drive it with JSON commands,
  as the Mac app does. A renderer for that platform's GPU API goes in
  `screens-render` behind a feature.
