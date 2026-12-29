# Systems

Manage a shared design token library from the terminal. The CLI builds from
the two crates in this directory. It needs Rust and Cargo, with no Screens
app or renderer.

## Try it

From the repository root, install the executable or run it through Cargo.

```sh
cargo install --path systems/cli
# Or, without installing
cargo run -p systems-cli -- --help
```

Create a library, edit a color and check how an alias resolves in dark mode.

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
- Exit 0 means success, 1 means a library or operation failed, and 2 means
  invalid command syntax. JSON errors have an `error` string.

See [Systems Core](core/README.md) for the Rust API and write safeguards.
