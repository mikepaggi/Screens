# Systems Core

## Convert token sources

Pass file names and text to `import::convert_sources`. It returns a base
DTCG document, optional dark overrides and the reasons for skipped values.
It does not read source paths or choose where to save output.

```rust
use systems_core::import::{Source, convert_sources};

let css = Source {
    name: "theme.css".into(),
    text: ":root { --space-md: 16px }".into(),
    path: None,
    dark: false,
};
let result = convert_sources(&[css], &Default::default()).unwrap();
assert_eq!(result.doc["space"]["md"]["$value"]["value"], 16.0);
```

Use CSS files together or combine DTCG and older Style Dictionary JSON.
For CSS, pass existing destination token paths as the second argument so
references to those tokens survive. CSS selectors supply dark values.
For JSON, mark separate dark inputs with `dark: true`. When JSON sources
disagree within a theme, the first definition wins and the report identifies
the conflict.

## Read a library

Read a design system from a library folder containing `tokens/`. No Screens
manifest, app or renderer is required. Run `cargo test -p systems-core` from
the workspace to exercise the reader.

```rust
use std::path::Path;
use systems_core::modes::{Modes, open_library};

fn dark_ink(root: &Path) -> Result<String, Vec<String>> {
    let library = open_library(root, "breakpoint")?;
    let requested = Modes::from([("theme".into(), "dark".into())]);
    let choice = library.system.named(&requested).map_err(|e| vec![e])?;
    let tokens = library.system.tokens(&choice);
    tokens.color("color.ink").map(|c| c.to_hex()).map_err(|e| vec![e.to_string()])
}
```

- With one `*.resolver.json`, the resolver controls which sources participate
  and their order. A broken resolver or multiple resolvers return errors.
  Inspect `library.unused` for modifiers outside the resolution order.
- Without a resolver, the reader loads `*.tokens.json` files directly in
  `tokens/` in filename order. Later definitions win.
- `default_tokens()` uses the resolver defaults. Call `named()` on user input
  to normalize case and reject unknown choices. The lower-level `tokens()`
  falls back to defaults for omitted or unrecognized modes.
- The second argument names the collection selected by width. Screens
  supplies that choice from its breakpoints. A standalone caller can pass
  the exact collection and mode to `tokens()` to preview it.
- Aliases resolve after merging. A missing or cyclic alias returns an error
  when the caller resolves it. Opening a library does not validate every token.

## Preview a standalone edit

The library must already have a local `tokens/` directory. The writer refuses
Screens project roots, linked token files and sources outside that directory.
Screens keeps its own project validation and undo history.

```rust
use std::path::Path;
use serde_json::json;
use systems_core::edit::{Change, Plan};

fn preview(root: &Path) -> Result<Plan, String> {
    Plan::prepare(root, [Change::Create {
        file: "base.tokens.json",
        path: "color.ink",
        kind: "color",
        value: json!("#111111"),
    }])
}
```

Inspect `plan.changes()` for the old and proposed bytes. Dropping the plan
writes nothing. Call `plan.apply()` to save. A change to any token or resolver
file since preview requires a fresh plan. Each file is replaced separately.
On a write failure, Systems tries to restore the earlier files and reports
any failures. This does not lock out simultaneous writers or recover from
a process crash.

- `Create` and `Set` edit the named file. A file used in several contexts
  affects all of them. Values use DTCG syntax.
- `SetMode` adds or changes an override for an existing token. It requires a
  file referenced directly and exclusively by the selected modifier context.
- `Import` takes a DTCG document. Replacing an existing file requires
  `overwrite: true`. When a resolver exists, it must already list the file.
- Preview checks the resulting library across up to 256 mode combinations.
  Larger sets are rejected to bound the number of cached token sets.

## Update components and images

`components::UpdatePlan::prepare(root, edits)` checks whole definitions and
images against the rest of the library in memory. `plan.report()` has the
proposed changes, and `plan.apply(overwrite)` saves them. Replacing a file
requires `overwrite`. Bytes are saved as given.

```rust
use std::path::Path;
use systems_core::components::{Edit, UpdatePlan};

fn replace_mark(root: &Path, svg: Vec<u8>) -> anyhow::Result<()> {
    let edit = Edit::Image { file: "assets/mark.svg", bytes: svg };
    let plan = UpdatePlan::prepare(root, [edit])?;
    for change in &plan.report().changes {
        println!("{} affects {:?}", change.file, change.affects);
    }
    plan.apply(true)?;
    Ok(())
}
```

The same limits as token edits apply to simultaneous writers and crashes.
See [component updates](../updates.md) for the checks and the report.

## Build outputs

`systems_core::build::build(root, config_name, target, check)` returns
the selected outputs in configuration order. Use `None` for default config
discovery or all targets. With `check = true` each output includes the exact
text that would be written and a flag indicating whether the bytes differ.
With `check = false` the same planner applies the changes after validation.
See the [configuration reference](../build.md).

## Test component compatibility

Call `components::inspect(root)?.contract()?` for a library, or deserialize
a version 1 `components::Contract`. Use `baseline.compare(&candidate)?` for
a proposed update and `candidate.check_usage(&records)?` for a slice of
`components::Usage`. Both check semantic contract constraints and return
a report even when its `valid` flag is false. See the [Card walkthrough](../compatibility.md).
