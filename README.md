# Screens

A local, canvas-first design tool built around an open, git-friendly file
format. People design on the canvas; agents work through a CLI and an MCP
server; both go through the same Rust core, which enforces the design system
and accessibility rules.

This repository holds format v0.1, the core library, the CLI and the first
Mac canvas. The MCP server comes next.

## Layout

| Path | What |
| --- | --- |
| `spec/format-v0.md` | The file format |
| `spec/schema/` | JSON Schemas for each file kind |
| `crates/screens-core` | Model, DTCG tokens, components, validation, accessibility |
| `crates/screens-render` | Renderer interface and the Skia raster backend |
| `crates/screens-cli` | The `screens` command |
| `crates/screens-ffi` | C interface for native apps: JSON commands plus Metal rendering |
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
screens -C demo.screens tokens import ~/Downloads/figma-variables.tokens.json
screens -C demo.screens tokens import brand.css
screens -C demo.screens fmt --check       # canonical formatting, for CI
screens schema screen                     # JSON Schema
```

Add `--json` to any command for machine-readable output.

## Mac app

Needs macOS 14+ and Xcode (or the Command Line Tools with Swift 5.9+).

```sh
apps/mac/build.sh run                       # opens the starter project
apps/mac/build.sh run path/to/my.screens
```

- Click to select, drag to move, scroll to pan, pinch or Cmd-scroll to zoom.
- Keyboard: Tab / Shift-Tab move through layers in reading order, arrows
  nudge by 1pt (Shift: 10pt), Escape deselects, Cmd-0 fits the screen.
- VoiceOver reads the canvas layers in the screen's reading order with their
  roles and names. Increase Contrast thickens the selection outline.
- Edits from agents, the CLI or git show up within half a second.

## Tests

```sh
cargo test
```

## License

Licensed under either of [Apache License 2.0](LICENSE-APACHE) or
[MIT](LICENSE-MIT), at your option.
