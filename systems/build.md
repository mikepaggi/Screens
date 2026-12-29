# Token builds, version 1

`systems build` reads `systems.build.json` in the library root selected by
`-C`. Without that file, Systems uses the equivalent of this configuration.

```json
{
  "version": 1,
  "targets": [
    { "name": "default", "format": "json", "file": "dist/tokens.json" }
  ]
}
```

Use `--config release.json` to select a different file in that same folder.
An explicitly requested file must exist. Paths are relative to the config,
even when the shell is in a different directory. Use forward slashes.
The [Acme example](examples/acme/systems.build.json) generates three files
from one resolver. Run the following commands in a copy of the sample library.

```sh
systems build --check
systems build --target dark
systems build --json
```

The first command previews every output. The second writes just the dark
stylesheet. The last command builds the remaining outputs and reports that
the dark stylesheet is unchanged. The MCP equivalent of the first command
is `systems_build` with `{"check":true}`. MCP accepts optional `config`
and `target` strings. Server-wide `--check` always forces previews.

## Inputs

Set at most one of the following top-level fields alongside `version` and
`targets`. Input files must be regular files directly in `tokens/`.

- `"resolver": "tokens/theme.resolver.json"` selects a specific DTCG
  resolver. Its resolution order and mode selections determine which
  definitions win. Later layers take precedence. References stay within
  the library's token snapshot.
- `"files": ["tokens/base.tokens.json", "tokens/brand.tokens.json"]`
  loads flat DTCG files in the given order. The last definition of each
  token wins. This bypasses resolvers and has no mode collections.

Omit both fields to discover one `*.resolver.json` file. Multiple resolvers
require an explicit choice. Without a resolver, Systems loads all
`*.tokens.json` files in filename order. Resolver builds parse token documents
as JSON before resolving references. Validation covers up to 256 combinations.

## Targets

Each entry in the nonempty `targets` array produces one file. Unknown fields
are errors. The first three fields are required.

| Field | Behavior |
| --- | --- |
| `name` | Unique, case-sensitive target selected by `--target`. |
| `format` | `css` for custom properties in a `:root` block or `json` for a flat map of names to DTCG values. |
| `file` | Path under `dist/`, including any subdirectories and a matching `.css` or `.json` extension. |
| `modes` | Collection choices such as `{"theme":"dark"}`. Omitted collections use resolver defaults. |
| `include` | List of original token paths or groups. `["color"]` matches `color` and `color.brand`. Omitted or empty selects all. Matching nothing fails. |
| `naming` | `path` retains dotted paths for JSON (default). `kebab` (CSS default) and `snake` lowercase ASCII alphanumeric runs and join them with hyphens or underscores. |
| `prefix` | Literal text prepended after naming, before CSS adds the leading `--`. Defaults to empty. |
| `aliases` | `resolve` (default) emits values, including nested references in JSON. `preserve` emits transformed references such as `{acme_color_brand}` or `var(--acme-color-brand)`. Referenced tokens must then be included. |

Use ASCII letters, digits, underscores and hyphens for target names, prefixes,
directory names and file stems. CSS supports colors (sRGB hex), dimensions
(px at 16 px per rem), durations (ms), numbers and font weights. Filter out
other types or use JSON. Each stylesheet is standalone. Choose which theme
to load in the consumer.

## Writes and previews

The CLI JSON reply and MCP structured content have `check` and `outputs`.
Each output has `target`, `file`, `changed` and exact UTF-8 `content` with a
final newline. Preview creates no files or directories. All targets are
validated even when selecting one. Conflicting destinations (ignoring case),
colliding transformed names, linked output paths and invalid modes fail
before writing.

Reserve `dist/` for generated files. Existing destinations are replaced
without prompting. Identical files are skipped. Changing a destination
leaves the previous file in place. If a write fails, Systems attempts to
restore prior files. New directories can remain. Avoid simultaneous writers.
