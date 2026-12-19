# Screens format v0

Status: draft, December 2026 (v0.1 adds auto layout). Format id: `screens/0`.

A Screens project is a folder of JSON files that people, agents and code all
read the same way. It is designed to sit inside an app's repository, next to the
code it describes, and to produce small, readable git diffs.

## Goals

1. **Close to code.** Components carry typed props and links to their code
   implementations. Tokens use the W3C DTCG format that build tools already read.
2. **Diffable.** One screen per file, stable ids, fixed key order, defaults left
   out. `screens fmt` writes the canonical form; saving twice never changes bytes.
3. **Enforced.** Every write goes through the same validator, which checks
   tokens, components and accessibility.
4. **Agent friendly.** JSON Schema for every file, `--json` on every command,
   stable diagnostic codes.

## Folder layout

```
my-app.screens/
  screens.json            manifest
  tokens/*.tokens.json    DTCG design tokens
  components/*.json       one component per file, named <id>.json
  screens/*.json          one screen per file, named <id>.json
  assets/                 images and fonts, referenced by relative path
```

JSON Schemas: [`schema/manifest.schema.json`](schema/manifest.schema.json),
[`schema/screen.schema.json`](schema/screen.schema.json),
[`schema/component.schema.json`](schema/component.schema.json)
(regenerate with `screens schema <kind>`).

## Manifest: `screens.json`

| Field | Type | Meaning |
| --- | --- | --- |
| `format` | `"screens/0"` | Format version |
| `name` | string | Project name |
| `tokens` | string[] | Token files to load, in order. Default: every `tokens/*.tokens.json` |
| `codeRoot` | string | App source folder relative to the project, e.g. `".."`. Used to check `code.source` paths |
| `rules.strictTokens` | bool | Raw colors and sizes are errors (default `false`) |
| `rules.contrastLevel` | `"AA"` \| `"AAA"` | WCAG contrast level (default `"AA"`) |
| `rules.a11ySeverity` | `"error"` \| `"warning"` | Severity of accessibility failures (default `"error"`) |
| `rules.minTouchTarget` | number | Recommended target size in points (default 44, Apple HIG) |
| `rules.minFontSize` | number | Smallest text size without a warning (default 12) |

## Values and tokens

Any color or size can be a literal or a token reference in braces:

```json
"fill": "{color.surface.default}",
"radius": "{radius.md}",
"x": 24
```

