# Systems

Manage shared design tokens and components from the terminal or an MCP client.
The executable builds from the crates in this directory. It needs Rust and Cargo, with no Screens
app or renderer.

[Inspect components and export a versioned contract](components.md) with
`systems components inspect` and `systems components contract`. These
read-only commands also work in libraries with no tokens.

Use [contract comparisons and application checks](compatibility.md) to
review proposed updates. Try `systems components diff BASELINE CANDIDATE`
and `systems components check USAGE.json --contract CANDIDATE`.

[Add and replace components and images](updates.md) with
`systems components apply`, starting with a `--check` preview. A
[walkthrough with two Screens projects](../examples/shared-library/README.md)
shows how to review an update and check who it affects.

[Generate consumer types](declarations.md) and verify committed declarations in CI.

## Try it

From the repository root, install the executable or run it through Cargo.

```sh
cargo install --path systems/cli
# Or, without installing
cargo run -p systems-cli -- --help
```

Explore the [sample library](examples/acme/tokens) without writing files.
The `color.link` alias follows `color.brand` from `#2457ff` in light mode
to `#ffffff` in dark mode. The gutter stays at 16 pixels.

```sh
systems -C systems/examples/acme validate
systems -C systems/examples/acme tokens list
systems -C systems/examples/acme tokens list -m theme=dark
```

To start your own library, create a new folder with the CLI.

```sh
systems init acme
cd acme
systems tokens create 'color.brand=#2457ff'
systems tokens create 'color.link={color.brand}'
systems tokens set 'color.brand=#123456' --check
systems tokens set 'color.brand=#123456'
systems tokens set-mode color.brand theme=dark '#ffffff'
systems modes
systems tokens list -m theme=dark
systems validate
```

From the parent folder, use `systems -C acme tokens list`. If you have an
existing Screens project alongside the library, run
`screens -C app.screens library attach acme` there. The project records a
relative reference and treats the library as read-only. After changing a
shared value, run `screens -C app.screens validate` to check the designs too.

## Commands

- `init [directory]` creates `tokens/base.tokens.json`, `tokens/dark.tokens.json`
  and `tokens/theme.resolver.json`. The default is light. Existing token
  directories and Screens projects are left alone. You can open an existing
  library without running init.
- `tokens list [-m collection=mode]...` lists resolved values. Omitted
  collections use their defaults. `modes` lists choices and defaults.
- `tokens create path=value [--type kind] [--file name]` creates a token.
  Colors accept CSS syntax, bare numbers are dimensions in pixels and
  aliases inherit the target type. Use `--type` for other DTCG kinds, for
  example `systems tokens create opacity.scrim=0.5 --type number`.
  The default file is `base.tokens.json`.
- `tokens set path=value` edits the base definition and preserves the type.
- `tokens set-mode path collection=mode value [--file name]` changes a
  dedicated override. The default is the current source or `dark.tokens.json`.
  For a new override in another mode, pass its dedicated file.
- `validate` checks types, values and aliases across mode combinations.
  Validation and edit previews support up to 256 combinations.

## Build

Run `systems build --check` in a library to preview every output. Run
`systems build` to write changed files. With no config the single target
`default` writes resolved JSON to `dist/tokens.json` using the default modes.
Keep `dist/` for generated files. Builds can replace existing outputs there.

Try the [version 1 example](examples/acme/systems.build.json) from the repo root.

```sh
systems -C systems/examples/acme build --check
systems -C systems/examples/acme build --target dark --check
```

The example emits light and dark CSS with `--acme-` variables and a JSON
file for data consumers. In CSS, `--acme-color-link` refers to
`var(--acme-color-brand)`. JSON contains the actual color object for both.
See [Build configuration](build.md) for input selection and target options.

## Import

Use CSS files together or combine DTCG and older Style Dictionary JSON.
Paths to input files are relative to the shell's working directory.
`-C` selects the destination library. These are alternative examples.

```sh
systems -C acme tokens import theme.css --check
systems -C acme tokens import colors.json sizes.json --dark dark.json --check
```

Review the proposed documents and skipped values. Remove `--check` to
apply. **Imports replace whole destination files.** Replacing nonempty
documents requires `--overwrite`. An import with no dark changes leaves the
previous dark file alone. Use `--file` and `--dark-file` for custom names
directly under `tokens/`. A resolver must already list the base file in a
set and the dark file in a dedicated non-default dark context. Flat
libraries accept imports without dark overrides.

## Automation

- `--check` previews writes in memory. No files are created or changed.
- `--json` emits one JSON object. Lists use `tokens` or `collections`.
  Previews include `changes` with the file and proposed document. Edits also
  include the previous document. Check `warnings` for skipped values.
- Component updates report `changes` in [their own form](updates.md#read-the-preview).
- Exit 0 means success. For [component compatibility checks](compatibility.md#automation),
  exit 1 means a failed report and 2 means invalid input. For other commands,
  exit 1 means a library or operation failed, and 2 means
  invalid command syntax. JSON errors have an `error` string.

See [Systems Core](core/README.md) for the Rust API and write safeguards.

## MCP server

Run `systems mcp -C /absolute/path/to/acme` over stdio. For a client that
uses `mcpServers`, start with previews enabled.

```json
{
  "mcpServers": {
    "systems": {
      "command": "systems",
      "args": ["mcp", "-C", "/absolute/path/to/acme", "--check"]
    }
  }
}
```

Replace the path with your library folder. Remove `--check` and restart the
server to allow edits. While it is present, even `check: false` only previews
changes. In a writable session, pass `"check": true` to preview any write.

| Tool | Arguments |
| --- | --- |
| `systems_diff_contracts` | Required `baseline` file, optional `candidate` file. |
| `systems_check_usage` | Required `usage` file, optional `contract` file. |
| `systems_components` | List component IDs, names and source files. |
| `systems_inspect_components` | Optional `id`. Inspect definitions, dependencies, images and library diagnostics. |
| `systems_contract` | Export the public contract or pass `schema: true` for its JSON Schema. |
| `systems_apply_components` | `definitions` lists JSON files and `images` lists `assets/NAME=SOURCE` strings, at least one in total. Optional `plan` from a preview. Set `overwrite` to true to replace files. |
| `systems_build` | Optional `config` and `target`. Use `check: true` to preview exact contents. |
| `systems_init` | Initialize the configured folder only. |
| `systems_modes` | None. |
| `systems_tokens` | Optional `modes`, for example `["theme=dark"]`. |
| `systems_validate` | None. |
| `systems_create_token` | `path`, `value` and optionally `type`, `file`. |
| `systems_set_token` | `path` and `value`. |
| `systems_set_token_mode` | `path`, `mode` such as `"theme=dark"`, `value` and optionally `file`. |
| `systems_import_tokens` | `files` and optionally `dark` are lists of input paths. Optional destination names are `file` and `dark_file`. Set `overwrite` to true to replace nonempty documents. |

For example, call `systems_set_token` with
`{"path":"color.brand","value":"#123456","check":true}`. Pass values as
JSON, including numbers and objects. MCP imports take paths relative to the
library and reject inputs that resolve outside it. So do component updates.

Each call reloads the library. Successful results include the CLI JSON in
both `structuredContent` and text. Library failures return `isError: true`.
Use `screens mcp` separately for Screens projects and rendering.
