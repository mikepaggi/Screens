# Decision: translations and right-to-left preview

Status: accepted, 2026-12-22. For
[issue 39](https://github.com/mikepaggi/Screens/issues/39), and the export per
locale left in [issue 38](https://github.com/mikepaggi/Screens/issues/38).
Built so far: string files and references, and showing other languages in the CLI,
exports, agent tools and Mac app, right to left too, tools for agents to write
strings, and editing them in the app (pull requests 2, 3, 4, 5, 7 and the picker in
6 below). The overlay in 6 waits for the checks in 1.

## Decision

**Treat words like tokens.** Text refers to a string by id,
`"text": "{strings.settings_title}"`, and each language has one file in
`strings/`, in the existing [ARB format](https://github.com/google/app-resource-bundle/wiki/ApplicationResourceBundleSpecification).

- **A locale is its own setting, not a token mode.** `--locale de` sits beside
  `--mode`, and `--all-locales` beside `--all-modes`.
- **Missing translations show the source text** with a warning.
- **Start with** checks for text that doesn't fit, string files, and `--locale`
  with a pseudo-locale in the CLI and MCP server. Right to left and the Mac app
  follow.

Inline text stays valid, so existing projects don't change.

## Today

**Tested** with the CLI built at `9bffb38`, on a copy of the starter:

| Case | Result |
| --- | --- |
| Arabic and Hebrew letters | Shaped and ordered correctly |
| `שלום עולם!`, `align: start` | Wrong: on the left, with `!` at the wrong end. Every paragraph is laid out as left to right |
| Row of three Hebrew labels, `padding.left` 32 | Not mirrored: first label and wide padding stay on the left |
| Label wider than its clipping frame | Cut off. `validate` says nothing |
| Three lines in a box one line tall | Drawn over the next layer. `validate` says nothing |
| Long German word, 120 points wide | Broken mid-word with no hyphen. `validate` says nothing |
| Starter text made 30 to 100% longer | One text of 81 cut off (all screens and breakpoints): `create-account/label` on `home` at `md` |
| Skia, called directly with its direction set to right to left | All five samples correct, so the renderer needs a setting, not a new library |

**Read in the code:**

- Strings sit in `text`, instance `props`, prop defaults, `a11y.label` and
  `a11y.hint`. Variants and breakpoints can override them.
- Modes change tokens, never text. Previewing one writes nothing.
- Auto layout measures text with the renderer's fonts, so a longer translation
  reflows correctly.
- There is no line limit or ellipsis. "Truncated" today means clipped.

## Where strings live

**A. References (agreed).** The source language is a file like any other.

```json
{ "id": "title", "type": "text", "text": "{strings.settings_title}" }
```

`strings/en.arb`, then `strings/de.arb`:

```json
{
  "@@locale": "en",
  "settings_title": "Settings",
  "@settings_title": { "description": "Screen title" }
}
```

```json
{
  "@@locale": "de",
  "settings_title": "Einstellungen",
  "@settings_title": { "source_text": "Settings" }
}
```

**B. Inline text plus an id.** The screen keeps the source text, and locale
files hold only translations, as Xcode does with text in code.

```json
{ "id": "title", "type": "text", "text": "Settings", "strings": { "text": "settings_title" } }
```

**C. Read the app's own catalog,** such as `Localizable.xcstrings`, so there is
only one copy.

| | A. References | B. Inline plus id | C. App's catalog |
| --- | --- | --- | --- |
| Changing copy | One line in one file | Every layer using the id; copies can disagree | One entry, in the app's code |
| Props, labels, variants, breakpoints | Work as they are | Need a map of fields to ids | Work as in A |
| Reading a screen | Needs the string file too | Text is right there | Needs the catalog |
| Older Screens versions | Open it, and show the id (tested) | Reject the screen: `unknown field` (tested) | Show the id |
| Cost | Small | Medium | A reader and writer per format |

A's cost is that a screen's diff shows ids instead of words. To make up for it,
`screens_get_screen` should also return the source text of the strings it uses.

**What agents write:** `screens_set_strings` (texts by id, locale), and
`screens_extract_strings` to turn inline text into strings, like
`screens_promote_to_token`. Both take several, so translating a language is one
call and one undo step. `screens_strings` lists them, so agents can use an id
again and see what is left to translate. `screens_set` on `text` must not silently replace a
reference with plain text.

### Why ARB

| Format | For | Against |
| --- | --- | --- |
| [ARB](https://github.com/google/app-resource-bundle/wiki/ApplicationResourceBundleSpecification) | Flat JSON, one file per language. Has descriptions, example values, and `source_text` "to track source arb change". [Flutter](https://docs.flutter.dev/ui/internationalization) uses it | Little known outside Flutter |
| [i18next JSON](https://www.i18next.com/misc/json-format) | Simple, common on the web | No standard place for descriptions or the source text; plurals are key suffixes |
| [Xcode string catalog](https://developer.apple.com/videos/play/wwdc2023/10155/) | JSON, tracks "New", "Needs Review" and "Stale" | Every language in one file; made for Xcode |
| [XLIFF 2.2](https://docs.oasis-open.org/xliff/xliff-core/v2.2/xliff-core-v2.2-part1.html) | Made for exchange with translators | XML; repeats the source in every file |

The others are better as import and export, added when someone needs one.

**Merges,** tested with `git merge-file`:

| Two branches | Result |
| --- | --- |
| Copy edits on separate lines | Clean |
| Copy edits on neighboring lines | Conflict |
| New ids added at the end by both | Conflict |
| New ids in different places, file sorted | Clean |
| One file for all languages: Spanish and French added to the same strings | Conflict |

So `fmt` should sort by id, each followed by its `@` entry. The app already
merges other JSON by key; it needs to accept `.arb` too.

## Rules

- **Source language:** `en`, unless `sourceLocale` in `screens.json` says
  otherwise. Older versions refuse a manifest with a field they don't know
  (tested), so it is written only when needed.
- **Missing:** `pt-BR` falls back to `pt`, then the source. One
  `string-untranslated` warning per locale, with a count.
- **Stale:** still shown, with a `string-stale` warning when `source_text`
  differs from the source today. Without `source_text` we can't tell, and stay
  quiet.
- **Unknown id:** the error `unknown-string`; the id is drawn.
- **Accessibility:** `a11y.label` and `a11y.hint` take references too. Names made
  from descendants' text follow the locale.
- **Variables:** `{name}` shows its `example` from the ARB file.
- **Deferred:** plurals (ICU messages are kept, shown as written and reported),
  dates, numbers, and images per locale.

## A locale is not a mode

DTCG tokens have no type for text, so strings can't go in token files without an
extension. A locale also sets direction, language tag and fallback, which modes
lack.

| Command | With `--locale ar` |
| --- | --- |
| `render`, `inspect` | That language and direction. `inspect` adds `locale` and `direction` |
| `a11y` | Translated names, each with its `lang` |
| `export` | `home.ar.png`; `locale` in `index.json`. `--all-locales` adds one image per locale and does not multiply with `--all-modes` |
| `validate` | Always checks every locale for strings and fit, in default modes only |

Later, a token collection named `locale` could follow the locale, as
`breakpoint` follows the width, for languages needing another font.

## Text that doesn't fit

All warnings, so no edit is refused and no project starts failing:

- `text-clipped`: part of the text is outside a clipping frame or the screen.
- `text-overflow`: the text is larger than its own box.
- `text-broken-word`: a word is split because its box is too narrow.

**Overlay:** outlines each text box, with a heavier outline and an icon on
problems, so color isn't the only sign. It is useful in every language.

**Pseudo-locales**, generated and never saved, with
[Android's names](https://developer.android.com/guide/topics/resources/pseudolocales):

- `en-XA`: accents, brackets and longer text. Short text grows most: W3C quotes
  [200 to 300%](https://www.w3.org/International/articles/article-text-size) for
  up to 10 characters, so our test was gentler than real translations can be.
- `ar-XB`: English shown right to left, to check layout without a translation.

`en-XA` changes references only, once a project has strings, so text left plain is
text nobody can translate. Before that, it changes all text. `ar-XB` changes no
text, so people can still read it.

## Right to left

Direction comes from the locale.

| Mirrors | Stays |
| --- | --- |
| Row order, and where wrapped lines start | `x` and `y` outside auto layout |
| `start` and `end`, in layout and text | Images and paths |
| `padding.left` and `padding.right` | Numbers, phone numbers |

- This matches CSS, where [a row follows the writing direction](https://www.w3.org/TR/css-flexbox-1/#flex-direction-property),
  except padding: CSS `padding-left` stays put. The format has no `leading`, so
  `left` comes to mean the start side, as SwiftUI's `.leading` does.
- **Reading order doesn't change.** It is the layer order, and the first layer
  moves to the right, where reading starts.
- Back arrows and similar icons [should flip](https://developer.apple.com/design/human-interface-guidelines/right-to-left);
  logos should not. That needs a `mirror` field on the layer. Later.
- SVG export places its own lines and needs the direction too.

## Accessibility

- **Language tags:** the screen gets one
  ([WCAG 3.1.1](https://www.w3.org/WAI/WCAG22/Understanding/language-of-page.html)),
  and untranslated text keeps the source's
  ([3.1.2](https://www.w3.org/WAI/WCAG22/Understanding/language-of-parts.html)),
  so it isn't read with the wrong voice.
- **VoiceOver on the canvas:** macOS 26 has a
  [language attribute](https://developer.apple.com/documentation/appkit/nsaccessibility-swift.struct/attribute/languageattribute)
  for elements, and the app already needs macOS 26. The canvas sets it, and it can be read
  back. **We haven't heard VoiceOver use it.**
- **Locale picker:** a standard menu beside the token modes, also in the menu
  bar, with languages named in words. Changing it announces the language,
  direction and number of problems.
- **Overlay:** a menu command with a shortcut. Its problems are also in the
  Checks tab and in each layer's VoiceOver description.

## Pull requests

| | Change | Main files |
| --- | --- | --- |
| 1 | Checks for text that doesn't fit | core `resolve.rs`, `validate.rs`; `screens-render/src/lib.rs`; spec |
| 2 | String files, references, merging, `fmt` | core `strings.rs` (new), `project.rs`, `resolve.rs`, `validate.rs`, `edit.rs`, `git.rs`, `merge.rs`; spec |
| 3 | `--locale`, `--all-locales`, `en-XA`; finishes issue 38's locale part | `resolve.rs`, `a11y.rs`; render `export.rs`; CLI `main.rs`; MCP `lib.rs`; docs |
| 4 | Right to left, `ar-XB` | `resolve.rs`, `svg.rs`; `screens-render/src/lib.rs`; spec |
| 5 | Set and extract strings | `edit.rs`; FFI `commands.rs`; MCP `lib.rs` |
| 6 | Picker and overlay in the app | FFI `commands.rs`; `Modes.swift`, `CanvasView.swift`, `DocumentModel.swift`, `ScreensApp.swift` |
| 7 | Editing strings in the app | `Inspector.swift`, `CanvasTextEditor.swift` |

**Order:** 6 comes right after 3, before right to left, so that people see their
languages in the app soon.

**The smallest useful version is 1 to 3:** an agent can write `de.arb`, export
every screen in German and see what broke. Until 4 lands, right-to-left locales
should be refused with a clear message, not drawn wrongly. Pull request 1 needs
no format decision and can start now.

Other work on the CLI, MCP server and app is under way, so 3, 5 and 6 should
start after it merges.

## Decided

Agreed on 2026-12-22:

1. **Source text moves out of screens into string files (A).** Each string is
   stored once, and a screen's diff shows ids.
2. **The files are ARB.** Converters for other formats come when someone needs
   one.
3. **A missing translation is a warning** and doesn't fail `validate`. A stricter
   rule can come later for teams that want it in CI.
4. **`padding.left` and `padding.right` mirror** in right-to-left locales, so
   `left` means the start side there.
5. **Right to left is the second step,** after pull requests 1 to 3.

## Not checked

- How ARB files from translation services differ from the specification.
- `validate` time with many locales. Each adds a layout pass per screen and
  breakpoint.
- Agents using references: whether they reuse ids or invent new ones.
- Hebrew and Arabic were judged by eye by an agent, not by a reader of either.
