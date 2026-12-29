# Systems Core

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
