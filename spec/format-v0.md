# Screens format v0

Status: draft, December 2026 (v0.1 adds auto layout, v0.2 breakpoints). Format id: `screens/0`.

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
  templates/*.json        screen documents new screens start from, named <id>.json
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
| `codeRoot` | string | App source folder relative to the project, e.g. `".."`. Used to check `code.source` paths; without it they are not checked |
| `breakpoints` | string | Token group that holds the design system's breakpoints (default `"breakpoint"`) |
| `screens` | string[] | Screen ids in the order to show them, such as a flow. Screens not listed follow, by file name. Reordering edits this list, never file names |
| `canvas.background` | string | Color behind the screens in a design tool in light appearance, as any CSS color, and in dark appearance too unless `backgroundDark` is set. Unset follows each person's app setting; set it to give everyone the same canvas |
| `canvas.backgroundDark` | string | Canvas color in dark appearance. Unset uses `background` |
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

- Colors: a token, or any [CSS Color 4](https://www.w3.org/TR/css-color-4/)
  color: hex (`#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`), `rgb()`, `hsl()`,
  `hwb()`, `lab()`, `lch()`, `oklab()`, `oklch()` or
  `color(<space> r g b / alpha)` with `srgb`, `srgb-linear`, `display-p3`,
  `a98-rgb`, `prophoto-rgb`, `rec2020`, `xyz`, `xyz-d50` or `xyz-d65`.
  `none` components count as 0.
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
| `color` | `{ "colorSpace", "components": [c1, c2, c3], "alpha"?, "hex"? }` in any DTCG color space (below), or a CSS color string |
| `dimension` | `{ "value": 16, "unit": "px" \| "rem" }` (rem = 16pt) or a number |
| `number` | number |
| `fontFamily` | string or list (first entry is used) |
| `fontWeight` | 1–1000 or a DTCG name (`bold`, `semi-bold`…) |
| `typography` | `{ fontFamily, fontSize, fontWeight, lineHeight }`, parts may be aliases |

#### Colors

Color tokens may use any space of the
[DTCG 2025.10 color module](https://www.designtokens.org/tr/2025.10/color/):
`srgb`, `srgb-linear`, `hsl`, `hwb`, `lab`, `lch`, `oklab`, `oklch`,
`display-p3`, `a98-rgb`, `prophoto-rgb`, `rec2020`, `xyz-d65`, `xyz-d50`.
Components use the DTCG ranges (OKLCH lightness 0–1, HSL saturation 0–100…)
and may be `"none"`. A `hex` fallback is optional, and only used for a color
space Screens does not know.

```json
"brand": { "$type": "color", "$value": {
  "colorSpace": "oklch", "components": [0.62, 0.19, 260], "hex": "#3d7bf5"
} }
```

Conversions follow CSS Color 4. Colors are kept at full gamut until they are
drawn: the Mac canvas draws in Display P3, and sRGB outputs (PNG renders, the
`hex` the CLI and MCP report) gamut-map colors outside sRGB the way browsers
do. WCAG contrast uses each color's true luminance, whatever its format.
`screens tokens list` marks colors outside sRGB, and `screens tokens import`
keeps a CSS color in the space it was written in (Tailwind v4's OKLCH palette
stays OKLCH), adding a `hex` fallback.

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
| `visible` | all | `false` leaves the node out entirely: not drawn, not laid out, not read by assistive technology (CSS `display: none`). Mostly set per breakpoint. For decorative layers that should still be drawn, use `a11y.hidden` |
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

## Breakpoints

Breakpoints belong to the design system, so they live in its tokens: a group
of `dimension` tokens, each giving the minimum width where a breakpoint starts.
This is the shape Tailwind (`--breakpoint-md: 48rem`, which `screens tokens
import` converts), Style Dictionary and most token sets already use.

```json
"breakpoint": {
  "$type": "dimension",
  "md": { "$value": { "value": 768, "unit": "px" }, "$description": "Tablets" },
  "lg": { "$value": { "value": 1024, "unit": "px" }, "$description": "Desktops" }
}
```

When the design system has no breakpoint tokens, the defaults apply: Tailwind's
`sm` 640, `md` 768, `lg` 1024 and `xl` 1280. Adding any token to the group
replaces them, so a screen using a default the system does not define
reports `unknown-breakpoint`.

Set `breakpoints` in `screens.json` when the group has another name. Only
direct children of the group are breakpoints. `screens breakpoints` lists them
and the screens that use each.

A screen's base design is its narrowest layout. `breakpoints` on a screen
adds any of the system's breakpoints, each with a frame size and the node
fields that change there:

```json
"breakpoints": {
  "md": {
    "height": 1024,
    "overrides": {
      "actions": { "x": 144, "width": 480, "layout": { "direction": "row" } },
      "promo": { "visible": true }
    }
  },
  "lg": { "width": 1280, "height": 800, "overrides": { "actions": { "x": 120 } } }
}
```

| Field | Meaning |
| --- | --- |
| `width` | Frame width to design at. Default: the breakpoint's minimum width |
| `height` | Frame height. Default: the base design's height |
| `overrides` | Node id to the fields that change. Nested objects (`layout`, `style`, `props`, `a11y`) merge; `null` removes a field |

Rules:

- **Mobile-first.** A breakpoint shows the base design with the overrides of
  every breakpoint the screen uses whose minimum width is at or below the
  frame width, narrowest first. This is how CSS `min-width` media queries,
  Tailwind's `md:` prefixes and SwiftUI size classes are usually written, so
  the design reads like the code that implements it.
- The node tree is shared. Show or hide layers per breakpoint with `visible`;
  `id`, `type` and `children` cannot change.
- Every breakpoint is validated like the base design: tokens, components,
  contrast, target sizes, headings. Problems found only at a breakpoint carry
  its name (`"breakpoint": "lg"`, `@lg` in text output).
- Editing tools take a breakpoint. An edit there is stored as an override;
  setting a field to `null` at a breakpoint removes the override. Adding a
  node at a breakpoint adds it to the base design hidden and shows it from
  that breakpoint up; deleting one there hides it.

## Comments

A screen's `comments` are review notes for people and agents. They never
change how the screen looks or validates, and they sit in the screen file so
they travel with it through git.

```json
"comments": [
  { "id": "c1", "node": "title", "text": "Shorter title?", "author": "Mike", "created": "2026-12-19T15:40:00Z",
    "replies": [{ "text": "Shortened to two words", "author": "Agent" }] },
  { "id": "c2", "x": 120, "y": 640, "text": "Align these", "resolved": true },
  { "id": "c3", "x": 16, "y": 560, "w": 343, "h": 120, "text": "More room above the buttons" }
]
```

| Field | Meaning |
| --- | --- |
| `id` | Unique within the screen |
| `node` | The layer it is about; otherwise `x`, `y` pin it to a point in screen points |
| `w`, `h` | With `x`, `y`: an area it is about instead of a point |
| `text`, `author`, `created` | The note, who wrote it, and when (RFC 3339) |
| `resolved` | Done; kept for history (default `false`) |
| `replies` | The thread: answers, oldest first, each with `text`, `author`, `created` |

A comment on a layer that no longer exists is a `comment-node` warning.

## Templates: `templates/<id>.json`

A template is a screen document (same fields as a screen) that new screens
are copied from, so a team can keep its own starting points (list, form,
settings…) in the repo. Templates are not screens: they are not validated or
shown. Every project also has a built-in `blank` template, one auto layout
column the size of the screen; a `templates/blank.json` replaces it.

A new screen takes the template's layers, fill and breakpoints, with the new
id, name and size. Top-level layers sized to the template's full width or
height are resized to the new screen's, and breakpoint frame sizes reset to
the design system's defaults. `code` and `description` are not copied.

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
Breakpoint codes: `unknown-breakpoint` (not in the design system),
`breakpoint-node` (override for a node that does not exist), `breakpoint-field`
(`id`, `type` or `children` overridden), `breakpoint-token` (a breakpoint token
that is not a dimension), and the warnings `breakpoint-width` (frame narrower
than where the breakpoint starts) and `breakpoint-base` (base design as wide
as a breakpoint it uses).
Other codes: `layout`, `parse`, `format-version`, `file-name`, `duplicate-id`, `bad-id`,
`missing-field`, `children`, `bad-value`, `bad-field`, `token`, `token-file`,
`raw-value`, `unknown-component`, `unknown-prop`, `missing-prop`, `bad-prop`,
`variant`, `component`, `component-depth`, `code-binding`, `code-source`,
`comment-node`, `screen-order` (a warning: `screens` lists an id that is not
a screen, or lists one twice).

## Planned for v0.x

- Wrapping rows, min/max sizes and anchoring to the parent's edges.
- Themes and modes through the DTCG resolver module.
- Shadows, gradients, borders and blur as DTCG composite tokens.
- Component slots, and component states (hover, pressed, disabled, focus) with
  a required visible focus indicator.
- Reduced-motion and Dynamic Type previews.
