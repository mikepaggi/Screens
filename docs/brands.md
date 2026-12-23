# Several brands in one project

Brands that share screens and components, and differ only in tokens, are a
[token collection](../spec/format-v0.md#collections-and-modes) with one mode per
brand. [`examples/multi-brand.screens`](../examples/multi-brand.screens) is a
small hotel booking app for two made-up brands, Harbor and Ember:

| Harbor | Ember | Harbor, dark | Ember, dark |
| --- | --- | --- | --- |
| <img src="images/brand-harbor.png" width="190" alt="A screen to choose a room, in the Harbor brand: the Harbor logo, teal buttons with round ends, cards with large rounded corners, and a sans serif font."> | <img src="images/brand-ember.png" width="190" alt="The same screen in the Ember brand: the Ember logo, burnt orange buttons and cards with nearly square corners, and a serif font."> | <img src="images/brand-harbor-dark.png" width="190" alt="The Harbor screen in dark mode: a light version of the logo, light teal buttons with dark text, on a dark page."> | <img src="images/brand-ember-dark.png" width="190" alt="The Ember screen in dark mode: a light version of the logo, light orange buttons with dark text, on a dark page."> |

To see a brand:

- **Mac app:** View on the Design tab.
- **CLI:** `screens -C examples/multi-brand.screens render rooms -m brand=ember -m color-mode=dark`.
- **MCP:** `"modes": {"brand": "ember"}` on the tools that read a screen.

## How the example is set up

`tokens/multi-brand.resolver.json` has a `brand` collection, with one file per
brand in `tokens/brand/`. Each file has the same tokens:

| Tokens | What they are |
| --- | --- |
| `color.brand.300` to `color.brand.700` | The brand's palette |
| `font.family.brand` | The font of every text style |
| `radius.control`, `radius.card` | The corners of buttons, and of cards |
| `image.brand.onLight`, `image.brand.onDark` | The logo, for light and for dark pages, each with its accessible name |

No file outside `tokens/brand/` gives these a value, so a brand that leaves one
out gets the warning `mode-missing`, instead of quietly looking like another brand.

**Two collections should not set the same token**, as the later one in
`resolutionOrder` undoes the other. Brand and dark mode both want to change the
accent, so they split the work: a brand sets its palette, and light and dark
choose the step of it that `color.accent.default` uses, `{color.brand.600}` or
`{color.brand.400}`. Components use only the accent. The logo works the same way:
light and dark choose which of the brand's two files `image.logo` is, and screens
use only `{image.logo}`. Spacing is left to density here, so brands don't set
`space.*`.

## Add a brand

1. Copy a file in `tokens/brand/`, such as `ember.tokens.json` to
   `fern.tokens.json`, and change its values. Add its logos to `assets/logos/`,
   in the shape of the others, and put the brand's name in each one's `label`.
2. List it in the resolver file, under `modifiers.brand.contexts`:

   ```json
   "fern": [{ "$ref": "brand/fern.tokens.json" }]
   ```

3. Run `screens validate`. It checks each brand in the default color mode and
   density.
4. Check each brand in dark mode too. `validate` changes [one collection at a
   time](../spec/format-v0.md#checking-modes), so it does not find a problem that
   needs both. This prints a screen's accessibility problems, contrast included,
   and exits `1` if there is an error:

   ```sh
   screens a11y rooms -m brand=fern -m color-mode=dark
   ```

For the example, `crates/screens-core/tests/brands.rs` checks every combination
of brand, color mode and density, at every breakpoint. A brand added to it is
checked with no change to the test.

To pass, white text needs a contrast of 4.5:1 on steps 600 and 700 of the
palette, and dark text (`color.neutral.900`) needs the same on 300 and 400.

A brand's font must be [in `assets/`](../spec/format-v0.md#fonts) or installed to
be drawn. The example has no font files: it names Inter and Georgia, and a
computer without them shows another font.

## What brands can't change yet

Modes change tokens, never layers, so these are the same in every brand:

- **Text**, including the brand's name. A logo's accessible name can change, as it
  comes with the [image token](../spec/format-v0.md#images).
- **Which components and layers a screen has.** A brand that needs others needs
  screens of its own.

A screen is shown in one brand at a time. To compare brands, export each layout
in every one with `screens export --all-modes`.
