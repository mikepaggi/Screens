# `screens` CLI reference

The `screens` command works on a project folder (the one holding
`screens.json`). It is the same core the Mac app and the MCP server use, so the
CLI's checks match what the canvas and agents see.

Install it from a checkout with `cargo install --path crates/screens-cli`, or
run it in place with `cargo run -p screens-cli -- <command>`.

## Global options

| Option | Meaning |
| --- | --- |
| `-C, --project <dir>` | Project folder. Default: the current folder. |
| `--json` | Print machine-readable JSON instead of text. Errors print as `{"error": "..."}`. Indented in a terminal, and on one line when piped or written to a file, which costs agents fewer tokens; pipe it to `jq` to indent it. |
| `-h, --help` | Help for any command. |
| `-V, --version` | Version. |

## Exit codes

| Code | Meaning |
| --- | --- |
| `0` | Success |
| `1` | The command ran and found errors (`validate`, `a11y`, `promote --check`), `fmt --check` found files to format, or you answered no to `mcp setup --write` |
| `2` | The command could not run: no project, unknown screen, unreadable file... |

Warnings never change the exit code.

## Commands

### `init [<dir>] [--name <name>] [--from <folder>]`

Creates a project with starter tokens, three components (button, navigation bar, list row) and three screens (home, settings, what's new), all built with auto layout.
The name defaults to the folder name without `.screens`.

The folder can be new or already have other files in it. If it has a
`screens.json` or a project folder such as `screens` or `tokens`, even an empty
one, `init` lists what is there, writes nothing and exits `2`.

Outside a git repository the project gets a local one of its own, with nothing
committed yet. With `--json`, `localHistory` says whether it did.
If a service such as iCloud Drive syncs the folder, `init` warns that it can
damage the history (`synced` in the JSON names the service).

```sh
screens init demo.screens --name Demo
```

With `--from`, it looks for an app and its design tokens in a folder and makes
the project suggested for them, as New Project in the Mac app does. It never asks
anything: what you don't give as an option is suggested. See it first with
`--suggest`, which writes nothing.

```sh
screens init --from apps/web --suggest
screens init --from apps/web --platform ios,web
```

| Option | Meaning |
| --- | --- |
| `--from <folder>` | The folder to look in. Nothing outside it is read. The other options need it. |
| `--suggest` | Only show what was found, and what would be created and why |
| `<dir>` | The project's folder, which also names it unless `--name` does. Default: `<name>.screens` at the top of the git repository around `--from`, or in that folder outside one |
| `--app <file>` | An app the project is for, by the file it was found in. Repeat for several. Default: all of them |
| `--platform <list>` | `ios`, `ipados`, `android`, `macos` or `web`, the one to design first in front. Default: those of the apps |
| `--tokens <source>` | `import` the app's, use the `starter` ones, or `none`. Default: `import` when the app has some, or else `starter` |
| `--token-file <file>` | A token file to import, as `--suggest` names it, or any other JSON or CSS file in the folder, by its path from there. Repeat for several. A dark theme's file becomes a mode when its light one is given too |
| `--start <content>` | `starter` screens, a `form`, a `list` or `blank`. All but `blank` need the starter tokens |
| `--no-code-link` | Leave out `codeRoot`, which is otherwise set when an app was found |

It recognizes these apps:

| Found | Platforms |
| --- | --- |
| `package.json` with a web framework | Web |
| `package.json` with `react-native` or `expo` | iOS and Android, and web with `react-native-web` or `react-dom` |
| `pubspec.yaml` with Flutter | iOS and Android, and web or macOS when the app has a project for them |
| An Xcode project, or a `Package.swift` that names its platforms | iOS, iPadOS or macOS |
| `build.gradle` or `build.gradle.kts` with an Android plugin, or an `AndroidManifest.xml` with a launcher activity | Android |

A React Native or Flutter app and the native projects in its `ios`, `android`,
`macos` and `web` folders count as one app, and so do an Android app and the
library modules built with it.

It finds tokens in `*.tokens.json` files, in CSS, and in other JSON files that look
like they have some: those in a folder such as `tokens` or `design-tokens`, or with a
word such as `tokens`, `colors`, `theme`, `typography`, `spacing`, `primitives` or
`semantic` in their name. Such a file only counts if it has DTCG tokens or is mostly
tokens in Style Dictionary's older format, so other files with those names are never
suggested. Folders for tests are left out. Name any other file with `--token-file`.

The files that belong together are imported together: the best one, those beside it
with other tokens, and any with the tokens these refer to. Unless they are all
`*.tokens.json` files, which stay apart, they are saved as one,
`tokens/tokens.tokens.json`. A token that refers to one that isn't in any of them, or
to itself, is left out, with the reason.

Of files with the same tokens, such as those of several brands, one is imported. To
use another, name its files. Of files for a platform, such as `platform-ios`, the one
for the platform to design first is used. A JSON file for the dark theme comes along and becomes the dark mode, as with
[`tokens import --dark`](#tokens-import-file---dark-file---name-name---check----overwrite).
It is recognized by its name: `theme-dark` goes with `theme-light` or `theme`,
`dark/colors` with `light/colors`, and a file called just `dark` with the one beside
it that has the most of its tokens. Other themes, such as `dark-high-contrast`, are
left out. `--suggest` says which file is the dark theme of which.

When there are no tokens to import, it says which files look like they have some:
Xcode color sets, Android `values` XML, Sass variables, and theme files in
JavaScript, TypeScript, Swift or Kotlin. It goes by their names and doesn't read
them, so it can be wrong. [Bringing in a design system's
tokens](importing-tokens.md) says what to do.

A platform only sets sizes, not native components. `android` is for phones and
tablets: the first screen is 412 × 915, wider layouts start at 600 and 840, where
Android's [medium and expanded window size
classes](https://developer.android.com/develop/ui/compose/layouts/adaptive/use-window-size-classes)
do, and the smallest touch target is the 48 dp that [Android's accessibility
guidelines](https://developer.android.com/guide/topics/ui/accessibility/apps)
recommend. A project for several platforms gets the largest target any of them
recommends.

With `--json`, `--suggest` prints `found` and `suggestion`, and creating prints
`created`, the `screen` to open first, the `setup`, what an import `skipped`,
`diagnostics` and `localHistory`. An answer that can't be used exits `2` and
names its option.

### `validate`

Checks every file against the format, the design system and accessibility
rules, and prints each diagnostic with its stable code. Exits `1` on any error.
Use it in CI. It also warns about [text that does not
fit](../spec/format-v0.md#text-that-does-not-fit), in every language that has a
string file. One that the source language doesn't have too carries its language,
shown as `(language: de)` and `"locale": "de"` in JSON. More languages take
longer, as every screen is laid out again in each.

Text that is cut off only when someone has their device show it at 200% gives
the warning `a11y-text-scale`. To see it, use `render --text-scale 2`.

JSON: `{"ok", "errors", "warnings", "diagnostics": [...]}`.

### `a11y <screen> [-b <breakpoint>] [--state <state>] [-m <collection>=<mode>] [-l <language>]`

Prints what a screen reader announces on the screen, in order, with each
element's role and name, then the screen's accessibility problems. Exits `1` on
any error.

With `--state`, it first says what is announced and where focus goes when that
[state](../spec/format-v0.md#screen-states) appears.

A control that is disabled, selected or invalid says so after its role, such as
`[button, disabled]`.

In another language (`-l`), a name with no translation is followed by the
language it is in, such as `(en)`.

JSON: `{"readingOrder": [...], "diagnostics": [...]}`. With `-l`, each element
has the `lang` of its name. A control in a [component
state](../spec/format-v0.md#component-states) has its `states` and what they `announce`. With `--state`, `arrival` has the `state`, `announce`? and
`focus`? (`node`, and the `role` and `name` read there), or, when the state hides the
controls that lead to it and has no `focus`, the ids of those it `loses`.

### `render <screen> [-b <breakpoint>] [--state <state>] [-m <collection>=<mode>] [-l <language>] [--text-scale <n>] [-o <file>] [--scale <n>]`

Renders the screen to PNG with the CPU renderer. The default file is
`<screen>.png`, or `<screen>@<breakpoint>.png` at a breakpoint, with `+<state>`, the
language, any modes and the text scale before the extension
(`home@md.de.dark.text-200.png`). `--scale`, the pixels per point, defaults to `2`.

`--state` shows one of the screen's [states](../spec/format-v0.md#screen-states), such
as `error`, on top of the breakpoint. It works the same on `inspect`, `a11y` and
`svg export`. A state that shows another screen, or has no design yet, is an error.

`-m` (`--mode`) shows the screen in a token mode, such as `-m color-mode=dark`,
in place of the one it is set to. Repeat it for more collections. It changes no
file, and works the same on `export`, `inspect`, `a11y` and `tokens list`. Frames that
set a mode themselves keep it. To save a mode, use [`set-mode`](#set-mode-screen-collection-mode---node-id--b-breakpoint----state-state---force).

`-l` (`--locale`) shows the screen in another of the project's
[languages](../spec/format-v0.md#strings-stringslanguagearb), such as `-l de`.
It changes no file, and works the same on `export`, `inspect` and `a11y`. Text
with no translation stays in the source language. Languages written right to
left, such as Arabic, [mirror the layout](../spec/format-v0.md#right-to-left).

`-l ar-XB` is a test language that shows the source text as it is, laid out
right to left, to check the layout before there is a translation.

`-l en-XA` is a test language that needs no translations. It is made from the
source text, accented, in brackets and longer, so you can still read it and see
what a translation would break:

- Text without accents is not a string yet, so nobody can translate it. Until a
  project has string files, all its text is changed.
- A missing bracket means text is cut off.
- Short text grows most, as it does in translation.

`--text-scale` shows all text larger, as for someone who set their device to
larger text: `--text-scale 2` is 200%, the size WCAG 1.4.4 asks designs to
work at. It takes 0.5 to 4, rounded to a whole percent, changes no file, and works
the same on `export`. The screen is laid out again with the larger text:

- Every text grows by the same factor, in components too. iOS and Android
  enlarge headings less than body text; this doesn't imitate that.
- Line heights are multiples of the font size, so they grow with it.
- Layers that hug or fill make room, and push what follows. Text wraps in the
  width it has.
- Everything with a size of its own keeps it: fixed widths and heights,
  spacing, icons, images, and the screen. The breakpoint shown stays too.
- [Text that does not fit](../spec/format-v0.md#text-that-does-not-fit) then is
  reported, with the codes `validate` uses. That includes text pushed past the
  bottom of the screen, which the image cuts off.

JSON: `{"written": "<file>", "diagnostics": [...]}`.

### `export [<screen>...] [-o <dir>] [--scale <n>] [--base-only] [--state <state> | --all-states] [-m <collection>=<mode>] [--all-modes] [-l <language> | --all-locales] [--text-scale <n>] [--add-text-scale <n>] [--a11y]`

Exports screenshots for review and handoff: every production screen (or the ones
named, in that order, which can be explorations) at its base design and at each breakpoint it defines, narrowest
first. Files are `<screen>.png` and `<screen>@<breakpoint>.png` in `<dir>`
(default `screenshots`), plus `index.json`, which lists each image with its
screen, breakpoint and size in points. `--scale` defaults to `2`;
`--base-only` skips breakpoints.

For [states](../spec/format-v0.md#screen-states):

- `--all-states` adds an image of each layout for every state the screen has a design
  for: `home.png`, `home+error.png`, `home@md.png`, `home@md+error.png`. Each is a layout
  of its own, so the options below add their images to it too. A state that shows
  another screen is left to that screen's images.
- `--state error` shows that state in place of the normal design. Without screens
  named, it exports only those that have a design for it.

Images show the modes each screen is set to. Two options change that, and can
be used together:

- `-m` (`--mode`) shows every image in a token mode, as on `render`. The mode
  goes in the file name: `home@md.dark.png`.
- `--all-modes` adds an image of each layout for every other mode, **one
  collection at a time**, with the other collections as they were. With color
  mode (light, dark) and density (comfortable, compact), that is `home.png`,
  `home.dark.png` and `home.compact.png`. `home.png` is already light and
  comfortable, so those get no file of their own; for a screen set to dark,
  the second would be `home.light.png`.

Each layout therefore takes one image, plus one less than the number of modes
in each collection, where every combination would multiply. A collection given
with `-m` stays in that mode, so `-m color-mode=dark --all-modes` writes
`home.dark.png` and `home.dark.compact.png`. The collection picked by width is
not varied; its modes show at the breakpoints. Frames that set a mode
themselves keep it.

A mode name that two collections share, `a11y`, or a language or text scale
(`text-200`) in the export, gets its collection in front: `home.contrast-high.png`. Characters that would confuse a file name,
such as `.` and `/`, become `-`. Use `modes` in `index.json`, not the file
name, to tell what an image shows.

For languages:

- `-l` (`--locale`) shows every image in one, as on `render`:
  `home@md.de.png`.
- `--all-locales` adds an image of each layout for every other language with a
  string file, in the modes shown: `home.png`, `home.de.png`. It does not
  multiply with `--all-modes`, and leaves out `en-XA` and `ar-XB`.

For large text, with sizes and layout as on
[`render`](#render-screen--b-breakpoint---state-state--m-collectionmode--l-language---text-scale-n--o-file---scale-n):

- `--add-text-scale 2` adds an image of each layout with its text at 200%, in
  the modes and language shown: `home.png`, `home.text-200.png`. Repeat it for
  more sizes. It does not multiply with `--all-modes` or `--all-locales`, so
  all three together give `home.png`, `home.dark.png`, `home.de.png` and
  `home.text-200.png`.
- `--text-scale 2` shows every image that way: `home@md.dark.text-200.png`.
  Use it with `--all-modes` or `--all-locales` to see each mode or language in
  large text.

The text that does not fit at that size is in the image's `diagnostics`. At
the designed size, `validate` reports it.

`--a11y` adds an accessibility review copy of each layout:

- `<name>.a11y.png`: the screen with every element a screen reader announces
  outlined and numbered in reading order (1 is read first).
- `<name>.a11y.md`: the annotated image, a table of what is announced at each
  number (role, name, hint, layer), and the screen's accessibility issues, such
  as contrast, in the modes shown. For large text it also lists the text that
  does not fit, and in a state what is announced and where focus goes when it
  appears. Contrast and the smallest text size are judged by the size in
  the design, so larger text hides no issue.

JSON: the contents of `index.json`, `{"dir": ..., "scale": ..., "images": [...]}`.
Each image has `screen`, `name`, `breakpoint`?, `state`?, `modes`? (the mode of every
collection, with `-m` or `--all-modes`), `locale`? (with `-l` or `--all-locales`),
`textScale`? (with `--text-scale` or `--add-text-scale`), `width`, `height`, `image`,
`diagnostics`?, and with `--a11y`, `a11y: {image, notes, arrival?, readingOrder, issues}`.

### `inspect <screen> [-b <breakpoint>] [--state <state>] [-m <collection>=<mode>] [-l <language>] [--node <id>] [--depth <n>]`

Prints the screen fully resolved: absolute positions and sizes after auto
layout, token values and expanded component instances. Always JSON:
`{"screen": {...}, "states": {...}, "diagnostics": [...]}`. `states` says how far
each [state](../spec/format-v0.md#screen-states) has got: `designed`, `described` (only
when it happens), `notNeeded` or `notMentioned`. Useful for agents and for generating
code.

With `-l`, the screen has its `locale`, and a layer whose text has no
translation has the `lang` it is in.

For part of a large screen, `--node` prints one layer with what is inside it and
the diagnostics about them, and `--depth` only that many levels of layers below
it, or below the screen. The screen is then marked `"partial": true`, and a
layer whose children are left out has `childCount` instead of `children`.

```sh
screens inspect home --depth 2          # an overview
screens inspect home --node card        # one layer, where it is on the screen
```

### `breakpoints`

Lists the design system's breakpoints (from `breakpoint.*` dimension tokens, or
the group named in the manifest's `breakpoints` field), where each starts, and
the screens that use it. When the design system has none, the defaults are
listed and marked as such.

JSON: `{"breakpoints": [{"name", "token", "minWidth", "description",
"default", "screens"}], "diagnostics": [...]}`.

### `add-platform <platform> [--check] [--only <change>]`

Gives the design system what another platform needs, such as when an iPhone app
gets a Mac or Android version: `ios`, `ipados`, `android`, `macos` or `web`, with
the same values as [`init --from`](#init-dir---name-name---from-folder).

```sh
screens add-platform android --check
screens add-platform android --only breakpoint.md --only breakpoint.lg
```

It adds breakpoints, as tokens, and raises `rules.minTouchTarget`. `--check`
shows the changes, each with the name `--only` takes, and the screens with
controls that a larger target adds warnings to, and writes nothing. When nothing
needs to change it says so.

It never lowers or removes a value you set, and changes no screen:

- A breakpoint with the same name or the same width stays, and a note says what
  the platform suggests.
- Breakpoints no wider than the narrowest screen in `screens/` are left out,
  since a base design is the narrowest layout.
- A project without breakpoint tokens uses the built-in ones, which its first
  token replaces. Those a screen or template uses are written as tokens too; a
  note names the ones that go away.

JSON: `{"platform", "label", "changes": [{"id", "message", "from", "to",
"included"}], "notes": [...], "problems": [{"file", "name", "screen",
"diagnostics"}]}`, and `applied` without `--check`.

### `library attach <folder> [--check | --force]`

Uses the design system in another folder: its tokens, components, images and
fonts. See [Libraries](../spec/format-v0.md#libraries).

```sh
screens library attach ../acme-design-system --check
screens library attach ../acme-design-system
# ../acme-design-system has 84 tokens and 6 components.
# Attached ../acme-design-system.
```

The folder is given from where you run it, and `screens.json` gets it relative
to the project. It is read where it is and never changed. It replaces the library
the project uses now, if any.

It first shows how many tokens and components the project gains, how many of the
tokens it has its own value for, and the errors that would be new, such as a
component both have. With errors it writes nothing and exits `1`, unless you
pass `--force`. `--check` never writes, and exits `1` for errors too.

JSON: `{"path", "replaces", "tokens", "components": [...], "collections": [...],
"overrides": [...], "problems": [...], "applied"}`. `path` is null for `detach`.

To update a library that projects use, follow [this
walkthrough](../examples/shared-library/README.md).

### `library detach [--check | --force]`

Stops using the library, and leaves its folder as it is. Whatever uses its tokens
or components then has errors, which it lists in the same way, so it needs
`--force` unless nothing does.

### `modes`

Lists the design system's token collections, such as color mode or density,
their modes, and the screens that set one. See
[Collections and modes](../spec/format-v0.md#collections-and-modes).

JSON: `{"collections": [{"name", "description"?, "modes", "default",
"byWidth"?, "screens": {"<screen>": "<mode>"}}], "resolver"}`.

### `list`

Lists screens with the view and platform each is for, explorations with the final screen each one explores, sections
with their screens and notes, and components with their code bindings and
[slots](../spec/format-v0.md#slots).

JSON: `{"name", "screens": [...], "explorations": [...], "sections": [...], "components": [...]}`.
A screen or exploration that is a version of a
[view for several platforms](../spec/format-v0.md#one-view-on-several-platforms) has
its `view` and `platform`. Screens and sections are in the order they are shown. Each section has its `id`,
`name`, `file`, `screens`, `columns` and `notes`.

### `explore <screen> <id> [--name <name>]`

Copies a screen to `explorations/<id>.json`, to try an idea without changing the
production screen, which stays the final version. Raw values are warnings there.
Comments and the link to code are not copied.

```sh
screens explore checkout checkout-b --name "Checkout B"
```

### `promote <exploration> [--as-new] [--check]`

Makes an exploration the production version. It replaces the screen it explores,
which keeps its id, name, description, code link and comments. With `--as-new`,
or when it explores none, it becomes a screen of its own. The exploration's file
is removed.

It is refused while it breaks any production rule, such as a raw value or low
contrast in dark mode. There is no `--force`. `--check` changes nothing: it lists
what to fix, and exits with `1` if there is anything that stops it. It also says
when the screen it would replace was changed after the copy was made, as
replacing it drops those changes.

```sh
screens promote checkout-b --check
screens promote checkout-b
```

JSON: `{"screen", "file", "replaced", "diagnostics", "area"}`, or with `--check`
`{"screen", "replaces", "replacedChanged", "ready", "diagnostics"}`.

### `delete <screen|component|token> <id>...`

Deletes screens, components or tokens. Refused while anything else uses one, naming what
does; those given together can use each other. A token goes from every mode, and a screen
also leaves its section and the screen order. A library's own can't be deleted.

```sh
screens delete screen home-b home-c
screens delete component badge
screens delete token color.note.surface color.note.text
```

### `sections new <name> [<screen>...] [--id <id>] [--columns <n>]`

Groups screens in a [section](../spec/format-v0.md#sections-sectionsidjson), such as
the steps of a flow. The id comes from the name when left out. Screens are shown in
the project's screen order, `--columns` to a row. A screen is in one section at
most, so it leaves any it was in. Grouping changes no screen and no rule.

```sh
screens sections new "Onboarding flow" welcome sign-up verify
screens sections note onboarding-flow goal "Three steps at most" --after welcome
```

The JSON of `new`, `set`, `note`, `add-note`, `place` and `move` is
`{"section", "diagnostics"}`.
`screens list` shows every section.

### `sections set <section> [--name <name>] [--add <screen>]... [--remove <screen>]... [--columns <n> | --auto-columns]`

Changes only what is given. A note after a screen that is removed goes after the
screen before it. `--auto-columns` leaves the screens in a row to the app.

### `sections note <section> <note> [<text>] [--after <screen> | --first] [--remove]`

Adds or changes the note with the id `<note>`. It is read after the screen in
`--after`; a new one without it comes before the first screen. Leave the text out to
only move a note. `--remove` deletes it.

### `sections add-note <section> <text> [--after <screen>]`

Adds a note and picks its id: `note`, then `note-2` and so on. It is read after the
screen in `--after`, or before the first screen without it.

### `sections place <screen> <index> (--section <section> | --no-section)`

Puts a screen in a section, out of any other, and at `<index>` (0 is first) among the
production screens there, as one edit. With `--no-section` it leaves its section, and
`<index>` counts the screens in no section and the sections, each as one place. An
exploration has no order, so only its section changes.

```sh
screens sections place verify 1 --section onboarding-flow
```

With `--no-section` the JSON is `{"section": null}`.

### `sections move <section> <index>`

Moves the section's production screens together in the project's screen order (`screens`
in `screens.json`), the first of them to `<index>` among the other screens.

### `sections remove <section>`

Deletes a section and its notes. Its screens stay. JSON: `{"removed"}`.

### `app-screens [--from <folder>]`

Lists the screens of the app the project is for, and which of them the project
has. It looks in the project's `codeRoot`, or without a project in the folder
given with `--from`. It writes nothing and runs nothing.

```sh
screens app-screens
# shop (Next.js, package.json): 3 screens, 1 in the project
#   /  Home  app/page.tsx, in the project as home
#   /cart  Cart  app/cart/page.tsx
#   /orders/[id]  Orders / [id]  app/orders/[id]/page.tsx, needs a value for id
```

JSON: `{"root", "apps": [{"file", "folder", "name"?, "madeWith", "covered", "web",
"guessed"?, "note"?, "screens": [{"name", "route", "source", "opensAs"?, "needs"?,
"screen"?}]}], "skipped": [{"path", "reason"}], "truncated"}`. Same as the MCP
tool `screens_app_screens`.

- Where a page is a file, screens are found by their files: in Next.js (`app` and
  `pages`), SvelteKit, Nuxt, Astro and Expo Router, each in its usual folders. A
  setting that moves the folder isn't read. An Expo app counts as
  using Expo Router when its `app` folder has a `_layout` file.
- In a SwiftUI app, in an Xcode project or a Swift package, they are the views its
  source opens in a window or the settings, as a tab, by navigation, or in a sheet
  or full screen cover. `opensAs` says which: `window`, `settings`, `tab`, `push`,
  `sheet` or `cover`. `route` is the view's type, such as `SettingsView`.
- That list is a guess, with `guessed: true`. Nothing is built. It follows a
  modifier of the app's own that opens the view it is given, but misses a view
  opened through a property, a coordinator or a package outside the app's folder.
  Popovers and inspectors are left out, as parts of a screen.
- `web` says that the app runs in a browser, so that its pages can be
  [captured](#capture-script).
- Any other app, UIKit and AppKit ones included, has `covered: false` and a
  `note`. That doesn't mean it has no screens. Libraries are left out.
- `route` and `source` are for the screen's
  [`code`](../spec/format-v0.md#screens-screensidjson). `source` is relative to
  `root`, the folder looked in. Set both: a Swift file can have several screens,
  which only `route` tells apart. `name` is made from the route.
- `needs` has the parts of the route that need a value before the page can be
  opened. Optional ones are not in it.
- `screen` is the id of the project's screen with that file as its `code.source`,
  and with the same `code.route` when the file has several. One in production counts
  before an exploration. With `--from`, there is none.
- Pages shown inside another one, such as a Next.js slot (`@modal`) or an
  intercepted route, are left out.
- `truncated` says that the folder is too large to look through, so there may be more.

### `capture script`

Prints a script that reads the page it runs in: the body of an async JavaScript
function, which returns text to save for [`capture import`](#capture-import-file).
Run it with any browser tool, in a window of the size printed to stderr. For a
screen with breakpoints, run it again at each of the other sizes, and for tokens'
dark values, once more in the page's dark appearance. Save each result in a file.
It changes nothing in the page but where it is scrolled, which it puts back.

```sh
screens capture script > read-page.js
# Show the page 390 wide and 844 high, and run this in it.
```

JSON: `{"script", "size": {"width", "height"}, "sizes": [{"breakpoint", "width",
"height"}]}`. `sizes` has one for each of the project's breakpoints, narrowest first.
The first is `size`, for the base design, with `breakpoint` null.

**What a page shows is in the result**, with any real names and numbers of whoever
is signed in, and from there goes in the project and to git. What was typed in a
password field is never read, nor are the addresses of links or what comes after
`?` in the page's own.

### `capture import <file>...`

Adds each captured page as a new screen in a section named Imported, linked to its
page in the code when the project has a `codeRoot`. `-` reads stdin. Files with the
same address are one page: at several widths, and in dark. A page that is in the
project already is refused: a screen is never replaced.

```sh
screens capture import home.json
# Added home (Home): 28 layers, 9 of 10 frames use auto layout, 25 values use tokens
#   46 values are no token's, and stay as they are
#   lost: Shadows (5)

screens capture import home-390.json home-1280.json home-390-dark.json
# Added home (Home): 41 layers, 9 of 10 frames use auto layout, 31 values use tokens
#   390 wide (base): 9 of 10 frames use auto layout
#   1280 wide (xl): 12 of 12 frames use auto layout
# Added values in dark (color-mode) for 4 tokens:
#   color.accent: #7db2ff
```

JSON: `{"screens": [{"screen", "name", "report": {"layers", "frames", "autoLayout",
"moved", "linked", "raw", "unclear": [{"field", "value", "tokens", "layers"}], "lost":
[{"kind", "text", "count", "layers"?}], "widths": [{"width", "breakpoint", "frames",
"autoLayout", "moved"}]}, "problems", "inOtherModes", "apart", "dark"}]}`. `apart` has
more screens like it, and `dark` is null or `{"mode": {"collection", "mode"}, "set":
{token: color}, "left": [{"token", "why", "values", "text"}], "problem"}`.

- **Layout.** Each frame gets the auto layout that puts its layers where the browser
  had them, checked by laying the screen out. A frame that none fits, such as one
  with layers on top of each other, keeps their positions. `frames` counts those
  with several layers, and `moved` the layers more than 2 points off.
- **Widths.** The narrowest is the base design. Each wider one is what is different
  from its breakpoint up, which is the widest that starts at or below it, so two
  widths can't be for the same one. Layers are matched by where they are in the
  page. One that the page has only at some widths is hidden with `visible` at the
  others. Where auto layout fits a frame at one width and not at another, each keeps
  its own. `frames` and `autoLayout` are the base design's, and `moved` is the total.
- **`apart`.** A width that has less than half of its layers in common with the
  narrower ones, or they with it, gets a screen of its own, such as "Home, 1280 wide".
- **Dark.** A capture in dark never changes the screen. Where a token is used, the
  color the page has there becomes the token's value in the project's dark mode, in
  `tokens/<collection>/captured-dark.tokens.json`. A project without a dark mode gets
  one. A capture is in dark when its `dark` is true: the browser asks for a dark
  scheme, or the page says so, such as with `class="dark"`. It needs one in light of
  the same width. Not added, and listed:
  - A token that has another value in dark already, or several colors on the page
    (`left`, with `why` as `different` or `several`).
  - Colors with no token, and those that dark takes from another variable, such as
    with Tailwind's `dark:` (`darkRaw` and `darkSwapped` in `lost`).
  - All of them when they would add errors to other screens, or the project can't have
    a mode of its own (`problem` says why).
- **Tokens.** A value is linked to the one token that has it. When several do, the
  CSS variable that the page's rules use there decides. Otherwise it stays as it
  is, and is in `unclear`.
- **Text, roles, labels, heading levels and alt text** are the page's.
- **Pictures** are saved in `assets/imported/`: PNG, JPEG, GIF and SVG. The Mac app
  also converts others, such as WebP, and gets those of other sites.
- **`lost`** has what a screen can't show, such as shadows, gradients and what a
  stylesheet draws with `::before`. Web fonts are named there and not copied, as
  their license may not allow it. Layers that repeat don't become components.
- **Problems the app has**, such as low contrast, don't stop an import. They are in
  `problems`. Those only in another mode, such as dark, are counted in
  `inOtherModes`, as colors with no token stay the same there. They are in `problems`
  when the page was captured in dark and dark mode has all the colors it has there.
- Hover and other states, menus that are closed, and frames, videos and canvases in
  the page aren't captured.

### `usages <component>`

Lists every place that uses a component: screens in screen order, then other
components, then templates. Prints a note when nothing uses it, and exits `2`
when there is no such component.

```sh
screens usages button
# screen home (Home)
#   save, hidden at md
# component card (Card)
#   action, only at default props, kind=plain
# template form (Form)
#   footer, through card
```

JSON: `{"uses": [{"in", "id", "name", "layers": [{"id", "name"?, "through"?,
"at"?, "hiddenAt"?}]}]}`, with an empty `uses` when nothing uses it. Same as the
MCP tool `screens_component_usages`.

- `in` is `screen`, `component` or `template`.
- Each layer is one in that file, never one inside an instance. Without
  `through`, it is an instance of the component. With it, it is an instance of
  the component `through` names, which has this one somewhere inside. It is
  listed once, however many are in there.
- `at` lists the only layouts that use the component, when a breakpoint or a
  variant swaps it for another. Without it, all of them do.
- `hiddenAt` lists the layouts that use it but don't show it, because the layer
  or one around it has `visible: false`.
- A layout is a breakpoint, or in a component a prop value such as
  `size=small`, tried one prop at a time. `null` is the base design, or the
  default props.
- Components that use each other are listed too, so a component can be among its
  own uses.

### `selection`

Shows what is open in the Screens app on this project: the screen, the
breakpoint, the state and the selected layers with their position and size. Prints a
note and exits 0 when the app has no window on the project. Same as the MCP
tool `screens_selection`; see [The app's selection](mcp.md#the-apps-selection).

JSON: `{"running", "screen": {"id", "name", "file"}, "breakpoint", "state",
"showingAllBreakpoints", "selection": [{"id", "name", "type", "rect",
"parent", "node"}], "windows", "missing"?, "otherWindows"?}`, or
`{"running": false, "message"}`.

### `look show <component> <state> [--variant <prop>=<value>]`

Shows how a component looks in one of its [states](../spec/format-v0.md#component-states):
what causes it, what is announced, and each layer with the fields the state changes.
`invalid+focus` is the look for both at once. With `--variant`, shows what the state
changes for that variant alone.

```sh
screens look show button focus
# button in the state focus
# button (frame)
#   outline.color: {color.border.focus}
#   outline.width: {border.width.focus}
#   outline.offset: {border.width.focus}
#   label (text)
```

JSON: `{"name", "exists", "when", "announce", "layers": [{"id", "name"?, "kind", "depth", "shown", "changed"}]}`.
`shown` has every field of the layer in that state, and `changed` names those the state sets.

### `look set <component> <state> <node> <field> <value> [--variant <prop>=<value>] [--force]`

Sets one field of a layer in a state, everywhere the component is used, and adds the
state if the component doesn't have it. The value is read as for `set`, except
that `null` takes the field away in that state. `--reset`, in place of a value,
drops the change, so the field is as it is without the state. Refused like `set` when it
would add errors anywhere in the project.

```sh
screens look set button hover button fill '{color.accent.pressed}'
screens look set button hover button fill '{color.surface.subtle}' --variant variant=secondary
screens look set button hover button fill --reset
```

To show a state on a screen, set `states` on an instance:
`screens set home sign-in states '["disabled"]'`.

### `look describe <component> <state> [--when <text>] [--announce <text>] [--force]`

Says what causes a state and what a screen reader announces as it appears. Empty text
removes either. A state that isn't a suggested one needs a `--when`, so describe it
before changing how it looks.

### `look remove <component> <state> [--force]`

Removes a state and everything it changes.

### `set <screen> <node> <field> <value> [-b <breakpoint> | --state <state>] [--force]`

Sets one field of a layer, in the base design, from a breakpoint up, or in one
[state](../spec/format-v0.md#screen-states) at every width. A state the screen doesn't
have is added; one that isn't a suggested one needs a `when` in the file first. The
value is JSON; anything that is not JSON is taken as text. `null` removes the
field, or the breakpoint's or state's override. An edit that would add errors is refused
and nothing is written, unless `--force` is given.

Plain text over a string such as `{strings.title}` is refused too, as it would
leave the translations behind. Use [`strings set`](#strings-set-id-text--l-language---description-text---force).

```sh
screens set home chips layout.wrap true           # wrap onto new lines
screens set home chips layout.wrap false -b lg    # one line from lg up
screens set home back mirror true                 # a back arrow turns around right to left
screens set home hero childOrder '["photo","copy"]' -b md
screens set home hero visible false --state error # hidden in that state
```

### `set-mode <screen> <collection> <mode> [--node <id>] [-b <breakpoint> | --state <state>] [--force]`

Saves the mode a whole screen uses, or a frame or instance and everything in
it. With `-b`, it applies from that breakpoint up, and with `--state`,
which needs `--node`, in that state. `--inherit`, in place of a
mode, removes the setting. Refused like `set` when it would add errors, such as
contrast that fails in the new mode.

```sh
screens set-mode home color-mode dark
screens set-mode home color-mode light --node card
screens set-mode home color-mode --inherit --node card
```

### `add-node <screen> <json> [--parent <frame>] [--slot <slot>] [--index <index>] [-b <breakpoint> | --state <state>] [--force]`

Adds a layer, with everything in it, from its JSON (`-` reads it from standard
input). It goes last at the top level, or in the frame or instance `--parent`, or
at `--index` (0 is first). In an instance it goes in a
[slot](../spec/format-v0.md#slots), which needs `--slot` when the component has
more than one, and the index counts the layers in that slot. With `-b`, it shows
only from that breakpoint up, and with `--state`, only in that state.

```sh
screens add-node settings '{"id": "email", "type": "instance", "component": "list-row", "width": "fill"}' \
  --parent account-section --slot rows
```

### `move-into <screen> <node> [--parent <frame>] [--slot <slot>] [--index <index>] [-b <breakpoint>] [--force]`

Moves a layer into another frame or a slot of an instance, chosen as in
`add-node`, or to the top level without `--parent`. It moves in every layout;
`-b` only says which order `--index` is in.

```sh
screens move-into settings text-size --parent account-section --slot rows --index 0
```

### `reorder-node <screen> <node> <index> [-b <breakpoint> | --state <state>] [--force]`

Moves a layer to `index` (0 is first) among its siblings: their auto layout,
drawing and reading order. With `-b`, the order changes from that breakpoint up
and narrower layouts keep theirs; see
[Layer order](../spec/format-v0.md#layer-order).
With `--state`, it changes only in that state, for layers in a frame.
`--reset` with `-b` or `--state`, without an index, puts the layer and its siblings
back in the order they have without it.

```sh
screens reorder-node home photo 0 -b md
screens reorder-node home photo --reset -b md
```

### `combine <screen> <union|subtract|intersect|exclude> <node> <node>... [--force]`

Combines rects, ellipses and paths in the same frame into one path. The bottom
one becomes the result and keeps its id and colors; the others are removed.
`subtract` cuts the others out of the bottom one.

```sh
screens combine home subtract badge notch
```

### `svg export <screen> [<node>] [-b <breakpoint>] [--state <state>] [-o <file>]`

Writes a screen, or one layer with everything in it, as an SVG file. The default
file is the layer's or screen's id with `.svg`, in the current folder.

JSON: `{"written": "<file>"}`.

### `svg import <screen> <file> [--id <id>] [--parent <frame>] [--slot <slot>] [--label <text>] [--ink <color>] [--force]`

Adds an SVG file to a screen, as a frame with a [path](../spec/format-v0.md#paths)
for each shape. `--parent` can be an instance, with the `--slot` it goes in. The frame's id defaults to the file's name. Colors that match a
design token become references to it, and `--ink` replaces black and
`currentColor`:

```sh
screens svg import home icons/bell.svg --parent header --ink "{color.text.primary}"
```

What layers can't show, such as gradients and masks, is listed as notes. Without
`--label`, the frame is decoration to a screen reader.

JSON: `{"node", "warnings", "diagnostics"}`.

### `promote-token <screen> <node> <field> <token> [--breakpoint <name>]`

Turns a raw value into a design token and points the field at it, for
example a raw `fill` of `#2457f5`:

```sh
screens promote-token home card fill color.brand.primary
# card.fill now uses {color.brand.primary} (added to tokens/base.tokens.json)
```

The token goes into the token file and group of its nearest neighbors, as a
DTCG `color` (kept in the color space it was written in, with a `hex`
fallback), a `dimension` in px, or a `number` for `opacity`. The name must
not be taken. For a group that needs a value of its own, end it in
[`.$root`](../spec/format-v0.md#a-group-with-a-value-of-its-own), in single quotes
so that the shell leaves the `$` alone: `'color.text.$root'`. With `--breakpoint`, a value that breakpoint overrides is
promoted there; otherwise the base value is. It never goes in the project's
[library](../spec/format-v0.md#libraries) or another file outside the project,
which are read-only.

### `strings list [-l <language>] [--todo]`

Lists every [string](../spec/format-v0.md#strings-stringslanguagearb) with its
source text. With `-l`, also its translation, or `untranslated`, or `stale` when
the source text changed since. `--todo` lists only those two. The language needs
no file yet.

JSON: an array of `{"id", "text", "description"?, "translation"?, "from"?, "todo"?, "uses"}`.
`from` is the wider language a translation comes from, such as `pt` for `pt-BR`.
`uses` is how many places in the design refer to the string.

### `strings set <id> <text> [-l <language>] [--description <text>] [--force]`

Sets a string's text, which changes it everywhere it is used. With `-l`, sets
its translation, and adds the language's file when there is none. A translation
notes the source text it was made from, as `source_text`.

### `strings remove <id> [-l <language>] [--force]`

Removes a string and all its translations, or with `-l` one translation. Refused
while a layer uses the string.

### `strings extract <screen> <node> <id> [--field <field>] [-b <breakpoint>] [--force]`

Turns a layer's plain text into a string of the source language, and refers to
it. The field is `text`, or with `--field` `a11y.label`, `a11y.hint` or a text
prop such as `props.label`. An id that already has the same text is used again.
With `-b`, text that breakpoint overrides is what is turned.

```sh
screens strings extract home title welcome
screens strings set welcome "Willkommen zurück" -l de
```

### `strings extract-component <component> <id> (--node <node> [--field <field>] | --prop <prop>) [--force]`

The same for text that belongs to a component, such as the "Back" of a
navigation bar, so it is translated on every screen that uses the component.
`--node` names a layer of the component, with the same fields as above. `--prop`
turns the default of a text prop. A layer that shows a prop, such as
`{props.title}`, has no text of its own: turn the prop's default instead. Refused
when it would add an error anywhere in the project. Text that only a
[variant](../spec/format-v0.md#components-componentsidjson) sets is not turned.

```sh
screens strings extract-component nav-bar nav_back --node back-label
screens strings extract-component nav-bar nav_title --prop title
```

### `reorder-screen <screen> <index>`

Moves a screen to `index` (0 is first) in the project's screen order, saved as
`screens` in `screens.json`. Files are not renamed.

JSON: `{"screens": [ids in order]}`.

### `tokens list [-m <collection>=<mode>] [--field <field>]`

Lists every token with its type and resolved value, in the default modes
unless `-m` says otherwise, and the collections it varies by. With `--field`
(such as `radius` or `layout.gap`), lists only the tokens meant for that
field by their [scopes](../spec/format-v0.md#scopes), those scoped to it
first; a field that takes no scoped tokens is an error. A value that was
[inferred](../spec/format-v0.md#where-tokens-are-from) says so, and how.

A [motion token](../spec/format-v0.md#motion)'s times are in milliseconds, and a
transition's value has what its references come to.

JSON: an array of `{"path", "type", "value", "description", "scopes"?, "inferred"?, "modes"?}`.
`scopes` is what the token file gives, when it gives any. `modes` lists, by
collection, the modes that change the token.

### `tokens create <token>=<value>... [--force]`

Creates tokens, each in the token file and group of its nearest neighbors. A value is a CSS
color, a number of points, another token, or a DTCG token as JSON, which can be of any type
and have a description. Refused when one of them exists, or when a value can't be used; none is
created then. To give a new color its dark value, use [`tokens set-mode`](#tokens-set-mode-token-collectionmode-value---also-tokenvalue---force).

```sh
screens tokens create 'color.surface.success=#dcf5e4' 'color.text.success=#14532d' space.page=20
screens tokens create 'color.border.success={color.text.success}'
screens tokens create 'motion.fast={"$type": "duration", "$value": {"value": 150, "unit": "ms"}}'
screens tokens create 'opacity.scrim={"$type": "number", "$value": 0.6, "$description": "Behind a dialog"}'
```

JSON: `{"ok", "errors", "warnings", "diagnostics"}`.

### `tokens set <token>=<value>... [--force]`

Changes the value of tokens everywhere they are used, with values as for `tokens create`. A
mode with a value of its own, such as dark, keeps it. A token keeps its type, and its
description unless the value is JSON with a new one. Tokens given together are checked
together. Refused like `set` when it would add errors, and for the tokens of a library.

```sh
screens tokens set 'color.accent.default={color.blue.700}' space.page=24
```

### `tokens set-mode <token> <collection>=<mode> <value> [--also <token>=<value>]... [--force]`

Gives a token a value of its own in one mode, such as a lighter red in dark mode, in that
mode's token file. The value is a CSS color, a number of points, another token, or JSON;
`null` goes back to the ordinary value. The mode has to have a token file already.
Refused like `set` when it would add errors, and for the tokens of an attached library.

Colors used together, such as a text and what is behind it, can fail the contrast check when
changed one at a time. `--also` changes more tokens in the same edit; repeat it for more.

```sh
screens tokens set-mode color.border.invalid color-mode=dark '#ff9a9a'
screens tokens set-mode color.surface.success color-mode=dark '#12391f' --also 'color.text.success=#bbf7d0'
screens tokens set-mode radius.md density=compact 6
screens tokens set-mode radius.md density=compact null
```

JSON: `{"ok", "errors", "warnings", "diagnostics"}`.

### `tokens import <file>... [--dark <file>]... [--name <name>] [--check | --overwrite]`

Imports a design system's tokens into `tokens/<name>.tokens.json`:

- DTCG `.tokens.json` files, as exported from Figma variables, Tokens Studio
  or Style Dictionary, are copied in canonical form.
  Tokens with a value that can't be read, or that has one for each mode, are
  listed as skipped. Types Screens doesn't use, such as shadows, are kept.
- JSON in Style Dictionary's older format, with `value` and `type` where DTCG has
  `$value` and `$type`, is converted to DTCG. Tokens Studio can write it too.
  - Sizes without a unit, and those in `pt`, `dp` or `sp`, are px. Line heights up
    to 4 without a unit are multiples of the font size. An opacity over 1 is a
    percentage.
  - A token with no type gets one only when its value makes it certain: a color such
    as `#fff` or `rgb(…)`, or a size in px or rem.
  - Skipped, with the reason: values that calculate (`{space.1} * 2`), types DTCG
    doesn't have, and colors changed by an `opacity`.
- `.css` files with custom properties are
  converted to DTCG: `--color-brand-primary: #0055ff;` becomes the token
  `color.brand.primary`. Minified files work too. `var(--name)` becomes an alias
  when it is the whole value. Properties that can't be converted, such as a value
  that combines several variables or a `var()` with a fallback, are listed as
  skipped. So are the variables that refer to themselves, directly or through others,
  as `--font-sans: var(--font-sans)` does, to one that is in neither the file nor the
  project, or to a skipped one. A name that others start with, such as
  `--color-text` beside `--color-text-muted`, becomes
  [`color.text.$root`](../spec/format-v0.md#a-group-with-a-value-of-its-own).
- Values a CSS file has for a dark theme become the dark mode of a
  [collection](../spec/format-v0.md#collections-and-modes), in
  `tokens/color-mode/<name>-dark.tokens.json`: those in
  `@media (prefers-color-scheme: dark)`, in `light-dark(…)`, and under a selector
  for the whole page that says it is dark, such as `.dark`, `.theme-dark` or
  `[data-theme=dark]`. The command names the ones it used. They go to the
  collection that has a `light` and a `dark` mode, whatever its name, or else to a
  new `color-mode`, with a resolver file if there is none. A value for only one
  component, another theme or a wide screen never replaces the page's own.
- Scopes the source already states become [Screens scopes](../spec/format-v0.md#scopes):
  Figma variable scopes, and Tailwind `@theme` namespaces such as
  `--radius-*` and `--spacing-*`.

Several JSON files, or several CSS files, are saved together, as
`tokens/<name>.tokens.json`, so that they can refer to each other:
`tokens import tokens/**/*.json --name acme`. Of two values for a token the first
file's is used, so leave out files for another theme.

`--dark` takes a JSON file that has the same tokens for the dark theme. Repeat it for
more: `tokens import light.json base.json --dark dark.json --name acme`. Its values go
to the dark mode, as those in CSS do. A dark value is skipped when the light one was,
or when it has another type. CSS files don't need it.

A token that is the same in both themes, or that the dark theme doesn't mention, is
left out of the dark mode, unless another file of the project gives it a dark value.
Then the imported value replaces that one. When the source has no dark theme, or its
dark value was skipped, the project's own dark value stays, and the command lists the
token: the new light value and the old dark one may not go together.

A file with the same name in `tokens/` is replaced as a whole. The command lists the
tokens that were added, changed and removed, with what still uses a removed one.
`--check` lists them all and writes nothing.

Importing stops when it would lose changes that aren't from an import: the file was
changed since it was imported, or it has other tokens and doesn't say it was
imported, as with one imported before Screens kept track. `--overwrite` goes ahead.
It can tell that a file was changed, not which of the listed tokens someone changed
by hand. Each file [says where it is from](../spec/format-v0.md#where-tokens-are-from).

For a design system that has neither format, see [Bringing in a design system's tokens](importing-tokens.md).

In a project with [collections](../spec/format-v0.md#collections-and-modes),
the file is also added to the resolver file, in the last set before the first
collection, so its tokens can be used and modes still apply on top.

JSON: `{"written", "tokens", "skipped", "listedIn", "changes", "dark", "keepsDark"}`. `changes` is
null for a new file, or `{"added", "changed", "removed", "edited", "unknown"}`: the
first three list tokens as `{"path", "mode"?, "from"?, "to"?, "also"?, "usedBy"?}`,
and the last two the files that were changed since they were imported, and those
that don't say they were. `dark` is null or
`{"written", "tokens", "collection", "mode", "from"}`, where `from` lists the
selectors and the like, or the `--dark` files. `keepsDark` lists the tokens whose dark
value is still the project's own.

### `schema <manifest|screen|component|section>`

Prints the JSON Schema for a file kind. The committed copies in
[`spec/schema/`](../spec/schema/) are generated with this.

### `fmt [--check]`

Rewrites every screen, component, section and string file in canonical form: fixed key
order, defaults left out, stable indentation. A
[library](../spec/format-v0.md#libraries)'s files are left alone. With `--check`, lists the files that
would change and exits `1` without writing.

JSON: `{"changed": [...], "check": true|false}`.

### `bench [--screens <n>] [--layers <n>] [--iterations <n>] [--budget <file>]`

Generates a large project in a temporary folder (the starter plus `--screens`
screens of about `--layers` auto layout layers each, default 20 × 200, with
titles translated into one language) and
reports the median time to load it, lay out every screen, validate it, render
every screen, and get every screen ready to draw on a canvas again after an
edit to one (`redraw`). Ignores `-C`. Build with `--release` for real numbers.

With `--budget`, a JSON file of per-stage limits in milliseconds
(`load_ms`, `layout_ms`, `validate_ms`, `render_ms`, `redraw_ms`), it exits with 1 when a
stage is over. CI runs it against [`bench/budgets.json`](../bench/budgets.json)
and puts the table in the job summary; raise a budget only on purpose.

In the Mac app, each canvas frame is an os_signpost interval named "Draw"
(subsystem `app.screens`, category `Canvas`): record with Instruments' Points
of Interest or os_signpost instrument to see frame times.

### `mcp`

Serves the project to agents over the Model Context Protocol on stdio. See
[mcp.md](mcp.md). Agents start it themselves once they are set up, which
`mcp setup` helps with.

### `mcp setup [<agent>] [--team] [--write [--yes]]`

Prints how to connect an agent to the project, with the project's full path filled
in: the command to run, or the JSON and the file it goes in. It starts nothing, and
writes nothing unless you add [`--write`](#writing-the-config).

```sh
screens mcp setup codex -C "design/My App.screens"
# Codex setup for /Users/ana/app/design/My App.screens
#
# Run this command:
#
# codex mcp add screens -- screens mcp -C '/Users/ana/app/design/My App.screens'
#
# The command adds Screens to ~/.codex/config.toml.
# The agent needs the screens command on your PATH.
# Nothing was changed. What to expect: https://github.com/mikepaggi/Screens/blob/main/docs/mcp.md#using-codex
```

Without an agent, it lists them: `claude-code`, `codex`, `grok` (Grok Build, or
`cursor`), `vscode`, `copilot`, `antigravity` and `gemini`.

`--team` prints the setup a team can commit, with the project's path from the top
of the git repository. `vscode`, `copilot`, `antigravity` and `gemini` have one.

`-C` can also be an app's folder. The setup then has the one project that belongs
with it, found [as the server finds it](mcp.md#without-a-project), or that folder
when there is none yet. With several, it lists them and exits `2`.

Commands are quoted for the shell of the system it runs on: sh, bash and zsh, or
PowerShell on Windows. It never prints a setting that skips an agent's approval.

JSON: `{"harness", "name", "project", "team", "steps", "notes", "docs"}`. A step has
an `intro` and is either `"kind": "command"`, with the quoted `command` and its
unquoted `argv`, or `"kind": "file"`, with the `file` and the `config` to add to it.
Without an agent: `{"agents": [{"id", "name", "team"}]}`.

#### Writing the config

`--write` adds Screens to the agent's config file. It shows the lines that would
change and the file they are in, then asks. Only `y` or `yes` changes anything.

```sh
screens mcp setup vscode --write -C design/my-app.screens
# VS Code setup for /Users/ana/app/design/my-app.screens
#
# Screens would be added to ~/.copilot/mcp-config.json.
# This is at line 5 now:
#
#     }
#
# It would become:
#
#     },
#     "screens": {
#       "type": "stdio",
#       "command": "screens",
#       "args": ["mcp", "-C", "/Users/ana/app/design/my-app.screens"]
#     }
#
# Change ~/.copilot/mcp-config.json? Type y for yes. Anything else leaves it as it is:
```

It writes for `vscode`, for the desktop app of `grok`, and with `--team` for every
agent that has a setup for a team. The others are set up by a command of their own
(`claude mcp add`, `codex mcp add` and so on). `--write` never runs that command:
it prints it and exits `2`, as only the agent's own command knows what it will change.

- **Everything else in the file stays**: other servers, settings, comments, indents
  and line ends.
- **If Screens is already there** for the same project, it says so and changes
  nothing, even if you gave that entry settings of your own. A different entry for
  Screens is replaced as a whole, once you approve.
- **If the file isn't clear, it is left alone**, and you get the printed setup and the
  reason. That goes for one that isn't valid JSON (comments and trailing commas are
  fine), has the same key twice, is read-only, or changed while you were asked.
- **If the file is a link**, it says which file that is, changes that one and keeps the
  link. A team's file that leads outside the repository is refused.
- **The file is replaced in one step**, so it is never half-written.

With no terminal to ask in, or with `--json`, it shows the change, writes nothing and
exits `2`. Add `--yes` to approve without being asked, also when it replaces a
different entry.

With `--write`, the JSON also has `write`: a `status` (`written`, `already`,
`needsApproval` or `refused`) and the `change`, which is `null` when there is no plan.
A change has an `action` (`create`, `add`, `replace` or `keep`), the `file`, the `path`
that is really written, whether that is through a `link`, and the lines `removed` and
`added`, from `line`. When nothing could be written, `error` says why.

The MCP server has no tool for this, so an agent can't change its own config with it.
