<p align="center">
  <img src="docs/design/app-icon-preview.png" width="160" height="160" alt="Screens app icon">
</p>

<h1 align="center">Screens</h1>

<p align="center">A local, canvas-first design tool for people and agents, with an open, git-friendly file format.</p>

<p align="center">
  <a href="https://github.com/mikepaggi/Screens/actions/workflows/ci.yml?query=branch%3Amain"><img src="https://github.com/mikepaggi/Screens/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI build status"></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/dynamic/toml?url=https%3A%2F%2Fraw.githubusercontent.com%2Fmikepaggi%2FScreens%2Fmain%2FCargo.toml&amp;query=%24.workspace.package.version&amp;prefix=v&amp;label=version&amp;color=blue" alt="Current version"></a>
  <a href="docs/building.md"><img src="https://img.shields.io/badge/macOS-26%2B-blue" alt="Mac app needs macOS 26 or newer"></a>
</p>

People design on the canvas; agents work through a CLI and an MCP server; both go through the same Rust core, which enforces the design system
and accessibility rules.

This repository holds format v0.2, the core library, the CLI, the first Mac
canvas and the MCP server.

## Layout

| Path | What |
| --- | --- |
| `spec/format-v0.md` | The file format |
| `spec/schema/` | JSON Schemas for each file kind |
| `crates/screens-core` | Model, DTCG tokens, components, validation, accessibility |
| `crates/screens-render` | Renderer interface and the Skia raster backend |
| `crates/screens-cli` | The `screens` command |
| `crates/screens-ffi` | C interface for native apps: JSON commands plus Metal rendering |
| `crates/screens-mcp` | MCP server for agents (`screens mcp`) |
| `apps/mac` | The Mac app (SwiftUI + AppKit, canvas drawn by Skia on Metal) |
| `examples/starter.screens` | Starter project used by `screens init` and the tests |

## Try it

Needs Rust 1.89 or newer; `rust-toolchain.toml` pins 1.93.1. The first build downloads a
prebuilt Skia.

```sh
cargo build --release
alias screens=./target/release/screens

screens init demo.screens --name Demo
screens -C demo.screens validate          # format, tokens, accessibility
screens -C demo.screens a11y home         # what VoiceOver would read
screens -C demo.screens render home       # writes home.png at 2x
screens -C demo.screens inspect home      # fully resolved JSON for agents
screens -C demo.screens breakpoints       # the design system's breakpoints
screens -C demo.screens render home -b lg # a screen at a breakpoint
screens -C demo.screens render home -m color-mode=dark # in a token mode
screens -C demo.screens export --a11y     # every screen and breakpoint, with
                                          # reading-order review images
screens -C demo.screens tokens import ~/Downloads/figma-variables.tokens.json
screens -C demo.screens tokens import brand.css
screens -C demo.screens fmt --check       # canonical formatting, for CI
screens schema screen                     # JSON Schema
```

Add `--json` to any command for machine-readable output.

## Mac app

Needs macOS 26 or newer and Xcode 26 or newer. The interface uses Liquid Glass,
and follows Reduce Transparency, Increase Contrast and Reduce Motion.

```sh
apps/mac/build.sh run                       # opens the starter project
apps/mac/build.sh run path/to/my.screens
```

- Tools: Select (V), Frame (F), Pen (P), Pencil (Shift-P), Text (T) and Comment (C), as icons in the
  tool bar; point at one for its name and shortcut. Components are in Layer >
  Component Tool. Click or drag on the canvas to place a layer, or press Return
  to place it without a pointer.
  New layers start with tokens from the design system.
- Vectors: the Pen and Pencil share a button in the tool bar, which shows the
  last one used; the arrow beside it switches. With the Pen, click for corners
  and drag for curves; click the first point to close the path, or press Return
  to end it. From the keyboard, arrows move the pen and Space places a point.
  Artwork that goes past the artboard stays visible around it, with a thin
  outline where its color would get lost; exports stop at the edge. The Pencil follows a freehand stroke.
  Double-click a path, or press Return, to edit its points: drag points and
  handles (Option moves one handle alone), double-click a point to switch it
  between smooth and corner, or the outline to add one. Tab moves through
  points and handles and arrows nudge them; Layer > Points has the rest. Edit
  Points (Option-Cmd-E) turns a rectangle or an ellipse into a path. Union,
  subtract, intersect and exclude, in the Layer menu, combine a shape with the
  one below it. File > Import SVG and Export as SVG move artwork in and out.
