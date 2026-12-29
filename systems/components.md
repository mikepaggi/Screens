# Checking a component contract without Screens

A component contract tells a consumer what it can pass to a component.
The [Card definition](examples/cards/components/card.json) is the source of
that contract. Its `size` prop accepts `regular` or `compact` and defaults to
`regular`. Its `icon` prop is a string. The React binding maps `icon` to
`iconSrc`. The same file describes the visual tree, compact variant and
hover state. There is no second contract file to keep in sync.

## Inspect a library and export a contract

From a checkout with Rust and Cargo, run the standalone package. A copy of
the `systems/` folder also works outside the workspace. No Screens installation,
app checkout or published package is needed.

```sh
cd systems
cargo run -q --manifest-path cli/Cargo.toml -- -C examples/cards components list
cargo run -q --manifest-path cli/Cargo.toml -- -C examples/cards components inspect card
cargo run -q --manifest-path cli/Cargo.toml -- -C examples/cards components contract > candidate.json
diff -u examples/cards/contract.json candidate.json
```

All three commands print JSON. Add `--json` for compact output and machine-readable
errors. The shell redirection saves a copy. These commands never edit the library.
For an installed binary use `systems -C examples/cards components contract`.
A token-only library returns an empty component map.

### Maintainer view

`components inspect [id]` returns definitions and source locations for one
component or all of them. `uses` lists direct instances, `dependencies` includes
nested uses and `usedBy` lists all direct and indirect consumers in this
library. `references` identifies the field supplying a prop, token, component
or image. The report also lists font files under `assets/` without loading
them. Do not publish this report as a public contract.

Diagnostics and `valid` cover the whole library even when selecting one ID.
A broken reference, malformed declaration or missing local image prevents
export. Inspection returns exit 1 for errors. If parsing fails before
inspection, the command returns the file error instead of a partial report.

A `consumer` finding means the standalone check lacks an input, such as a
project string or unresolved token. Review these findings even when `valid`
is true. A missing token can also be a typo. Systems does not look in a
neighboring project for a match. Referenced images must be real files under
the library's `assets/` directory. Systems follows forwarded image props,
variant and state patches, and file tokens across up to 256 mode combinations.
It checks file presence without decoding images, rendering layers, checking
font faces or evaluating every possible combination of instance props.
Run `systems validate` separately for full token validation.

### Consumer view

See the [exported Card contract](examples/cards/contract.json) and
[JSON Schema](contract.schema.json). Get the schema with
`systems components contract --schema`. The version is the string `"1"`.
Reject unknown versions. Maps are keyed by stable component IDs or public
names. Sets use sorted arrays so rearranging source fields or enum choices
does not create a change.

| Field | Meaning in version 1 |
| --- | --- |
| `props` | Design-side inputs with `type`, `required`, `image`, `options` and an optional literal `default`. Types are string, number, boolean and enum. Unsupported types fail to load. |
| `variants` | Enum prop names used as variant axes. Read their choices from `props`. |
| `slots` | Allowed component IDs and optional positive `max`. Empty `allow` permits any layer. Omitted `max` sets no limit. Screens treats these as authoring guidance. |
| `states` | Individually declared states. Combinations describe visual patches and are omitted. |
| `bindings` | Framework symbol and explicit mappings for props, slots and states. Use the original name where unmapped. Hover, pressed and focus are platform-controlled. |

A missing or null prop default in the source means required. A supplied null
is not a valid prop value. Optional nulls in the exported schema are read as
absent and the exporter omits them. An image prop is a string passed to an
image source, directly or through another component. For example, Card's
`icon` is optional because the library provides a default. The exported
contract omits that path. A consumer supplying its own image must verify the
file in its own context. Keep private data out of ordinary string defaults,
which are public values.

The contract excludes internal node IDs, geometry, patches, implementation
source paths, import locations and project overrides. A text diff can show
that `compact` disappeared, but it cannot establish which apps still pass
that value. Use application tests to answer that question.

### MCP equivalents

| CLI | MCP tool | Arguments |
| --- | --- | --- |
| `components list` | `systems_components` | None |
| `components inspect [id]` | `systems_inspect_components` | Optional `id` |
| `components contract` | `systems_contract` | Optional `schema: true` |

Tools reload the library on every request. Inspect `structuredContent` for
the same report as the CLI, including when inspection sets `isError`.

## Check a consumer call with Rust

Run the [consumer example](core/examples/card_contract.rs) from the repository
root. It reads one JSON object on stdin. This example uses only Systems Core
and the [cards library](examples/cards), without a Screens project or renderer.

```sh
echo '{"size":"compact"}' | cargo run -q -p systems-core --example card_contract
```

The output includes the default icon.

```json
{"icon":"assets/mark.svg","size":"compact"}
```

Try an unsupported option.

```sh
echo '{"size":"giant"}' | cargo run -q -p systems-core --example card_contract
```

The example exits with status 1 and reports
the following diagnostic.

```text
card: bad-prop: prop `size` must be one of regular, compact, found "giant"
```

An unknown name gives `unknown-prop`. Omitting a prop with no default gives
`missing-prop`. Screens runs the same checks for instances.

## How a team can catch drift

1. Keep the library in version control. Point the consumer's test at the
   candidate library revision. Read its definitions with
   `systems_core::components::read`. A `components/` folder alone is enough.
2. Supply representative prop objects from real application use. Translate
   implementation names to design names first. For the sample, that means
   passing the value of React's `iconSrc` as `icon`. A binding is metadata.
   Systems does not inspect the React or SwiftUI implementation.
3. Run `check_props` for each use and fail CI on issues. Call `given_props`
   for the effective values. Assert defaults your product relies on. A change
   to a valid default can affect behavior without causing a type error.
4. Test the actual rendered component in the app. Keep the consumer's own
   layout, interaction and accessibility tests. A string can satisfy the
   `icon` contract even if its image is missing.

For example, removing `compact` from the library will break a test exercising
that size. A test covering only the default will miss it. A checked-in example
also cannot detect unrelated changes in production code unless the application
keeps the test connected to real usage.

## Coverage today

| Check | Standalone Systems Core | Screens consumer |
| --- | --- | --- |
| Component identity and declared props | Reads definitions, rejects duplicate IDs, invalid defaults and empty enums | Loads typed component documents |
| Instance prop names, types, required values and enum choices | Checks supplied JSON | Checks instances during resolution |
| Nested components, tokens, slots, states, variants and code bindings | Checks declarations and library references | Resolves instances and checks project context |
| Images | Checks library-local files and reports their origins | Resolves paths from the supplying file and warns on missing images |
| Visual results | No rendering | Checks the consuming design |

[Compare contracts and check application calls](compatibility.md) before
adopting an update. [Add or replace definitions and images](updates.md) with a
preview first. Framework generation is separate work. See the [consumer roadmap](https://github.com/mikepaggi/Screens/issues/360).

[Generate consumer types](declarations.md) from the library or its exported JSON contract.
