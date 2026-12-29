# Can the application implement the contract?

The [Card application](../../examples/implementation/Card.ts) declares its
own props and calls Card with `regular`. Delete ` | "compact"` from the
size declaration in a scratch copy. That call still compiles. The adapter
fails at Card.ts line 4 because the contract also permits `compact`.

## Run in consumer CI

Install the [Systems CLI](../../README.md) and use the application's
Node and TypeScript dev dependency. Run from the application root. Supply
the exported v1 JSON, component ID, module exporting the bound function
and optionally a tsconfig for compiler options such as path aliases.

```sh
node tools/check.cjs contract.json card src/Card.tsx tsconfig.json
```

Copy [check.cjs](check.cjs) into tools or invoke it by path. Set
`SYSTEMS_BIN` to an executable path if systems is outside PATH.
To try it from this repository with Node and TypeScript available, run

```sh
node systems/adapters/typescript/check.cjs systems/examples/cards/contract.json card systems/examples/implementation/Card.ts
node --test systems/adapters/typescript/check.test.cjs
```

The command runs a read-only [TypeScript preview](../../declarations.md)
and loads the resulting declarations in memory. It reads the application
module and its imports locally without executing them. The compiler uses
strict null checking and exact optional properties. The tsconfig supplies
options only. Keep the application's full type check as a separate CI step.

| Exit | Meaning | Action |
| --- | --- | --- |
| 0 | Compatible public input types for this export | Read the unverified list and run application tests. |
| 1 | JSON issues of kind mismatch, unsupported or dynamic | Use the file, line, column, field and guidance to correct the API or provide a concrete wrapper. |
| 2 | Invalid contract, missing tools, configuration or compiler errors | Fix the diagnostic on stderr and rerun. |

For example, the report for a renamed icon includes component `card`,
export `Card`, mapping `icon → iconSrc` and field `iconSrc`. Restore that
key or review the mapping. A missing optional property is still an error.
The adapter checks each mapped key, then asks whether the generated object is
assignable to the application's props. Wider inputs and additional optional
props are allowed. Extra required inputs fail.

## What remains to test

This first adapter checks one named react binding with one concrete
function signature and one props object. Overloads, generic functions
and union props need a simpler wrapper. Catch-all string indexes and
any or unknown inputs are dynamic. Neither category earns a pass.
Type assertions, compiler suppressions and a declaration that misrepresents
its implementation can still hide errors. A passing signature cannot
establish that a function uses its props or returns a working view.

[behavior.ts](../../examples/implementation/behavior.ts) exercises the actual
function. Change its default to compact to see an API-compatible change
fail the application test. With tsc on PATH, run

```sh
out=$(mktemp -d)
tsc --strict --module commonjs --outDir "$out" systems/examples/implementation/behavior.ts
node "$out/behavior.js"
```

In a UI test, mount the actual Card without a size, assert its regular
layout, then hover and check the expected visual change. Cover slots,
keyboard operation and accessibility in that application too.

## Cost and next step

On an Apple silicon development Mac with Node 26 and TypeScript 5.9.3,
eight separate processes checking the small example took 4.9 seconds
total, about 0.6 seconds each including CLI and compiler startup.
TypeScript 4.4.3 also passed. Large import graphs need separate measurement.
Batch exports in a single compiler program before scaling to many components.
The adapter adds no dependencies to Systems Core.

Defer a Swift adapter until an application can provide a real Swift target
and its build settings. A useful trial would check independently maintained
initializers and enum coverage against the same Card cases and measure
build time. Compiling only the generated Swift types cannot answer that question.
For [#179](https://github.com/mikepaggi/Screens/issues/179), keep the v1
contract, binding, application entry point and structured findings as the
integration boundary. Keep toolchain selection in the consumer's CI.