- Colors: `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, or a token.
- Numbers: plain numbers in points, or a token.
- `x`, `y`, `width`, `height` are layout geometry and may always be literal.
  Every other value (fills, strokes, radii, font sizes) should be a token, and
  must be when `strictTokens` is on.

### Tokens

Token files follow the [DTCG Format Module 2025.10](https://www.designtokens.org/tr/2025.10/).
v0 understands groups, `$type` inheritance, `$description`, `{alias}`
references, and these types:

| `$type` | Accepted `$value` |
| --- | --- |
| `color` | `{ "colorSpace": "srgb", "components": [r, g, b], "alpha"?, "hex"? }` or a hex string. Other color spaces need `hex` |
| `dimension` | `{ "value": 16, "unit": "px" \| "rem" }` (rem = 16pt) or a number |
| `number` | number |
| `fontFamily` | string or list (first entry is used) |
| `fontWeight` | 1–1000 or a DTCG name (`bold`, `semi-bold`…) |
| `typography` | `{ fontFamily, fontSize, fontWeight, lineHeight }`, parts may be aliases |

Not yet in v0: themes/modes (DTCG resolver module), shadows, gradients,
borders, transitions.

## Screens: `screens/<id>.json`

```json
{
  "format": "screens/0",
  "id": "home",
  "name": "Home",
  "width": 390,
  "height": 844,
  "fill": "{color.surface.default}",
  "code": { "route": "/", "source": "app/page.tsx" },
  "children": [ ...nodes ]
}
```

`code` links the screen to the route and file that implement it.

## Nodes

Every node is one flat object. `type` decides which fields apply.

| Field | Types | Meaning |
| --- | --- | --- |
| `id` | all | Unique in the file; letters, digits, `-`, `_` |
| `type` | all | `frame`, `rect`, `ellipse`, `text`, `image`, `instance` |
| `name` | all | Layer name for people |
| `x`, `y` | all | Position relative to the parent frame (ignored inside auto layout unless `absolute`) |
| `absolute` | all | Inside auto layout, leave the flow and use `x`/`y` (CSS `position: absolute`) |
| `width`, `height` | all; required for rect, ellipse, image | Points, a token, `"hug"` or `"fill"` (see Auto layout). Text and frames default to `"hug"` |
| `fill`, `stroke`, `strokeWidth`, `radius` | frame, rect, ellipse, image | Paint. Strokes are drawn inside the bounds |
| `opacity` | all | 0 to 1, multiplied down the tree |
| `clip` | frame | Clip children (default `true`) |
| `layout` | frame | Auto layout for the children (below) |
| `children` | frame | Child nodes, painted in order |
| `text`, `style` | text | Content and style (below). Text wraps when `width` is set |
| `src` | image | Path relative to the project root |
| `component`, `props` | instance | Component id and prop values |
| `a11y` | all | Accessibility semantics (below) |

Text `style`: `typography` (a typography token), then optional overrides
`fontFamily`, `fontSize`, `fontWeight`, `lineHeight` (multiplier), `color`,
`align` (`start`, `center`, `end`).

## Auto layout

A frame with `layout` places its children in a single row or column, like CSS
flexbox. Designs built this way read the same as the code that builds them.

```json
{
  "id": "actions",
  "type": "frame",
  "width": 342,
  "layout": { "direction": "column", "gap": "{space.sm}", "padding": "{space.md}", "align": "stretch", "justify": "start" },
  "children": [
    { "id": "sign-in", "type": "instance", "component": "button", "width": "fill", "props": { "label": "Sign in" } }
  ]
}
```

| Field | Values | CSS | SwiftUI |
| --- | --- | --- | --- |
| `direction` | `row`, `column` | `flex-direction` | `HStack` / `VStack` |
| `gap` | number or token | `gap` | `spacing:` |
| `padding` | number, token, or `{ top, right, bottom, left }` | `padding` | `.padding()` |
| `align` | `start`, `center`, `end`, `stretch` (cross axis) | `align-items` | stack `alignment:` |
| `justify` | `start`, `center`, `end`, `space-between` (main axis) | `justify-content` | `Spacer()` placement |
| child `width`/`height: "hug"` | size to content | `fit-content` | default sizing |
| child `width`/`height: "fill"` | share the remaining space (main axis) or stretch (cross axis) | `flex: 1` / `align-self: stretch` | `.frame(maxWidth: .infinity)` |

Rules:

- Gap and padding are spacing, so `strictTokens` requires tokens for them.
- Fill children on the main axis split the free space equally; `justify` then
  has no free space to distribute.
- Text that is narrower than its natural width wraps; its height follows.
- A frame with layout and no size hugs its children plus padding.
- `fill` outside an auto layout parent is a warning and acts as `hug`.
- Layout uses the same text measurement as the renderer, so the canvas, the
  CLI and agents agree on every position. `screens inspect` shows the results.

## Components: `components/<id>.json`

```json
{
  "format": "screens/0",
  "id": "button",
  "name": "Button",
  "props": {
    "label":   { "type": "string", "default": "Button" },
    "variant": { "type": "enum", "options": ["primary", "secondary"], "default": "primary" }
  },
  "variants": {
    "variant": {
      "secondary": {
        "button": { "fill": "{color.surface.default}" },
        "label":  { "style": { "color": "{color.accent.default}" } }
      }
    }
  },
  "code": {
    "react":   { "name": "Button", "import": "@acme/ui", "source": "packages/ui/src/Button.tsx", "props": { "label": "children" } },
    "swiftui": { "name": "AcmeButton", "import": "AcmeUI" }
  },
  "root": { "id": "button", "type": "frame", ... }
}
```

- **Props** are typed (`string`, `number`, `boolean`, `enum`) so they map
  one-to-one onto component props in code. `"{props.label}"` anywhere in the
  tree is replaced by the prop's value.
- **Variants** are keyed by an enum prop. Each value lists node ids and the
  fields to override; nested objects such as `style` and `a11y` merge.
- **Code bindings** name the implementation per framework (`react`, `swiftui`,
  `vue`, `compose`, `web`). `props` maps Screens prop names to code prop names
  where they differ. With `codeRoot` set, `source` paths are checked to exist.

Inside a screen, nodes of an instance get ids of the form `instanceId/nodeId`.
The instance's `x`, `y`, `width`, `height`, `opacity`, `name` and `a11y`
override the component root.

## Accessibility

Accessibility is part of the format, not an add-on, so designers, agents and
code see the same semantics.

```json
"a11y": { "role": "heading", "level": 1, "label": "...", "hint": "...", "hidden": false, "order": 1 }
```

| Field | Meaning |
| --- | --- |
| `role` | `button`, `link`, `heading`, `image`, `text`, `textfield`, `checkbox`, `switch`, `radio`, `slider`, `tab`, `list`, `listitem`, `navigation`, `header`, `main`, `footer`, `group`, `none`. Maps to NSAccessibility, UIA, AT-SPI and ARIA roles |
| `label` | Accessible name. Defaults to the node's text, or its descendants' text |
| `hint` | Extra description read after the name |
| `hidden` | Decorative: hidden from assistive technology and exempt from checks |
| `level` | Heading level 1–6 |
| `order` | Reading and focus order; lower first. Unordered nodes follow layer order, after ordered ones |

`screens a11y <screen>` prints the reading order a screen reader would follow.
`screens validate` runs these checks:

| Code | Check | Standard |
| --- | --- | --- |
| `a11y-contrast` | Text contrast against everything painted behind it | WCAG 1.4.3 (AA 4.5:1, large 3:1) / 1.4.6 (AAA 7:1, 4.5:1) |
| `a11y-contrast-unknown` | Text over an image, which needs a manual check | WCAG 1.4.3 |
| `a11y-image-label` | Images need a label or `hidden: true` | WCAG 1.1.1 |
| `a11y-name` | Interactive roles need an accessible name | WCAG 4.1.2 |
| `a11y-target-size` | Error under 24×24pt; warning under `minTouchTarget` | WCAG 2.5.8, Apple HIG |
| `a11y-font-size` | Text smaller than `minFontSize` | Readability |
| `a11y-no-heading`, `a11y-heading-order`, `a11y-heading-level` | Heading structure | WCAG 1.3.1, 2.4.6 |

## Diagnostics

Every problem has a stable `code`, a `severity`, the `file` and the `node`.
Other codes: `layout`, `parse`, `format-version`, `file-name`, `duplicate-id`, `bad-id`,
`missing-field`, `children`, `bad-value`, `bad-field`, `token`, `token-file`,
`raw-value`, `unknown-component`, `unknown-prop`, `missing-prop`, `bad-prop`,
`variant`, `component`, `component-depth`, `code-binding`, `code-source`.

## Planned for v0.x

- Wrapping rows, min/max sizes and anchoring to the parent's edges.
- Themes and modes through the DTCG resolver module.
- Shadows, gradients, borders and blur as DTCG composite tokens.
- Component slots, and component states (hover, pressed, disabled, focus) with
  a required visible focus indicator.
- Reduced-motion and Dynamic Type previews.
