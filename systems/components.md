# Checking a component contract without Screens

A component contract tells a consumer what it can pass to a component.
The [Card definition](examples/cards/components/card.json) is the source of
that contract. Its `size` prop accepts `regular` or `compact` and defaults to
`regular`. Its `icon` prop is a string. The React binding maps `icon` to
`iconSrc`. The same file describes the visual tree, compact variant and
hover state. There is no second contract file to keep in sync.

## Try the read-only Rust prototype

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
| Nested components, tokens, slots, states, variants and code bindings | Exposes definitions and raw references | Resolves instances and checks project context |
| Images | Returns paths as authored | Resolves paths from the supplying file and warns on missing images |
| Visual results | No rendering | Checks the consuming design |

This prototype is a Rust API. The current `systems validate` command and
`systems_validate` MCP tool check tokens. They do not check component usage
or generate framework types. Read-only component inspection and library
reference checks are planned in [#356](https://github.com/mikepaggi/Screens/issues/356).
