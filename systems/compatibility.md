# Check an update before adopting it

A library maintainer asks whether an update could break **any** consumer.
An application team asks whether the update breaks **their calls**.
Use both checks in CI. They read local files, so they work before publishing
a package and without a Git repository or Screens project.

## Try the Card update

[Card](examples/cards/contract.json) supports two sizes. The
[candidate contract](examples/compatibility/candidate.json) removes
`compact`. From the repository root, install once with
`cargo install --path systems/cli`, then run these commands individually.

```sh
cd systems/examples/compatibility
systems components diff ../cards candidate.json
systems components check compact.json --contract candidate.json
systems components check regular.json --contract candidate.json
```

| Command | Expected result | Exit |
| --- | --- | --- |
| Compare contracts | Card's `size` options narrowed from `compact, regular` to `regular` | 1 |
| [Orders](examples/compatibility/compact.json) | `Orders / compact summary` supplies an unsupported size | 1 |
| [Profile](examples/compatibility/regular.json) | One call passed | 0 |

The original checkout still accepts Orders. Run
`systems -C ../cards components check compact.json` to verify it.
Explicit file and folder arguments resolve from the shell's working directory.
`-C` supplies the library to check when the candidate or `--contract` is omitted.

## Library CI

Run `systems components diff BASELINE [CANDIDATE] --json`. Each input can be a
[v1 contract](components.md) or a library directory. Save the reviewed
baseline outside the candidate's source tree or fetch it in a separate CI
step. The comparison works without call records. Internally, Rust callers
can compare two in-memory contracts with `baseline.compare(&candidate)`.

The result has `valid` and an ordered `changes` list. Each change includes
the component, field, old and new values (`before`, `after`), severity,
target and migration guidance. A null target applies to all consumers.
A named target affects that framework's binding. Mapping an input to its
original name has the same effect as leaving it unmapped.

| Severity | Examples | CI |
| --- | --- | --- |
| `breaking` | Removed component, prop, variant axis, state, slot or binding. Required input added. Type or image role changed. Enum narrowed. Slot limit tightened. Framework symbol or argument renamed. | Fail |
| `review` | Changed default, new enum case that may affect an exhaustive switch | Pass and review |
| `compatible` | Added optional prop, relaxed slot limits or added component | Pass |

The report compares public declarations. Internal edits such as a corner
radius change or replacement of a private image at the same public input
do not appear. Test appearance and runtime behavior separately.

## Application CI

Run `systems components check USAGE.json [--contract FILE_OR_LIBRARY] --json`.
Have your tests collect a JSON array of representative calls at the point
where your application chooses its inputs. Use stable test names or source
locations. Record the actual prop names and the relevant values, including
edge cases. Omit values that the component supplies by default.

```json
[
  {
    "source": "Orders / compact summary",
    "component": "card",
    "framework": "react",
    "props": { "size": "compact", "iconSrc": "assets/store.svg" },
    "states": ["hover"]
  }
]
```

- `source` and `component` are required. Always use the design component ID.
  Use design names for props, slots and states unless `framework` selects
  a declared binding. In this example `iconSrc` maps to `icon`. Unmapped
  names keep their design spelling. Unknown bindings are unverified.
- `props` is an object. A missing required value, unknown name or wrong type
  fails. Null is a supplied value. A literal `{"$dynamic":true}` in place
  of a value flags an unverified input. Capture a concrete case to check it.
  Image props are strings. Test consumer-owned file paths in the application.
- `slots` maps slot names to arrays of design component IDs. For example,
  `{"actions":["icon"]}` supplies one child to a declared actions slot.
  Use null for an ordinary layer where unrestricted content is allowed.
  The compliance check treats an exceeded maximum or disallowed child as
  a failure, even where the Screens editor gives a warning.
- `states` lists active state names. Omitting props, slots or states means
  supplying none. Include only states the component declares.

Reports count records with `total`, `passed`, `failed` and `unverified`.
A record with both failures and unresolved inputs counts as failed.
Issues include a source label, component, field, code, expected input,
received type or category, and remediation. Actual prop values are omitted.
Labels, component and argument names, slot child IDs and state names appear
in the report. Keep these free of sensitive data. Use synthetic test data
and keep usage files local if they contain private values.

A passing run covers the supplied calls. It cannot establish that a React
or Swift implementation actually accepts every declared input. Keep test
records connected to production calls and run application tests as well.

## Automation

Both commands exit 0 for a passing report, 1 for a breaking change, failed
call or unverified call, and 2 for invalid input, including an empty usage
array. With `--json`, invalid inputs return an `error` string. These exit
codes apply to `components diff` and `components check` only.

| MCP tool | Required file | Optional file |
| --- | --- | --- |
| `systems_diff_contracts` | `baseline` | `candidate` |
| `systems_check_usage` | `usage` | `contract` |

MCP takes library-relative paths to regular files inside its configured
root. Omit the optional file to use that library. For two exported files,
start the server in a folder containing copies of the relevant inputs.
The server reloads on each call. Read `structuredContent` for the CLI JSON
report even when `isError` is true. A malformed file returns a tool error
without a report. Use the CLI for paths outside the server root.

[Check a TypeScript implementation](adapters/typescript/README.md) against the full set of permitted props, including values missing from example calls.