- Comments (C): click to drop a pin or drag over an area to leave a review note;
  areas show with a dashed outline and open comments as yellow pins. Click a
  pin to open its thread, reply, or resolve it. The
  Comments button in the toolbar (Shift-Cmd-C) shows how many are open, lists
  and resolves them, and copies them as a request for an agent.
- Delete removes the selection; Cmd-Z and Shift-Cmd-Z undo and redo.
- Drag screens in the sidebar, or right-click one for Move Up / Down / to Top /
  to Bottom, to put them in flow order. The order is saved in `screens.json`;
  files are not renamed.
- Turn on Wrap in the inspector to let an auto layout frame's layers flow onto
  new lines when they don't fit, in the base design or from a breakpoint up.
- Right-click (or Control-click) a layer on the canvas or in the layers panel
  for quick actions: cut, copy, paste, duplicate (Cmd-D), delete, group
  (Cmd-G), ungroup (Shift-Cmd-G), add auto layout (Option-Cmd-A), bring
  forward and send backward (Cmd-] and Cmd-[, with Option to the front or
  back), add comment (Shift-Cmd-K) and rename (Cmd-R). The same actions are
  in the Layer menu. Right-click empty canvas to paste or drop a comment
  there. Copied
  layers are JSON on the clipboard, so they paste into an agent chat and an
  agent's JSON pastes back as layers. With VoiceOver, VO-Shift-M opens a
  layer's menu.
- Breakpoints: the bar floating over the top of the canvas switches between a screen's base
  design and the breakpoints from the design system's tokens, and adds or
  removes them. Edits at a breakpoint apply from that width up; Delete there
  hides the layer instead, and reordering layers there (by dragging, or Cmd-]
  and Cmd-[) leaves narrower layouts as they were. Control-Cmd-[ and ] step narrower and wider.
  Show All (Option-Cmd-B) lays the base design and every breakpoint side by
  side; click a frame to edit it.
- Token modes, such as light and dark or comfortable and compact: View on the
  Design tab, with nothing selected, picks the ones every screen of the project
  is shown in, or System to follow your Mac's light or dark appearance. The app
  keeps that choice; no file has it, as people using the product choose their
  own. Modes in the inspector sets the one a frame or instance always uses, and
  saves it. Problems that only show up in one
  mode are listed with its name.
- Click to select, drag to move, scroll or hold Space and drag to pan, pinch or
  Cmd-scroll to zoom.
  Dropping a layer over an auto layout frame puts it into the frame's flow, where
  the line shows; hold Control while dragging to place it freely instead. A
  selected path drags from anywhere in its box.
- Broken outlines on the canvas show the frames the selected layer is inside,
  and lines in the layers panel show how deep each layer is, thicker for those
  frames.
- Keyboard: Tab / Shift-Tab move through layers in reading order, arrows
  nudge by 1pt (Shift: 10pt), Escape deselects, Cmd-0 fits the screen,
  Option-Cmd-I shows or hides the inspector, and Option-Cmd-C opens its
  Checks tab, whose label shows how many errors and warnings there are.
- VoiceOver reads the canvas layers in the screen's reading order with their
  roles and names, then how deep each is and the frame it is in. Increase
  Contrast thickens the selection outline and the lines that show nesting.
- Edits from agents, the CLI or git show up within half a second. The layers
  they changed, added or removed are outlined for a few seconds, and a note
  lists the screens that changed, with Undo for all of it. Ignore or dismiss
  the note to keep the changes. View > Show Outside Changes (Option-Cmd-O)
  brings it back and moves the keyboard to it.

## Agents (MCP)

`screens mcp` serves a project to any MCP client over stdio. With Claude Code:

```sh
cargo install --path crates/screens-cli
claude mcp add screens -- screens mcp -C /path/to/project.screens
```

Agents can read screens, tokens and components, render a screen to see it,
check accessibility, and edit. Edits that would break the design system or
accessibility rules are rolled back with the reasons. See
[docs/mcp.md](docs/mcp.md) for the tool list and other clients.

## Tests

```sh
cargo test
```

## Contributing

Contributions are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md), the
[architecture overview](docs/architecture.md) and the [docs index](docs/README.md).
Everyone taking part follows the [Code of Conduct](CODE_OF_CONDUCT.md).

## License

Licensed under either of [Apache License 2.0](LICENSE-APACHE) or
[MIT](LICENSE-MIT), at your option.
