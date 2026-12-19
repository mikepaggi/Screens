# `screens` CLI reference

The `screens` command works on a project folder (the one holding
`screens.json`). It is the same core the Mac app and the MCP server use, so the
CLI's checks match what the canvas and agents see.

Install it from a checkout with `cargo install --path crates/screens-cli`, or
run it in place with `cargo run -p screens-cli -- <command>`.

## Global options

| Option | Meaning |
| --- | --- |
| `-C, --project <dir>` | Project folder. Default: the current folder. |
| `--json` | Print machine-readable JSON instead of text. Errors print as `{"error": "..."}`. |
| `-h, --help` | Help for any command. |
| `-V, --version` | Version. |

## Exit codes

| Code | Meaning |
| --- | --- |
| `0` | Success |
| `1` | The command ran and found errors (`validate`, `a11y`), or `fmt --check` found files to format |
| `2` | The command could not run: no project, unknown screen, unreadable file... |

Warnings never change the exit code.

## Commands

### `init <dir> [--name <name>]`

Creates a project with starter tokens, three components (button, navigation bar, list row) and three screens (home, settings, what's new), all built with auto layout.
The name defaults to the folder name without `.screens`.

```sh
screens init demo.screens --name Demo
```

### `validate`

Checks every file against the format, the design system and accessibility
rules, and prints each diagnostic with its stable code. Exits `1` on any error.
Use it in CI.

JSON: `{"ok", "errors", "warnings", "diagnostics": [...]}`.

### `a11y <screen> [-b <breakpoint>]`

Prints what a screen reader announces on the screen, in order, with each
element's role and name, then the screen's accessibility problems. Exits `1` on
any error.

JSON: `{"readingOrder": [...], "diagnostics": [...]}`.

### `render <screen> [-b <breakpoint>] [-o <file>] [--scale <n>]`

Renders the screen to PNG with the CPU renderer. The default file is
`<screen>.png`, or `<screen>@<breakpoint>.png` at a breakpoint. `--scale`
defaults to `2`.

JSON: `{"written": "<file>", "diagnostics": [...]}`.

### `inspect <screen> [-b <breakpoint>]`

Prints the screen fully resolved: absolute positions and sizes after auto
layout, token values and expanded component instances. Always JSON:
`{"screen": {...}, "diagnostics": [...]}`. Useful for agents and for generating
code.

### `breakpoints`

Lists the design system's breakpoints (from `breakpoint.*` dimension tokens, or
the group named in the manifest's `breakpoints` field), where each starts, and
the screens that use it. When the design system has none, the defaults are
listed and marked as such.

JSON: `{"breakpoints": [{"name", "token", "minWidth", "description",
"default", "screens"}], "diagnostics": [...]}`.

### `list`

Lists screens and components, with each component's code bindings.

JSON: `{"name", "screens": [...], "components": [...]}`.

### `tokens list`

Lists every token with its type and resolved value.

JSON: an array of `{"path", "type", "value", "description"}`.

### `tokens import <file>`

Imports a design system's tokens into `tokens/<name>.tokens.json`:

- DTCG `.tokens.json` files, as exported from Figma variables, Tokens Studio
  or Style Dictionary, are copied in canonical form.
- `.css` files with custom properties are
  converted to DTCG: `--color-brand-primary: #0055ff;` becomes the token
  `color.brand.primary`. Properties that can't be converted are listed as
  skipped.

JSON: `{"written", "tokens", "skipped"}`.

### `schema <manifest|screen|component>`

Prints the JSON Schema for a file kind. The committed copies in
[`spec/schema/`](../spec/schema/) are generated with this.

### `fmt [--check]`

Rewrites every screen and component file in canonical form: fixed key order,
defaults left out, stable indentation. With `--check`, lists the files that
would change and exits `1` without writing.

JSON: `{"changed": [...], "check": true|false}`.

### `mcp`

Serves the project to agents over the Model Context Protocol on stdio. See
[mcp.md](mcp.md).

```sh
claude mcp add screens -- screens mcp -C /path/to/project.screens
```
