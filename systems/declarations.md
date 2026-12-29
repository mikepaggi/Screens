# Generate component props

Use a Systems library directly or copy its exported v1 JSON contract into an
application. The [shared example](examples/declarations/contract.json) extends
[Card](examples/cards/contract.json) with a required title and a SwiftUI binding.
Try these commands from the repository root with the Systems CLI installed.

```sh
systems -C systems/examples/cards generate typescript --check
cd systems/examples/declarations
systems generate typescript --contract contract.json
systems generate typescript --contract contract.json --verify
```

Commit the generated file alongside your app. In CI run the same command with
`--verify`. It exits 1 on missing or stale output and 2 on invalid input.
Both `--check` (preview) and `--verify` are read-only. Use `--json` to get
the exact content, destination and changed flag. Generation replaces changed
files under dist/ and rejects linked destinations.

## TypeScript

Import `CardProps` from `./dist/Components` as in the [consumer](examples/declarations/consumer.ts).
The generated `dist/Components.d.ts` uses the react binding, so supply
`{ title: "Home", iconSrc: "home.png", size: "compact" }`.
With strict checking, the compiler rejects missing titles and unknown sizes.
Use exactOptionalPropertyTypes to distinguish omission from explicit undefined.
Strings (including image names), numbers and booleans use their primitive types.
Enum options form a literal union.

To run the optional compiler test from the repository root with tsc 4.4+ installed,
run `cargo test -p systems-cli --test declarations compile_typescript -- --ignored`.

## Swift

Run `systems generate swift --contract contract.json` in the same folder.
Add `dist/Components.swift` to the consumer target. The swiftui binding
changes both the component and image prop names. The [consumer](examples/declarations/consumer.swift)
can call `ProfileCardProps(imageName: "home.png", size: .compact, title: "Home")`.
Arguments follow source prop order sorted by key. Required inputs have no
default. Optional inputs default to nil to signal omission.

Strings map to String, numbers to Double and booleans to Bool. Each enum
becomes a nested string-backed type. Choices must be valid supported Swift
identifiers. A choice like `two-words` fails generation instead of being
renamed or widened to String.

Run `cargo test -p systems-cli --test declarations compile_swift -- --ignored`
from the repository root with swiftc installed. Neither compiler is needed
to generate declarations, inspect libraries or compare contracts.

## Scope

The bound component name gets a Props suffix. Without a binding, Systems
capitalizes the first letter of the component ID. Unmapped props keep their
original names. Identifiers must start with an ASCII letter and contain only
ASCII letters, digits or underscores. Reserved words, duplicate generated names
and ambiguous bindings fail generation. Fix the mapping in the source library.

Omit defaulted props to let the implementation apply defaults. Image strings
do not prove asset existence. Variant axes use their enum prop. Slots and
states remain in the contract. Use [usage checks](compatibility.md) for those
constraints. The declarations neither implement components nor verify that
the application's actual components honor the contract.

[Verify an independent TypeScript implementation](adapters/typescript/README.md) in consumer CI.
