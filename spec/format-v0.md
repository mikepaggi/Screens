# Screens format v0

Status: draft, December 2026 (v0.1 adds auto layout, v0.2 breakpoints, v0.3
wrapping and layer order per breakpoint, v0.4 token collections and modes, v0.5
token scopes, v0.6 vector paths, v0.7 strings). Format id: `screens/0`.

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
  tokens/*.resolver.json  DTCG resolver: token collections and their modes (optional, at most one)
  components/*.json       one component per file, named <id>.json
  screens/*.json          one screen per file, named <id>.json
  explorations/*.json     screens being explored, named <id>.json (optional)
  sections/*.json         groups of screens on the canvas, with notes, named <id>.json (optional)
  templates/*.json        screen documents new screens start from, named <id>.json
  strings/*.arb           strings layers refer to, one file per language, named <language>.arb (optional)
  assets/                 images and fonts, referenced by relative path
```

JSON Schemas: [`schema/manifest.schema.json`](schema/manifest.schema.json),
[`schema/screen.schema.json`](schema/screen.schema.json),
[`schema/component.schema.json`](schema/component.schema.json),
[`schema/section.schema.json`](schema/section.schema.json)
(regenerate with `screens schema <kind>`).

### Fonts

Font files (`.ttf`, `.otf`, `.ttc`, `.otc`) anywhere in `assets/` are used for
text in their family, before fonts installed on the computer, so the project
measures and draws the same everywhere. Nothing has to list them: a `fontFamily`
names the family, such as `"Inter"`. In a variable font, `fontWeight` sets the
weight axis. Only add fonts whose license lets you share them.

Text in a family that is neither in `assets/` nor installed is shown in another
font, and `font-missing` warns about it. Generic names such as `sans-serif` and
`system-ui` ask for whatever the computer has, so they get no warning. On a Mac
`system-ui` is San Francisco. SVG export names the family and does not embed the
font.

## Manifest: `screens.json`

| Field | Type | Meaning |
| --- | --- | --- |
| `format` | `"screens/0"` | Format version |
| `name` | string | Project name |
| `tokens` | string[] | Token files to load, in order, or one [resolver file](#collections-and-modes). Default: the resolver in `tokens/` if there is one, otherwise every `tokens/*.tokens.json` |
| `libraries` | object[] | A design system in another folder to use, as `{ "path": "../acme-design-system" }`. One at most for now. See [Libraries](#libraries) |
| `codeRoot` | string | App source folder relative to the project, e.g. `".."`. Used to check `code.source` paths; without it they are not checked |
| `breakpoints` | string | Token group that holds the design system's breakpoints (default `"breakpoint"`) |
| `screens` | string[] | Screen ids in the order to show them, such as a flow. [Explorations](#explorations-explorationsidjson) are not listed. Screens not listed follow, by file name. An id listed twice keeps its first place. Reordering edits this list, never file names |
| `sourceLocale` | string | The language the design is written in, as a language tag such as `de` or `pt-BR` (default `"en"`). See [Strings](#strings-stringslanguagearb) |
| `canvas.background` | string | Color behind the screens in a design tool in light appearance, as any CSS color, and in dark appearance too unless `backgroundDark` is set. Unset follows each person's app setting; set it to give everyone the same canvas |
| `canvas.backgroundDark` | string | Canvas color in dark appearance. Unset uses `background` |
| `rules.strictTokens` | bool | Raw colors and sizes are errors, or warnings in explorations (default `false`) |
| `rules.contrastLevel` | `"AA"` \| `"AAA"` | WCAG contrast level (default `"AA"`) |
| `rules.a11ySeverity` | `"error"` \| `"warning"` | Severity of accessibility failures (default `"error"`) |
| `rules.minTouchTarget` | number | Recommended target size in points (default 44, Apple HIG) |
| `rules.minFontSize` | number | Smallest text size without a warning (default 12) |
| `rules.requiredStates` | string[] | [States](#screen-states) every production screen has to design or say it does not need, such as `["loading", "empty", "error"]`. Others get the warning `state-missing` (default none) |

### Libraries

A project can use the design system in another folder, so that several projects
share one:

```json
"libraries": [{ "path": "../acme-design-system" }]
```

`screens library attach` writes this. `path` is relative to the project. A full path is refused, as it would only work
on one computer. The folder can be in the same repository, a clone of another
one or a git submodule. It is laid out like a project, with `tokens/`,
`components/` and `assets/`. It needs no `screens.json`, and anything else in it
is ignored.

- **It is read-only.** New tokens and components go in the project. The same
  holds for files outside the project that `tokens` lists.
- **Tokens:** when both have a token, the project's value wins, in every mode of
  the library, and the library's aliases to it follow. The library's scopes stay.
- **Modes:** only one of the two can have a
  [resolver file](#collections-and-modes). With the library's, the project's
  tokens apply in every mode. With the project's, its sets and modes go over the
  library's tokens.
- **Components:** an id in both is an error (`duplicate-id`). The project's is
  shown.
- **Images and fonts:** paths in the library's files are from the library's
  folder. An image an instance names is from the folder of the file the instance
  is in. Fonts in both `assets/` folders are used.
- **Code links** in the library's components are not checked, as `codeRoot` is
  the project's.
- **Strings** are not read from a library. A `{strings.…}` in one of its
  components needs that string in the project.

A library that is not there is one `library-missing` error. The components and
screens are not checked until it is, as each use would be an error of its own.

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
| `file` | path of an image, from the project root. See [Images](#images) |
| `duration`, `cubicBezier`, `transition` | See [Motion](#motion) |

#### A group with a value of its own

An object is either a token or a group. When a group needs a value too, that
value is a token named `$root` in it, as [DTCG
says](https://www.designtokens.org/tr/2025.10/format/):

```json
"text": {
  "$type": "color",
  "$root": { "$value": "#111111" },
  "muted": { "$value": "#444444" }
}
```

- `$root` is part of the path: `{color.text.$root}`, in token files and screens.
  `{color.text}` still names the group, so it is an error.
- It takes `$type` and [scopes](#scopes) from the group, like the other tokens in it, and
  modes can change it.
- It has to have a `$value`. Any other name that starts with `$` is not a token.
- In the [breakpoint group](#breakpoints) it is not a breakpoint.
- The Mac app calls it by its group, `color.text`. The CLI and MCP server give the
  whole path, as that is what a file has to say.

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

Not yet in v0: shadows, gradients and borders.

#### Images

An image's `src` is a path, or a token of type `file`. As with any token, each
[mode](#collections-and-modes) can give it another value, so one layer shows a
different logo in each brand, or in light and dark:

```json
"image": {
  "$type": "file",
  "logo": {
    "$value": "assets/logos/harbor.png",
    "$extensions": { "io.github.mikepaggi.screens.label": "Harbor" }
  }
}
```

```json
{ "id": "logo", "type": "image", "src": "{image.logo}", "width": 160, "height": 40 }
```

- Paths are from the project root, as in `src`, whichever folder the token
  file is in. In a [library](#libraries) they are from the library's folder.
- The **label** is a Screens `$extensions` key: what the picture says to someone
  who can't see it. It is the accessible name of an image that has no
  `a11y.label` of its own. An alias takes the label of the token it points at,
  unless it has one.
- A label goes with its file. A mode that changes the file and gives no label
  has none, so that one brand's logo is never read out as another's.
- The image fills the layer's `width` and `height`. If the files have different
  shapes, make those sizes tokens too, and change them in the same modes.
- The file is a PNG, JPEG or GIF, or a [Lottie animation](#images-that-move). SVG and
  WebP files can't be shown yet, and get a warning. `screens svg import` turns an SVG
  into [path layers](#paths) instead.
- DTCG 2025.10 names a file type as one it is likely to add, and does not define
  it. Other tools may not know `file` tokens.

#### Motion

Three DTCG types say how things move:

```json
"motion": {
  "fast": { "$type": "duration", "$value": { "value": 150, "unit": "ms" } },
  "out": { "$type": "cubicBezier", "$value": [0, 0, 0.2, 1] },
  "enter": { "$type": "transition", "$value": {
    "duration": "{motion.fast}", "delay": { "value": 0, "unit": "ms" }, "timingFunction": "{motion.out}"
  } }
}
```

- **`duration`** has a `value` of 0 or more and a `unit`, `ms` or `s`. Text such as
  `"150ms"`, common in older files, is read too.
- **`cubicBezier`** is an easing: the x and y of a curve's two control points,
  `[x1, y1, x2, y2]`. Both x values are from 0 to 1. The y values can be any number,
  so that a curve can overshoot.
- **`transition`** has a `duration`, a `delay` and a `timingFunction`, each a value or
  a reference to a token of its type. Without a `delay` it starts at once.
- No field takes them yet. They are part of the design system, for people and
  agents to use in code, and take no [scopes](#scopes).
- One with a value that can't be used is the warning `token-motion`.

#### Scopes

DTCG gives every size the one type `dimension`, so `$type` alone can't tell a
radius from a gap, and DTCG forbids reading meaning from group names. A
token's **scopes** say which fields it is meant for. They are a Screens
`$extensions` key, which other tools keep as DTCG requires:

```json
"radius": {
  "$type": "dimension",
  "$extensions": { "io.github.mikepaggi.screens.scopes": ["radius"] },
  "md": { "$value": "{size.2}" }
},
"size": {
  "$type": "dimension",
  "$extensions": { "io.github.mikepaggi.screens.scopes": [] },
  "2": { "$value": { "value": 8, "unit": "px" } }
}
```

- The value is a list of scope names. A group's scopes apply to every token
  in it, like `$type`; the nearest group wins, and a token's own replace them.
- **No scopes** (the default): the token suits every field of its type.
  Projects without scopes work as before.
- **`[]`**: no field. The token is still an alias target, which suits
  primitives such as a color palette.
- **Aliases don't pass scopes on.** `radius.md` above is meant for radii even
  though it points at `size.2`.
- Pickers in the app, `screens tokens list --field` and the MCP
  `screens_tokens` tool offer only the tokens meant for a field, those whose
  file scopes them to it first. Using a token in another field is the warning
  `token-scope`; it still resolves.

| Scope | Type | Fields | Figma scopes (on import) |
| --- | --- | --- | --- |
| `fill` | `color` | `fill` | `FRAME_FILL`, `SHAPE_FILL`, `ALL_FILLS` |
| `stroke` | `color` | `stroke`, `outline.color` | `STROKE_COLOR` |
| `text` | `color` | text `style.color`; also a path's `fill` and `stroke`, as icons share the color of text | `TEXT_FILL`, `ALL_FILLS` |
| `radius` | `dimension` | `radius` | `CORNER_RADIUS` |
| `strokeWidth` | `dimension` | `strokeWidth`, `outline.width` | `STROKE_FLOAT` |
| `gap` | `dimension` | `layout.gap` | `GAP` |
| `padding` | `dimension` | `layout.padding` and its sides | `GAP` |
| `size` | `dimension` | `width`, `height` | `WIDTH_HEIGHT` |
| `fontSize` | `dimension` | text `style.fontSize` | `FONT_SIZE` |
| `lineHeight` | `number` | text `style.lineHeight` | `LINE_HEIGHT` |
| `image` | `file` | image `src` | |

Other fields, such as `x` and `y`, and token types with fields of their own
(`typography`, `fontFamily`, `fontWeight`) take no scopes, and neither do motion tokens. An unknown scope
name is the warning `token-scope`, since it would hide the token.

`screens tokens import` writes scopes from what the source already says:
Figma's `com.figma.scopes` (or `com.figma` → `scopes`; `ALL_SCOPES` means
none), and in a Tailwind `@theme` the namespaces `--spacing-*` (`gap`,
`padding`, `size`), `--radius-*`, `--container-*` (`size`), `--text-*`
(`fontSize`, and `lineHeight` for `--text-*--line-height`), `--leading-*` (`lineHeight`) and `--breakpoint-*` (`[]`).

### Where tokens are from

An imported file says what it was imported from, and a token can say that its
value was worked out. Both are a Screens `$extensions` key:

```json
{
  "$extensions": {
    "io.github.mikepaggi.screens.source": {
      "files": ["../node_modules/@acme/tokens/dist/tokens.css"],
      "package": "@acme/tokens",
      "version": "3.2.0",
      "fingerprint": "7bd1997105cc8fe0"
    }
  },
  "color": {
    "$type": "color",
    "ink": {
      "$value": "#1a1a1a",
      "$extensions": {
        "io.github.mikepaggi.screens.source": { "inferred": "measured in a screenshot" }
      }
    }
  }
}
```

- On the **top group**, importing writes it once for the file. Every part is
  optional, and a file without it is valid.
  - `files` are paths from the project for files in the same git repository, and
    only names for others, so that no one's folders end up in the project.
  - `package` and `version` are those of the published package the file is in.
  - `fingerprint` is of the tokens as they were imported, in any order and layout.
    It tells whether the file was changed since. Don't write it by hand.
- On a **token**, `inferred` says how its value was worked out, when it was not
  read from the design system. It must be text. A `$description` that starts with
  "Inferred from" counts too. A token that refers to an inferred one is listed as
  inferred. Contrast checks can only be as right as the colors.

## Collections and modes

A **collection** is one thing a design system varies, such as color mode,
density or brand. Its **modes** are the choices: light and dark, compact and
comfortable. Tokens resolve for one mode of every collection at a time.
[Several brands in one project](../docs/brands.md) walks through an example.

They are stored with the [DTCG Resolver Module 2025.10](https://www.designtokens.org/tr/2025.10/resolver/)
as it stands, with no Screens extension, so build tools that read resolvers
read the same file. A collection is a DTCG *modifier* and a mode is one of its
*contexts*. The file is `tokens/<name>.resolver.json`:

```json
{
  "version": "2025.10",
  "sets": {
    "base": { "sources": [{ "$ref": "base.tokens.json" }] }
  },
  "modifiers": {
    "color-mode": {
      "contexts": {
        "light": [],
        "dark": [{ "$ref": "color-mode/dark.tokens.json" }]
      },
      "default": "light"
    },
    "density": {
      "contexts": {
        "comfortable": [],
        "compact": [{ "$ref": "density/compact.tokens.json" }]
      },
      "default": "comfortable"
    }
  },
  "resolutionOrder": [
    { "$ref": "#/sets/base" },
    { "$ref": "#/modifiers/color-mode" },
    { "$ref": "#/modifiers/density" }
  ]
}
```

A mode's file is an ordinary token file that repeats the paths it changes:

```json
{ "color": { "text": { "primary": { "$type": "color", "$value": "{color.neutral.50}" } } } }
```

The file can also have DTCG's own `name` and `description`. Screens shows them as
the name of the design system.

Keep mode files in a folder below `tokens/`. Files directly in it are what a
version of Screens without modes loads, so it still shows the default design.

**Projects without a resolver are unchanged**: they have no collections, and
load and resolve exactly as before. When there is a resolver, it alone decides
which token files load. `token-unlisted` warns about a `tokens/*.tokens.json`
it does not use.

### How tokens resolve

1. Pick one mode per collection: the ones set on the screen or frame (below),
   and each collection's `default` for the rest.
2. Merge the sets and those modes in `resolutionOrder`. A token at the same
   path is replaced as a whole.
3. Only then follow aliases.

So:

- **Several collections changing one token:** the one later in
  `resolutionOrder` wins. Nothing else decides.
- **Aliases** follow the modes in use. `color.text.link` aliasing
  `{color.accent.default}` turns dark when only the accent has a dark value, so
  semantic tokens need not be repeated. Aliases that form a loop in one mode
  only are an error naming that mode.
- **A token missing from a mode** keeps the value from earlier in the order.
  A mode lists only what it changes, and an empty one (`"light": []`) is
  normal. A token that some modes of a collection add and others, with nothing
  under it, do not have is the warning `mode-missing`, and an error wherever
  it is used without a value.
- A mode may leave out `$type`; the token keeps the type it had. Giving it
  another type is the error `mode-type`.
- A token's [scopes](#scopes) are always those it has where it is first
  defined. A mode that leaves them out keeps them; one that gives others is
  the warning `mode-scope`, and they are ignored.

Screens requires a `default` for every modifier, which DTCG only recommends,
because a screen has to show something before anyone picks a mode.

From the resolver module, Screens reads `sets`, `modifiers` and
`resolutionOrder` (with references or inline entries), and sources that are
inline tokens, files relative to the resolver, `#/sets/<name>`, or a
`file.json#/pointer`. Remote (`http`) references are an error: a project has to
work offline and be reviewable in git. A modifier that `resolutionOrder` leaves
out has no effect. `$extensions` are ignored and kept.

### Setting modes

`modes` sets modes by name on a screen, a frame or an instance:

```json
{
  "id": "player", "modes": { "color-mode": "dark" },
  "children": [
    { "id": "caption", "type": "frame", "modes": { "density": "compact" }, "children": [] }
  ]
}
```

- A mode applies to the frame itself (its fill, gap, padding…) and everything
  in it, including component instances. Each collection inherits separately:
  the caption above is dark *and* compact.
- **The nearest setting wins**, looking out from a layer: its own `modes`, its
  parent frames', the screen's, the collection's `default`.
- A component's root, and frames within it, may set modes too. `modes` on an
  instance overrides its component root's, one collection at a time, like the
  instance's other fields. Variants can change `modes`, and a mode name may be
  a prop (`"{props.density}"`), so a component can offer its modes as props.
- Modes change tokens, never the layer tree. Raw values stay as they are.
- **Per breakpoint:** `modes` on a screen's breakpoint, and in a layer's
  `overrides`, changes modes from there up, mobile-first like everything else.
  `null` goes back to inheriting.

```json
"breakpoints": { "lg": { "modes": { "density": "comfortable" } } }
```

Previewing is not setting. Color mode and density are usually chosen by the
people using the product, so a screen rarely sets them: it shows each
collection's `default` and is checked in every mode. Tools can show a screen
in other modes (View on the app's Design tab, `--mode`, or `modes` over MCP). It replaces the modes the
*screen* uses, for that view only, and writes nothing. Frames that set a mode
themselves keep it, as they do in the product.

### Breakpoints and modes

Breakpoint tokens stay as they are, and no project has to change. They name
widths; a collection named like the breakpoint group (`breakpoint`, unless
`breakpoints` in `screens.json` says otherwise) gives tokens different values
at those widths:

```json
"breakpoint": {
  "contexts": { "base": [], "lg": [{ "$ref": "breakpoint/lg.tokens.json" }] },
  "default": "base"
}
```

- Its modes are breakpoint names, plus a default for narrower screens.
- It is picked by width, like a media query: the widest one that starts at or
  below the frame's width. It cannot be set with `modes` or previewed; show
  that breakpoint instead.
- As in DTCG, only one mode of a collection applies, so `lg` does not include
  `md`. List both files in `lg` to build on it.

Breakpoint tokens themselves are read from the default modes, as a width that
depended on a mode could change which layout applies. A mode that changes one
is the error `mode-breakpoint`.

### Checking modes

Checking every combination would grow without limit: three collections of four
modes are 64. Screens checks each layout (the base design and each breakpoint)
**as it is set, and then once for every other mode of every collection, one
collection at a time**. That is 1 + the sum of (modes − 1): 10 in that example.
A problem needing two non-default modes at once, on a screen that sets neither,
is not found. Set them on a screen or frame to have them checked.

- A problem seen only in some modes carries their names: `"modes":
  { "color-mode": "dark" }`, or `(color-mode: dark)` in text output. One inside
  a frame that sets its own modes carries those that are not the default.
- A screen that sets a mode is held to that mode. Problems it would have in
  the collection's other modes are not reported, as it is never shown in them.
- Broken and circular aliases are looked for in every token, used or not,
  over the same one-at-a-time combinations.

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

`code` links the screen to the route and file that implement it. In a native app
`route` is the type of the view, such as `SettingsView`. `modes` sets
the token modes it uses; see [Setting modes](#setting-modes). `states` is what it
shows while loading or when something fails, and `behavior` what its controls do;
see [Screen states](#screen-states) and [Behavior](#behavior). `view` and `platform`
link it to its versions on other platforms; see below.

### One view on several platforms

A view that is designed for several platforms has a screen for each. `view` says
which view a screen is a version of, and `platform` which platform it is for:

```json
{ "format": "screens/0", "id": "main-window-ipad", "name": "Main window, iPad",
  "view": "main-window", "platform": "ipados", "modes": { "platform": "ipados" }, ... }
```

- **`view`** is an id that all versions of the view have. It names no file, screen
  or section.
- **`platform`** is `ios`, `ipados`, `android`, `macos`, `windows`, `linux`, `web`,
  or any other id, such as `watchos`.
- Both use letters, digits, `-` and `_`; anything else is the error `bad-id`.
- **Both or neither.** A screen with only one is not linked, with the warning `view`.
- **One production screen for each platform of a view.** Two that name the same view
  and platform both have the error `view-duplicate`.
- **An exploration has the view and platform of the screen it `explores`.** Its own
  are ignored, with the warning `view`. An exploration of something new can set them.

Each screen stays a design of its own: the link copies nothing between them and
never changes how one looks. In particular, `platform` sets no
[modes](#setting-modes). If token values differ by platform, use a collection
named `platform`, name its modes as the platforms, and set the mode as well. The
warning `platform-mode` says when that collection has a mode for the screen's
platform and the screen uses another.

Screens without these fields are not linked. Nothing is guessed from their names
or section. Versions of Screens from before these fields can't open a screen that
has them.

## Explorations: `explorations/<id>.json`

An exploration is a screen document for trying an idea. It has the same fields
as a screen, and one more:

```json
{ "format": "screens/0", "id": "checkout-b", "name": "Checkout B", "explores": "checkout", ... }
```

**The final version of a design is always the one in `screens/`.** `explores` is
the id of that screen. Without it, the idea is for something new, which has no
final version yet. The warning `explores` says when it names a screen that is not
in `screens/`; in a file in `screens/`, having the field is an error.

Screens also writes `exploresVersion`, a fingerprint of that screen's design when
the copy was made. It is how promoting can say that the screen has changed since.
Leave it as it is; without it, there is no such warning.

Ids are unique across both folders. If both have one, the screen in `screens/`
is used and the other is a `duplicate-id` error. Explorations have no place in
the screen order.

Explorations are checked like screens, with two exceptions:

- With `rules.strictTokens`, raw values are warnings. A component can't be made
  from a layer that has them, as components are shared with production screens.
- An accessibility problem that shows up only in modes the screen is not set to,
  such as dark, is a warning. One in the modes it is set to, or in every mode, is
  as severe as in production.

**Promoting** an exploration makes it production. It must first pass every
production rule. By default it replaces the screen it `explores`, which keeps its
`id`, `name`, `description`, `code`, `view` and `platform`, and its comments followed by the
exploration's. It can also become a screen of its own, with the id it has, and
is then not linked to that screen's view. It
stays in its [section](#sections-sectionsidjson). Either
way its file leaves `explorations/`, and `explores` and `exploresVersion` are
removed.

Versions of Screens from before this folder ignore it.

## Sections: `sections/<id>.json`

A section is a named group of screens on the canvas, such as the steps of a flow,
with notes about them. It never changes how its screens look or which rules they
follow, so production screens and explorations can share one.

```json
{
  "format": "screens/0",
  "id": "onboarding",
  "name": "Onboarding flow",
  "screens": ["sign-up", "verify", "welcome"],
  "columns": 3,
  "notes": {
    "goal": { "text": "Three steps at most", "after": "welcome" }
  }
}
```

| Field | Meaning |
| --- | --- |
| `name` | What people call it |
| `screens` | Ids of the screens in it. Their order here means nothing, so files have them sorted |
| `columns` | How many screens to show in a row, 1 or more. Left out, the design tool decides |
| `notes` | Notes by id, each with its `text` and the screen in the section it comes `after`. Without `after`, it comes before the first screen. The text can use Markdown for bold, italics, inline code, links and lists; a tool that doesn't show it shows the text as written |

**Order** comes only from `screens` in `screens.json`. A section stands where its
first production screen does, and moving it moves its production screens there
together. In a section, an exploration follows the screen it `explores` if that
is there too. Other explorations come last, by file name, and so do sections with
no production screen, by id. There are no positions to store: a design tool places
screens in order, `columns` to a row.

**A screen is in one section at most.** When two people each put it in a different
one, the first section by id keeps it. That is the warning `section-screen`, which
is also given for an id that is not a screen. A note after a screen that is not in
the section comes first, with the warning `section-note`.

When a screen leaves a section, notes after it go after the screen before it. When
an exploration replaces a screen in no section, that screen takes its place in the
exploration's section. A screen that has a section stays in it.

Versions of Screens from before this folder ignore it.

## Nodes

Every node is one flat object. `type` decides which fields apply.

| Field | Types | Meaning |
| --- | --- | --- |
| `id` | all | Unique in the file; letters, digits, `-`, `_` |
| `type` | all | `frame`, `rect`, `ellipse`, `path`, `text`, `image`, `instance` |
| `name` | all | Layer name for people |
| `slot` | all, directly in an instance | Which of the component's [slots](#slots) the layer goes in |
| `x`, `y` | all | Position relative to the parent frame (ignored inside auto layout unless `absolute`) |
| `absolute` | all | Inside auto layout, leave the flow and use `x`/`y` (CSS `position: absolute`) |
| `width`, `height` | all; required for rect, ellipse, image | Points, a token, `"hug"` or `"fill"` (see Auto layout). Text, frames and paths default to `"hug"` |
| `fill`, `stroke`, `strokeWidth` | frame, rect, ellipse, path, image | Paint. Strokes are drawn inside the bounds, except a path's, which is centered on its outline |
| `outline` | all | A line around the layer, outside its bounds, such as a focus ring: `color`, and optionally `width` (default 2) and `offset`, the space between them (default 0). It takes no space, and frames that hold the whole layer don't clip it (CSS `outline`). On text and paths it goes around the box |
| `radius` | frame, rect, image | Corner radius |
| `d`, `fillRule`, `strokeCap`, `strokeJoin` | path | The shape and how it is painted. See [Paths](#paths) |
| `opacity` | all | 0 to 1, multiplied down the tree |
| `visible` | all | `false` leaves the node out entirely: not drawn, not laid out, not read by assistive technology (CSS `display: none`). Mostly set per breakpoint. For decorative layers that should still be drawn, use `a11y.hidden` |
| `mirror` | path, image, frame, instance | `true` turns the drawing around in [right-to-left](#right-to-left) languages, for icons such as a back arrow |
| `modes` | frame, instance | Modes for this layer and everything in it, by collection. See [Setting modes](#setting-modes) |
| `clip` | frame | Clip children (default `true`) |
| `layout` | frame | Auto layout for the children (below) |
| `children` | frame, instance | Child nodes, painted in order. In an instance, the layers it puts in its component's [slots](#slots) |
| `text`, `style` | text | Content and style (below). Text wraps when `width` is set |
| `spans` | text | Links and styles for parts of the text. See [Links and styles in a text](#links-and-styles-in-a-text) |
| `src` | image | Path relative to the project root, or a [`file` token](#images) |
| `playback` | image | How a file that moves plays. See [Images that move](#images-that-move) |
| `component`, `props` | instance | Component id and prop values |
| `a11y` | all | Accessibility semantics (below) |

Text `style`: `typography` (a typography token), then optional overrides
`fontFamily`, `fontSize`, `fontWeight`, `fontStyle` (`normal`, `italic`),
`lineHeight` (multiplier), `color`, `underline` (`true` or `false`), `align`
(`start`, `center`, `end`). DTCG typography tokens have no italic, so `fontStyle`
is always set on the layer. A family with no italic has its letters slanted
instead.

### Links and styles in a text

Some words of a text can look different or be a link. Marks around them give
them a name, and `spans` says what each name is:

```json
{
  "id": "legal",
  "type": "text",
  "text": "By continuing you agree to the <terms>Terms</terms>.",
  "style": { "typography": "{typography.body}", "color": "{color.text.primary}" },
  "spans": {
    "terms": { "link": true, "style": { "color": "{color.text.link}", "underline": true } }
  }
}
```

- **Names** start with a letter, then have letters, digits, `-` and `_`. Only a
  name in `spans` makes a mark. Any other `<` stays as written, so there is
  nothing to escape.
- **Marks** can be used more than once and inside one another; the inner look is
  added to the outer one. One that isn't opened or closed is shown as written,
  and is the error `span-mark`.
- **`style`** can have `typography`, `fontWeight`, `fontStyle`, `color` and
  `underline`. What it leaves out is as in the rest of the text. The
  `typography` token gives the family, size and weight, but the line height and
  alignment are always the layer's.
- **`link: true`** makes the words a link. Its id is the layer's and the name,
  such as `legal/terms`. [`behavior`](#behavior) says under that id what the link
  does, and a state can put its `focus` there.
- **At a breakpoint or in a state,** only what differs is given, such as
  `"spans": { "terms": { "style": { "underline": false } } }`. A name set to
  `null` is taken away there.
- **In a [string](#strings-stringslanguagearb)** the marks are part of the words,
  so a translation can put the link where its language needs it. The look stays
  in the layer.

### Paths

A `path` is a vector shape, such as an icon or an illustration. `d` holds SVG
path data, so it reads the same in the file, in an `.svg` and in code:

```json
{ "id": "check", "type": "path", "x": 16, "y": 16, "d": "M0 6 L5 11 L14 0", "stroke": "{color.text.primary}", "strokeWidth": 2, "strokeCap": "round" }
```

| Field | Values |
| --- | --- |
| `d` | Required. Every SVG path command works. The app and `screens` write absolute `M`, `L`, `C` and `Z` with at most two decimals |
| `fillRule` | `nonzero` (default) or `evenodd`: whether overlapping parts are filled or cut out |
| `strokeCap` | `butt` (default), `round` or `square` line ends |
| `strokeJoin` | `miter` (default), `round` or `bevel` line corners |

- The bounds of the shape, without its stroke, are placed at `x`, `y`. Where
  the numbers in `d` start makes no difference.
- With no `width` and `height`, or `"hug"`, a path has its own size. Any other
  size stretches it.
- A path has no corner radius. It needs a `fill` or a `stroke` to be seen.
- Under `strictTokens`, its colors must be tokens. Its `strokeWidth` may be a
  literal, as it is part of the drawing.
- `d` can be overridden at a breakpoint like any other field.
- A path may go past the screen's edges. The app shows that part around the
  screen when no frame smaller than the screen clips it; renders and exports
  end at the edge.
- Boolean operations store their result as one path, not the shapes it came
  from.

`screens svg import` turns an SVG file into a frame of paths. Text, images,
masks, filters and patterns are left out with a note, and a gradient becomes its
first color.

### Images that move

An image's `src` can be a file that moves. Everything else about the layer works
as for any image, including tokens, corners, clips and `a11y.label`.

| File | |
| --- | --- |
| `.json`, `.lottie` | A Lottie animation. Images have to be in the file; expressions don't run. For its text, see below |
| `.gif` | An animated GIF |

Text in a Lottie file is drawn in the font it names, from `assets/` or this computer,
unless the file has the letters' outlines in it. With neither, it gets another font and
the warning `font-missing`. A letter the font doesn't have is not looked for in other
fonts, and a variable font is always drawn at its default weight. Exporting text as
outlines avoids all of this.

Rive (`.riv`) and video files can't be shown yet, and get a warning.

`playback` says how the file plays. Leave it out for the defaults:

```json
{ "id": "done", "type": "image", "src": "assets/done.json", "width": 120, "height": 120,
  "playback": { "loop": false, "still": 1.5 },
  "a11y": { "label": "Payment sent" } }
```

| Field | Meaning |
| --- | --- |
| `loop` | Start again at the end. `false` plays once and stays on the last frame. Default `true`, whatever a GIF says itself |
| `still` | The time, in seconds, of the frame shown where nothing moves. Default: halfway through a Lottie animation, as many start empty, and a GIF's first frame. A time past the end is the last frame |

The still frame is what `screens render`, `screens export` and the MCP tools show,
and what the app shows with Reduce Motion on. Build it the same way: show the still
frame to people who turned on Reduce Motion (`prefers-reduced-motion` in CSS).

Two things no check can tell, so look for them: something that moves for more than
five seconds next to other content needs a way to pause it (WCAG 2.2.2), and nothing
may flash more than three times in a second (WCAG 2.3.1).

The format has no transitions between screens and no motion tokens yet.

## Auto layout

A frame with `layout` places its children in a row or column, like CSS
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
| `wrap` | `true`, `false` (default): children that do not fit start a new line | `flex-wrap: wrap` | a custom `Layout`, or a lazy grid |
| `gap` | number or token: between children, and between lines when wrapping | `gap` | `spacing:` |
| `padding` | number, token, or `{ top, right, bottom, left }`; [right to left](#right-to-left), `left` and `right` swap | `padding` | `.padding()` |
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

Wrapping (`wrap: true`) follows CSS `flex-wrap: wrap`:

- A row starts a new line when the next child, with the gap before it, does not
  fit the width inside the padding. The order is always first to last, line by
  line, so the reading order does not change. A child wider than a line gets a
  line of its own: a hugging one is limited to the line's width, so its text
  wraps, and one with a fixed size keeps it and overflows.
- `gap` applies along each line and between lines.
- `justify` places the children of each line separately. `space-between` leaves
  a line of one child at the start.
- A line is as tall as its tallest child, and `align` works within the line:
  `center` centers a child on its line, and `stretch` or a cross axis `fill`
  makes it as tall as the line. When the frame is taller than its lines need,
  the lines share the extra height equally (CSS `align-content: normal`).
- `fill` children on the main axis count at their content's width when lines
  are broken. The space left on a line is then split equally between that
  line's fill children (CSS `flex: 1 1 auto`).
- A hugging height is the height of all lines plus the gaps between them. A
  hugging width is the width of one line holding everything, but no more than
  the parent allows (CSS `fit-content`). Directly on the screen, in a plain
  frame, or in a row that does not wrap, nothing limits it, so it stays on one
  line. Give it a width or `fill` to wrap there.
- A column wraps the same way into more columns, when its height is limited.
  A column that hugs its height never runs out of room, so it stays one column.
  A column with a fixed height that hugs its width is as wide as all its
  columns; with any other height, set the width too, as a hugging width is
  measured for one column.
- `wrap` can be turned on or off from a breakpoint up like any layout field:
  `"layout": { "wrap": false }`.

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
| `childOrder` | Ids of the screen's top-level nodes, in the order to use from here up. See [Layer order](#layer-order) |
| `modes` | Modes the screen uses from here up. See [Setting modes](#setting-modes) |
| `overrides` | Node id to the fields that change. Nested objects (`layout`, `style`, `props`, `a11y`, `modes`) merge; `null` removes a field |

Rules:

- **Mobile-first.** A breakpoint shows the base design with the overrides of
  every breakpoint the screen uses whose minimum width is at or below the
  frame width, narrowest first. This is how CSS `min-width` media queries,
  Tailwind's `md:` prefixes and SwiftUI size classes are usually written, so
  the design reads like the code that implements it.
- The node tree is shared. Show or hide layers per breakpoint with `visible`;
  `id`, `type`, `slot` and `children` cannot change. What can change is the order of a
  frame's children, with `childOrder`.
- Every breakpoint is validated like the base design: tokens, components,
  contrast, target sizes, headings. Problems found only at a breakpoint carry
  its name (`"breakpoint": "lg"`, `@lg` in text output).
- Editing tools take a breakpoint. An edit there is stored as an override;
  setting a field to `null` at a breakpoint removes the override. Adding a
  node at a breakpoint adds it to the base design hidden and shows it from
  that breakpoint up; deleting one there hides it. Deleting a node in the base
  design also removes its overrides, and its id from every `childOrder`.

### Layer order

The base order of a frame's children is the order of `children`. From a
breakpoint up, `childOrder` in the frame's overrides puts them in another
order. It lists child ids. For the screen's top-level nodes it sits on the
breakpoint itself:

```json
"md": {
  "childOrder": ["nav", "page"],
  "overrides": {
    "hero": { "layout": { "direction": "row" }, "childOrder": ["photo", "copy"] }
  }
}
```

The nodes themselves are written once, in the base design, so only ids are
repeated. Moving one layer shows in git as one line removed and one added.

- It is mobile-first like every override: a wider breakpoint starts from the
  order the narrower ones give, and its own `childOrder` applies to that.
  `null`, or leaving it out, keeps the narrower order.
- The order is the auto layout order, the drawing order (last on top) and the
  reading order, exactly as the order of `children` is.
- Every child should be listed, and editing tools always write the full list.
  A list that has fallen behind the base design still works:
  - **A child added in base** and not listed stays next to the sibling it
    follows in the inherited order. It comes first if it was first there, and
    last if every child after it in that order is also unlisted.
  - **A child removed in base, or moved to another frame,** is skipped where it
    was listed, with the warning `breakpoint-order`. Editing tools remove the id
    for you.
  - **Children reordered in base** do not affect a breakpoint that lists them.
    It keeps its own order, as it keeps any value it overrides.
- Hidden children keep their place in the list, and come back there when shown.
- An instance can have a `childOrder` for the layers in its [slots](#slots). It
  orders them within each slot.
- `childOrder` is not a node field: the base design and component variants
  reorder `children` instead.

## Screen states

A screen's own design is its normal state. `states` says what it shows in others,
such as while its content loads, by name:

```json
"states": {
  "empty": {
    "when": "The search worked, and no room is free on the dates.",
    "announce": "{strings.no_rooms}",
    "overrides": { "rooms": { "visible": false }, "none": { "visible": true } }
  },
  "error": {
    "focus": "problem-title",
    "overrides": { "rooms": { "visible": false }, "problem": { "visible": true } }
  },
  "offline": { "when": "The device has no connection." },
  "signed-out": { "notNeeded": "Signing in is only asked for when booking." }
}
```

The suggested names are `loading`, `empty`, `error`, `partial` (some of the content
is there), `offline`, `no-permission` (signed in, but may not see this) and
`signed-out`. Any other name works too, and needs a `when`. `default` is the normal
design, so no entry can have that name.

| Field | Meaning |
| --- | --- |
| `when` | What causes the state, in a sentence. Needed unless the name is a suggested one with a design |
| `overrides` | Node id to the fields that change, with the rules a [breakpoint's](#breakpoints) `overrides` have, `childOrder` included |
| `screen` | Instead of `overrides`: the id of the screen shown in this state, when it looks completely different |
| `notNeeded` | Instead of everything else: why this screen never has the state |
| `announce` | What a screen reader announces when the state appears, without moving focus. Can refer to [strings](#strings-stringslanguagearb) |
| `focus` | The layer that gets focus when the state appears, which can be inside an instance (`retry/label`). Left out, focus stays where it is, so a state that hides the control that [shows](#behavior) it needs one |

So a state is designed (`overrides` or `screen`), described (only `when`), not needed,
or not mentioned.

- **One state is shown at a time.** If two can happen together and look different, that
  is a state of its own.
- **The state goes on top:** the base design, then the breakpoints up to the width, then
  the state. A layer the state hides stays hidden at every width. What the state doesn't
  change still follows the breakpoints.
- **Layers only a state shows** are in the screen's `children` with `visible: false`.
- **Modes and languages** are separate. A state is shown in any of them, and can't set a
  mode for the screen.
- **Every designed state is checked** at the base design and at every breakpoint, as the
  normal design is. Problems found only in a state carry its name (`"state": "error"`,
  `(state: error)` in text output).
- **Editing tools keep states in step.** Deleting a node also removes its overrides, its id
  from every `childOrder`, its [behavior](#behavior), and `focus` on it.

`when` and `notNeeded` are notes for the team, so they can't refer to strings.

## Behavior

`behavior` says what a screen's controls do, in words, for the people and agents who
build it. Screens never runs it.

```json
"behavior": {
  "notes": ["The whole page scrolls. Nothing sticks."],
  "layers": {
    "garden/choose": { "action": "Starts a booking for this room.", "goesTo": "booking" },
    "retry": { "action": "Fetches the rooms again.", "shows": "loading" }
  }
}
```

`notes` are about the whole screen. `layers` is keyed by node id, which can be inside an
instance (`garden/choose`), or a link in a text (`legal/terms`, see
[Links and styles in a text](#links-and-styles-in-a-text)):

| Field | Meaning |
| --- | --- |
| `action` | What happens when the control is used |
| `goesTo` | The id of the screen that opens |
| `shows` | The [state](#screen-states) this screen changes to, or `default` for its normal design |
| `rules` | What input is accepted, one rule in each entry |
| `notes` | Anything else, such as what animates |

A control has one result. There are no conditions, variables or timers: what needs them
belongs in the team's own spec, linked from a note.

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

A new screen takes the template's layers, fill, breakpoints, states and behavior, with the new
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
  tree is replaced by the prop's value. A name can have dots: `props.icon.size`
  is always the prop `icon.size`, in a reference or as the field of an edit.
- **Variants** are keyed by an enum prop. Each value lists node ids and the
  fields to override; nested objects such as `style` and `a11y` merge.
- **Code bindings** name the implementation per framework (`react`, `swiftui`,
  `vue`, `compose`, `web`). `props` maps Screens prop names to code prop names
  where they differ. With `codeRoot` set, `source` paths are checked to exist.

Inside a screen, nodes of an instance get ids of the form `instanceId/nodeId`.
The instance's `x`, `y`, `width`, `height`, `opacity`, `name`, `mirror`, `modes`
and `a11y` override the component root.

### Component states

`states` says how the component looks when it is hovered, focused, disabled and
so on:

```json
"states": {
  "hover":   { "overrides": { "box": { "stroke": "{color.text.primary}" } } },
  "invalid": {
    "announce": "{props.error}",
    "overrides": { "box": { "stroke": "{color.border.invalid}" }, "error": { "visible": true } }
  },
  "focus": {
    "overrides": { "box": { "outline": { "color": "{color.border.focus}", "offset": 2 } } },
    "variants": { "size": { "small": { "box": { "outline": { "offset": 1 } } } } }
  },
  "invalid+focus": { "overrides": { "box": { "outline": { "color": "{color.border.invalid}" } } } }
}
```

| Field | Meaning |
| --- | --- |
| `when` | What causes the state. Needed when its name isn't a suggested one |
| `announce` | What a screen reader announces when the state appears. Can refer to props and strings |
| `overrides` | Layers and the fields that change, whatever the variant, as in **Variants** above |
| `variants` | What a variant needs instead, keyed like the component's `variants`. Applied after `overrides` |

- **Names:** the suggested ones are `hover`, `pressed`, `selected`, `invalid`,
  `disabled` and `focus`. Others are allowed. A switch, checkbox, radio button or tab
  that is on is `selected`.
- **Order:** states apply after the component's variants, in the order above, and
  later ones win. Focus is last so that nothing hides it. Other states apply after
  `selected`, by name.
- **Several at once:** a name such as `invalid+focus`, with the states in that order,
  is a look for when both are on. Combinations apply after every single state, those
  with fewer states first.
- **Disabled** controls ignore `hover`, `pressed` and `invalid`. A combination that names
  `disabled`, such as `invalid+disabled`, still applies.
- **On an instance,** `"states": ["invalid", "focus"]` shows them, in any order. A
  [screen state](#screen-states) or breakpoint can override the list, such as a button
  that is `disabled` while the screen is `loading`.
- **In code,** a binding names the prop for a state the app sets: `"states": {
  "invalid": "isInvalid" }`. The platform sets `hover`, `pressed` and `focus`, so they have
  none.

### Slots

A slot is a place in a component for layers of the instance's own, like a named
slot on the web, `children` in React or `@ViewBuilder` content in SwiftUI. The
component says which of its frames take layers:

```json
"slots": {
  "actions": { "node": "actions", "description": "Buttons at the bottom", "allow": ["button"], "max": 2 }
}
```

| Field | Meaning |
| --- | --- |
| `node` | The frame in the component that the layers go in. It can be the root |
| `description` | What it is for |
| `allow` | Ids of the only components meant to go in it. Left out, any layer can |
| `max` | The most layers meant to go in it |

An instance puts layers there as its `children`, each with the name of its
`slot`:

```json
{
  "id": "plan", "type": "instance", "component": "card",
  "children": [
    { "id": "buy", "type": "instance", "slot": "actions", "component": "button", "props": { "label": "Buy" } }
  ]
}
```

- **They are layers of the screen**, with plain ids (`buy`, not `plan/buy`), so
  breakpoints, comments and every edit work on them as on any other layer. Where
  they go comes from the component: the slot's frame places them, with its auto
  layout if it has one.
- **Default content** is what the frame has in the component. It is shown until an
  instance puts a layer in that slot, and then all of it is replaced. A layer
  with `visible: false` counts, so hiding one does not bring the default back.
- **Order** is that of `children`, among the layers of the same slot.
- **Props** in a slot's layers (`"{props.label}"`) are those of the component the
  layer is written in, not of the one it is put in. So a component can put its
  own props, or a frame that is a slot of its own, in another component's slot.
- **Variants** change the component's own layers: the slot's frame and its default
  content, never what an instance puts there.
- **Modes** are inherited from where the layers are shown, so a component root
  with `modes` sets them for its slots too.
- **An empty slot** is an empty frame. It is laid out, takes up a gap in its
  parent's auto layout, and is not read by assistive technology unless it has a
  role of its own.
- **`allow` and `max` are guidance.** Going past them gives the warning
  `slot-limit`, so making them stricter never breaks a screen.
- **A slot that is renamed or removed** leaves the layers in the file. They are not
  shown, and each gives the error `unknown-slot` until it has another `slot` or is
  removed.
- Two slots can't share a frame, and one can't be in another's default content.

A code binding maps slots to code as it does props: `"slots": { "rows":
"children" }` names what takes the content where that is not the slot's name.

## Strings: `strings/<language>.arb`

Text that is translated, or used in several places, can be a string with an id.
A layer refers to it the way it refers to a token:

```json
{ "id": "title", "type": "text", "text": "{strings.settings_title}" }
```

Each language has one file, named after its language tag, such as `en.arb`,
`de.arb` or `pt-BR.arb`. The files are
[ARB](https://github.com/google/app-resource-bundle/wiki/ApplicationResourceBundleSpecification)
(Application Resource Bundle) as it stands, with no Screens extension. The
source language's file has the text the design shows:

```json
{
  "@@locale": "en",
  "settings_title": "Settings",
  "@settings_title": { "description": "Title of the settings screen" }
}
```

The others hold translations. `source_text` is the text each was made from:

```json
{
  "@@locale": "de",
  "settings_title": "Einstellungen",
  "@settings_title": { "source_text": "Settings" }
}
```

- **References** work in `text`, `a11y.label` and `a11y.hint`, in props and
  their defaults, and in variants and breakpoint overrides of these. One can sit
  inside other text, but a sentence built from parts is hard to translate, so
  give the whole sentence one id.
- **Text without a reference stays valid**, and a project needs no strings.
- **Ids** use letters, digits, `_`, `-` and `.`. Keep to letters, digits and `_`
  for tools that turn ids into code.
- **The source language** is `en`, or `sourceLocale` in `screens.json`. Its file
  has every string, and designs show it unless another language is asked for,
  which never changes a file.
- **An id with no string** in the source language is the error
  `unknown-string`, and the reference is shown as written.
- **Placeholders** such as `{name}` show the `example` their `placeholders`
  attribute gives, or stay as written without one.
- **Marks** for [links and styles](#links-and-styles-in-a-text), such as
  `<terms>…</terms>`, are part of the text. A translation without one that the
  source text has is the warning `span-untranslated`. The test languages keep
  them.
- **Plurals and other ICU syntax** are kept and shown as written, with the
  warning `string-unsupported`.
- **A regional language** such as `pt-BR` uses `pt` for what it leaves out, and
  one of the source language, such as `en-GB`, uses the source.
- **A string with no translation** falls back to the source text. It is the
  warning `string-untranslated`. One whose `source_text` is no longer the source
  text is `string-stale`; without `source_text` that can't be known. A
  translation of an id the source does not have is `string-extra`. Each is one
  warning per file, with a count.
- **Canonical form:** `@@` keys first, then the strings by id, each followed by
  its `@` attributes, so people adding strings rarely change the same lines.

### Right to left

A screen shown in a language written right to left, such as Arabic, Hebrew,
Persian or Urdu, is mirrored. The language decides, so nothing in a design says
so: one with `"sourceLocale": "ar"` is always right to left.

| Mirrored | Not mirrored |
| --- | --- |
| Auto layout: rows run from the right, and wrapped lines start there | `x` and `y`, outside auto layout and of `absolute` layers |
| `start` and `end`, in `layout.align`, `layout.justify` and `style.align` | Images and paths, without `mirror` |
| `padding.left` and `padding.right`: `left` is the side lines start from | Numbers inside the text |

- `padding.left` is SwiftUI's `.leading` and CSS's `padding-inline-start`, not
  CSS's `padding-left`.
- The order of layers, and so the reading order, does not change.
- Text with no translation is laid out right to left too, so its last full stop
  is on the left, as it would be in an app.

Icons that point somewhere, such as a back arrow, should turn around too, while
logos, photos and most other icons should not. Only the design can tell, so it
says so with `mirror`:

```json
{ "id": "back", "type": "path", "mirror": true, "d": "M8 0 L0 8 L8 16", "stroke": "{color.text.primary}", "strokeWidth": 2 }
```

- The layer keeps its box, and its drawing is flipped left to right in it. In
  left-to-right languages `mirror` changes nothing.
- On a frame or an instance, every path and image in it is flipped, and layers
  that auto layout doesn't place have `x` from the right edge instead of the
  left. So an icon made of several layers turns around as one. Text moves with
  the rest but is never flipped.
- `"mirror": false` on a layer inside keeps its drawing as it is, such as a logo
  in a mirrored frame. On an instance, it undoes the component's.
- It can be set at a breakpoint like any other field.
- In code this is `flipsForRightToLeftLayoutDirection` in SwiftUI, `autoMirrored`
  in Android and Compose, and `transform: scaleX(-1)` under `:dir(rtl)` in CSS.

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
| `order` | Reading and focus order; lower first. Unordered nodes follow layer order, after ordered ones. Prefer putting the layers in the right order, and see [Reading order at breakpoints](#reading-order-at-breakpoints) |

Like a rect, a path is decoration and is not announced until it has a `role`.
Give one that means something `role: "image"` and a `label`.

A [link in a text](#links-and-styles-in-a-text) is read right after its text, as a link
of its own. It needs words, for its name, but no minimum size, as WCAG 2.5.8 exempts links
in a sentence.

Layers in a [slot](#slots) are read where they appear in the component, and get
the same checks as any other layer.

`screens a11y <screen>` prints the reading order a screen reader would follow.
`screens validate` runs these checks:

| Code | Check | Standard |
| --- | --- | --- |
| `a11y-contrast` | Text contrast against everything painted behind it, for each look a text has. What a frame [crops](#nodes) doesn't count | WCAG 1.4.3 (AA 4.5:1, large 3:1) / 1.4.6 (AAA 7:1, 4.5:1) |
| `a11y-contrast-unknown` | Text over an image, which needs a manual check | WCAG 1.4.3 |
| `a11y-focus-visible` | Warning: a component with an interactive role looks the same with `focus` as without | WCAG 2.4.7 |
| `a11y-focus-contrast` | Warning: an `outline` shown for `focus` has less than 3:1 contrast with what is around it | WCAG 1.4.11 |
| `a11y-border-contrast` | Warning: a border whose color changes for `invalid` has less than 3:1 contrast with both sides | WCAG 1.4.11 |
| `a11y-link-color` | Warning: a link in a text differs from the words around it only by color | WCAG 1.4.1 |
| `a11y-link-nested` | Warning: a link in the text of a control, such as a button, which can't be reached on its own | WCAG 4.1.2 |
| `a11y-color-only` | Warning: a component's `selected` or `invalid` changes nothing but colors and opacity | WCAG 1.4.1 |
| `a11y-selected` | Warning: a switch, checkbox, radio button or tab has a state such as `on` or `checked` and no `selected`, so a screen reader doesn't say that it is on | WCAG 4.1.2 |
| `a11y-image-label` | Images need a label, their own or their [token's](#images), or `hidden: true` | WCAG 1.1.1 |
| `a11y-name` | Interactive roles need an accessible name | WCAG 4.1.2 |
| `a11y-target-size` | Error under 24×24pt; warning under `minTouchTarget` | WCAG 2.5.8, Apple HIG |
| `a11y-font-size` | Text smaller than `minFontSize` | Readability |
| `a11y-text-scale` | Warning: text is cut off, or larger than its box, when all text is shown at 200%. See [Text that does not fit](#text-that-does-not-fit) | WCAG 1.4.4 |
| `a11y-no-heading`, `a11y-heading-order`, `a11y-heading-level` | Heading structure | WCAG 1.3.1, 2.4.6 |
| `a11y-reading-order` | Warning: layers reordered at a breakpoint or in a state are read in another order than shown, because of an `order` set for a narrower layout or the normal design | WCAG 1.3.2, 2.4.3 |
| `a11y-state-silent` | Warning: a designed [state](#screen-states) has neither `announce` nor `focus`, so someone using a screen reader may not learn that the screen changed | WCAG 4.1.3 |
| `a11y-state-focus-lost` | Warning: a control's [behavior](#behavior) shows a state that hides that control and has no `focus`, so someone using a keyboard or screen reader loses their place | WCAG 2.4.3 |

Each look in a component's [`states`](#component-states) gets these checks too, in every
variant and mode, on the background of the first screen. A problem names the `state`, and is
reported in the component's file unless the normal design has it as well. The contrast of
text in a `disabled` component isn't checked, as WCAG exempts it. A library's components are
checked in the library.

A screen reader says that a control is `disabled`, `selected` or `invalid`, so `screens a11y`
lists the `states` of each control, apart from `hover`, `pressed` and `focus`.

### Reading order at breakpoints

VoiceOver and keyboard focus follow the order of the layers at the breakpoint
shown, so `childOrder` changes what is seen and what is read together. Wrapping
never changes the reading order.

An explicit `a11y.order` still wins. One set in the base design was chosen for
the base order, so where a breakpoint reorders the same layers it can make them
read differently than they look. `a11y-reading-order` warns about that. Fix it
by removing `a11y.order`, or set `a11y.order` at that breakpoint to say what the
reading order there should be.

In code, move the elements in the source (or render them in another order at
that size). CSS `order` and `row-reverse` only move them on screen, and leave
focus and screen readers in the old order.

## Diagnostics

Every problem has a stable `code`, a `severity`, the `file` and the `node`.
Breakpoint codes: `unknown-breakpoint` (not in the design system),
`breakpoint-node` (override for a node that does not exist), `breakpoint-field`
(`id`, `type`, `slot` or `children` overridden), `breakpoint-token` (a breakpoint token
that is not a dimension), `breakpoint-order` (a `childOrder` that is not a list
of ids; a warning when it lists an id that is not a child, or lists one twice), and the warnings `breakpoint-width` (frame
narrower than where the breakpoint starts) and `breakpoint-base` (base design as
wide as a breakpoint it uses).
State codes: `state-name` (a state called `default`), `state-when` (no `when` where one
is needed), `state-fields` (`notNeeded` with other fields or no reason, or both
`overrides` and `screen`), `state-screen` (`screen` names no other screen),
`state-node`, `state-field` and `state-order` (as for breakpoints), `state-focus` (`focus`
on a layer that does not exist; a warning when the state hides it), and the warning
`state-missing` (a state in `rules.requiredStates` with no design and no `notNeeded`).
Behavior codes: `behavior-node` (a layer that does not exist), `behavior-screen`
(`goesTo` an unknown screen) and `behavior-state` (`shows` a state the screen does not
have, or says it does not need).
Component state codes: `state-name` (also a combination whose states are unknown or out of
order), `state-when` (also a state that says nothing), `state-node` and `state-field` as above, and
`unknown-state` (an instance shows a state its component does not have; a warning when it is a
suggested one).
Mode codes: `resolver` (the resolver file cannot be read as written;
a warning when it has a modifier that is not in `resolutionOrder`),
`unknown-collection`, `unknown-mode`, `mode-type`, `mode-breakpoint`, and the
warnings `mode-missing`, `mode-scope` and `token-unlisted`.
View codes: `view-duplicate` (two production screens for one platform of a view), and the
warnings `view` (`view` or `platform` without the other, or in an exploration that has
them from the screen it explores) and `platform-mode` (the screen uses another mode of the
`platform` collection than its platform's). See
[One view on several platforms](#one-view-on-several-platforms).
Library codes: `library-missing` (the [library](#libraries)'s folder is not
there, or has no design system in it) and `library` (a path that can't be used,
more than one library, or a second resolver file).
Scope code: the warning `token-scope` (a token used in a field its scopes
leave out, or a scope name no field has).
Token value codes, both warnings: `token-value` (tokens with a value for each mode in
one `$value`, once for each file) and `token-motion` (a [motion](#motion) token whose
value can't be used, or that refers to a token of the wrong type).
String codes: `string-file` (a string file, or an entry in it, that can't be
used, or no file for the source language), `unknown-string` (a reference to a
string the source language does not have), and the warnings `string-locale`
(`@@locale` is not the language in the file's name), `string-untranslated`,
`string-stale`, `string-extra` and `string-unsupported`.
Image codes, all warnings: `image-missing` (an image's file is not in the project),
`image-unreadable` (a Lottie file that can't be read) and `image-unsupported` (a kind
of file that can't be shown yet: SVG, WebP, Rive or video; the message says what to
use instead).
Font code: the warning `font-missing` (a font that is neither in `assets/` nor
installed on this computer, so the result depends on where the check runs).
Text codes, all warnings: `text-clipped`, `text-overflow`, `text-broken-word`
and `screen-overflow`. See [Text that does not fit](#text-that-does-not-fit).
Layout code: the warning `fixed-layout`. See [Layers placed by hand](#layers-placed-by-hand).
Codes for [parts of a text](#links-and-styles-in-a-text): `span-mark` (a mark with no
other end), and the warnings `span-unused` (a name in `spans` that the text has no mark
for) and `span-untranslated` (a translation without a mark that the source text has).
Slot codes: `slot` (a component's slot that is not at a frame of its own),
`unknown-slot` (a layer in a slot its component does not have), and the warning
`slot-limit` (more layers, or others, than the slot is meant for).
Other codes: `layout`, `parse`, `format-version`, `file-name`, `duplicate-id`, `bad-id`,
`missing-field`, `children`, `bad-value`, `bad-field`, `token`, `token-file`,
`raw-value`, `unknown-component`, `unknown-prop`, `missing-prop`, `bad-prop`,
`variant`, `component`, `component-depth`, `code-binding`, `code-source`,
`comment-node`, `explores` (in an exploration, a warning: it names a screen that
is not in production; in a production screen, an error), `screen-order` (a
warning: `screens` lists an id that is not a production screen, or lists one twice), and the
warnings `section-screen` and `section-note` (see
[Sections](#sections-sectionsidjson)).

### Text that does not fit

| Code | Warns when |
| --- | --- |
| `text-clipped` | Letters are past the top or a side of the screen, or outside a frame around them that clips |
| `text-overflow` | The lines of the text are taller, or wider, than its own box |
| `text-broken-word` | A word is split across lines because its box is too narrow for it |
| `screen-overflow` | Text goes past the bottom of the screen. Given once for the screen, with the height that shows all of it |

- They are checked in the base design, at every breakpoint and in every mode. One
  found in the base design is not repeated for a breakpoint, even if the sizes
  in its message differ there.
- They are also checked in every language with a file in `strings/`, in the base
  design and at every breakpoint, in the modes the screen is set to. What the
  source language has too is reported for it alone. The rest carries its
  `locale`, and is reported for `de` alone when `de-AT` falls back to it and has
  it too. The test languages are not checked.
- A long page needs a `height` that holds it, as there is no scrolling and
  renders and exports end at the bottom edge. `screen-overflow` names the texts
  the edge cuts through, or else the first one below it, which is also its
  `node`. When it is found at several breakpoints and not in the base design,
  only the narrowest is reported. A clipping frame that covers the screen and
  ends with it counts as the screen. Any other clipping frame gives
  `text-clipped` for each text.
- One cause gives one warning, the one closest to the fix. When a broken word is
  all that makes a text too tall, only `text-broken-word` is given. When text
  is cut off only where it leaves its own box, only `text-overflow` is, and its
  message says that part is cut off.
- Each layout and state is checked once more with its text at 200%, in the
  source language and the modes the screen is set to. What `text-clipped` or
  `text-overflow` finds only then is reported as `a11y-text-scale`, once for
  each layer. Text past the bottom of the screen isn't, as the page scrolls, nor
  is a split word, which can still be read. To fix one, let the text wrap and
  give its frame a `hug` height with padding instead of a fixed one.
- Less than 1 point too much is ignored, as sizes are rounded.
- Layers that are not drawn (`visible: false`, or an opacity of 0) are skipped.
  Those with `a11y.hidden` are checked, as people see them.
- A frame's rounded corners are not taken into account.
- Text is measured with real fonts, as the app, the CLI and the MCP server do.
  The core's own estimate of text widths (`EstimateMeasurer`) is too rough, so
  with it these warnings are never given. When `font-missing` is given too,
  they are about the font shown in its place.

### Layers placed by hand

The warning `fixed-layout` is for a frame without `layout`, or the screen itself,
whose layers are placed by `x` and `y` though they fit in a row, a column, or
rows and columns. They look right, but none makes room when another changes size.

- Only screens with `code.source` are checked, as those stand for something that is
  built. Placing layers freely is fine in a sketch.
- Layers that overlap by more than 1 point are meant to be placed. Lines as thin
  as that don't count, nor does one layer behind all the others.
- Frames of only shapes and paths are drawings, such as an icon, and aren't
  checked. Nor is anything in a frame with the role `image`, or a screen with
  shapes beside its one other layer.
- Only the base design is checked, and not the layers inside components.

## Planned for v0.x

- Min/max sizes and anchoring to the parent's edges.
- An editor for collections, and for token scopes.
- Shadows, gradients, borders and blur as DTCG composite tokens.
- Rive and video files, and transitions between screens and states.
- Dynamic Type previews.
