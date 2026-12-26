# Decision: design systems without token JSON

Status: accepted, 2026-12-25. For
[issue 157](https://github.com/mikepaggi/Screens/issues/157). The guide,
[Bringing in a design system's tokens](../importing-tokens.md), says what works
now. The [follow-ups](#follow-up-issues) are built when their issue is closed.
"What happens today" is from before them.

## Decision

**DTCG stays the only token format Screens reads.** Everything else is a way to
produce it, in this order:

1. **Look for a file Screens can import.** Many systems that seem to have only
   code also publish CSS variables, or generate their code from JSON.
2. **Otherwise an agent reads the source and writes DTCG,** which Screens
   validates and a person reviews.

And for what we build:

- **Fix the CSS import first.** It is the format most web systems have, and it
  loses tokens today.
- **Then read the older Style Dictionary JSON** (`value` instead of `$value`).
- **No parsers for Swift, Kotlin, Sass, JavaScript or Android XML** until people
  ask for one.
- **"Web or native" is not saved in the project.**

## What design systems publish

Checked on 2026-12-25, in the latest npm packages and the default branches on
GitHub. These are well-known public systems, picked by hand. In-house ones may
differ.

**Web, 24 systems,** each counted once, by the easiest form to import:

| Easiest form | Systems |
| --- | --- |
| CSS variables (14) | Primer, Polaris, Radix Themes, Mantine, Salesforce Lightning, Bootstrap, GOV.UK, Open Props, Tailwind, Workday Canvas, Aksel, Twilio Paste, daisyUI, Orbit |
| DTCG JSON (1) | Carbon, for its palette and layout. Its themes are Sass and JavaScript |
| JSON of another shape (4) | Spectrum, USWDS, Ant Design, Cloudscape |
| Only code (5) | Fluent, MUI, Chakra and Atlassian (JavaScript), Material Web (Sass) |

Open Props publishes DTCG too, and Lightning has JSON with DTCG's keys.

**Native, 11 libraries.** None has DTCG in its repository:

| Form | Libraries |
| --- | --- |
| Swift or Objective-C | Fluent (Apple), Firefox for iOS, OUDS iOS, Warp iOS, Backpack iOS |
| Xcode color sets, with Swift | Orbit SwiftUI |
| Kotlin | Fluent (Android), Compose Material 3, Orbit Compose |
| Android XML | Material Components, Backpack Android |

**The code is often generated.** Orbit, Warp and Backpack keep token JSON in
another repository, and so does Compound, which generates color sets from it.
None of that JSON is DTCG. Orbit, Warp and Compound use the `value` keys that
Style Dictionary used before DTCG, and so does Spectrum.

## What happens today

**Tested** with the CLI built at `f810f42`, each file imported into a new project.

| CSS file | Names in it | Imported | Errors in `validate` after |
| --- | --- | --- | --- |
| Primer, light theme | 959 | 931 | 30 |
| Workday, system | 221 | 215 | 201 |
| Radix Themes | 1,068 | 946 | 6 |
| Tailwind | 419 | 354 | 0 |
| Twilio Paste | 483 | 340 | 0 |
| Bootstrap, compiled | 449 | 316 | 36 |
| Aksel | 454 | 307 | 7 |
| Orbit | 420 | 275 | 0 |
| Open Props | 603 | 347 | 12 |
| Polaris | 452 | 211 | 11 |
| Mantine | 1,099 | 489 | 153 |
| Lightning | 524 | 195 | 41 |

Workday's errors are expected: its system file refers to a base file that has to
be imported as well. The other causes:

| Cause | Effect |
| --- | --- |
| A name is a token and also the start of others, such as `--p-color-text` and `--p-color-text-link` | One of them is skipped. The largest loss in Polaris (about 190), Aksel (140) and Orbit (125) |
| Light and dark in one file | The first value is kept and the rest are skipped as "defined twice". No mode is made |
| `light-dark(a, b)` | Skipped: 302 of the 329 in Lightning |
| Shadows, easing, `calc()`, `em` | Skipped. Screens has no use for most of them yet |
| `var(--a) solid var(--b)` | **Bug:** read as one alias to a token that can't exist, so the project gets an error |
| The last value in a block without a `;`, as in minified CSS | **Bug:** it is skipped along with the first one of the next block. GOV.UK's minified file is refused: a use of a variable is read as its definition |

JSON that isn't DTCG:

| File | Result |
| --- | --- |
| Spectrum, Compound, Warp (`value` keys), and Ant Design, USWDS, Paste | Refused, with an error such as `` `black.value` must be a group or a token `` that doesn't say what to do |
| Cloudscape (`$value` with a `light` and a `dark`) | **Bug:** "imports" 5,175 tokens without a type or a warning. None can be used |
| Lightning (`$value` keys) | 468 errors, for references into its other files |
| A DTCG token named [`$root`](https://www.designtokens.org/tr/2025.10/format/) | **Bug:** dropped without a word |

**Setup** says "No tokens to import were found" for an app whose colors are in
Xcode color sets and Android XML. It doesn't mention those files.

**The agent path works for a native system.** An agent wrote DTCG from Orbit
SwiftUI's 79 color sets, light and dark. It passed `validate`, and dark mode
showed the dark values. That was one easy case: colors only, already structured.
Colors computed in code are harder, such as Firefox's, which change the opacity
of others.

## The options

| Option | Verdict |
| --- | --- |
| Importers for common formats | Yes for CSS and older token JSON, which are data. They cover 14 of the 24 web systems, plus Spectrum and what Orbit, Warp and Compound generate from |
| An agent writes DTCG | Yes, for everything else. Works today |
| An adapter others can write | Later, in [issue 179](https://github.com/mikepaggi/Screens/issues/179). Its output is DTCG too, so nothing here gets in its way |
| Start without tokens and promote values | Stays, for apps that have no system. It doesn't describe one that exists |

**Why not parse code?** Swift, Kotlin and theme objects in JavaScript compute
values, so reading them properly means running them, and setup never runs code
from a repository. Each parser would also cover only a few systems. Color sets
and Android XML are plain data, so they come first if people ask.

## Answers to the open questions

**Which sources matter most?** CSS variables, then older Style Dictionary JSON.

**How do imported tokens stay up to date?** Import again, and review the
difference in git. This works because importing the same file name replaces the
whole file, which also means that changes made in it by hand are lost. So:

- An imported file is treated as generated. Your own tokens and scopes go in
  another file. A token at the same path in a later file wins.
- Import lists the tokens that it adds, changes and removes, and stops when the
  file was changed since the last import. A removed token that a screen uses is already an
  error.

**Should a token say where it came from?** Two things, both in `$extensions`,
which DTCG tools keep:

- **The file** gets its source once, on its top group. On each token it would
  add lines to every diff and say the same thing.
- **A token** is marked only when its value was inferred, such as measured from a
  screenshot. No mark means it was read from the source.

The key is [`io.github.mikepaggi.screens.source`](../../spec/format-v0.md#where-tokens-are-from).
It has the files, and the package and version when there is one. It has no date, so
importing the same file again changes nothing; git has the date. A fingerprint tells
whether the file was changed since. It covers the whole file, as one for each token
would add a line to every diff.

**Is web or native saved?** No. Setup uses it to suggest values, and those are
what gets saved. The values also differ within native: a control is at least
28 points on a Mac, 44 on an iPhone and 48 on Android, so "native" alone would
not be enough to choose one. A saved platform could also disagree with the
values, or with a project for both.

**What differs between web and native?**

| | Web | Native | Where it goes |
| --- | --- | --- | --- |
| Units | `px`, `rem` | pt, dp, sp | All are the same number. `rem` counts as 16, and pt, dp and sp are written as `px` |
| Text size | Scales with `rem` | Scales with Dynamic Type or sp | `--text-scale` previews both |
| Touch target | 44 | 28, 44 or 48 | `rules.minTouchTarget` |
| Breakpoints | 768, 1024 | Android 600 and 840; none on iPhone | `breakpoint` tokens |
| Fonts | Files or a system stack | Often the system font | `fontFamily`, and files in `assets/` |
| Dark colors | A selector or `light-dark()` | An appearance or `values-night` | A mode |
| Framework | React, Vue | SwiftUI, Compose | `code` on components, which stays keyed by framework: it says how to import one |

**What should the app show when it can't read the tokens?** The files it
recognized, by name, and what to do: "Colors are in `Assets.xcassets` (79 color
sets). Screens can't read these. Ask an agent to convert them, or start without
tokens." Recognizing a file only needs its name. The CLI and MCP server show the
same, so an agent that sets up a project knows to offer it.

## Accessibility

- Imported colors go through the same contrast checks as others. The checks run
  on layers, so a palette with no screens yet has nothing to report.
- Skipped and inferred tokens are listed in words, with a reason, and never shown
  by an icon or color alone.
- An inferred color can pass a contrast check that the real one fails. This is
  the main reason to mark it.

## Follow-up issues

In the order to do them:

| | Change | Format change | Issue |
| --- | --- | --- | --- |
| 1 | CSS import: fix the two bugs above, and don't lose a name that is also a group | None | [253](https://github.com/mikepaggi/Screens/issues/253) |
| 2 | Read DTCG's `$root`, which 1 needs for those names | Yes: the spec gains `$root` | [252](https://github.com/mikepaggi/Screens/issues/252) |
| 3 | Refuse a `$value` that is an object of modes, and say what to do about JSON that isn't DTCG | None | [254](https://github.com/mikepaggi/Screens/issues/254) |
| 4 | CSS import: make a mode from dark selectors and `light-dark()` | None | [255](https://github.com/mikepaggi/Screens/issues/255) |
| 5 | Import Style Dictionary's older JSON | None | [256](https://github.com/mikepaggi/Screens/issues/256) |
| 6 | Setup names token sources it recognizes but can't read, in the app, CLI and MCP server | None | [257](https://github.com/mikepaggi/Screens/issues/257) |
| 7 | Import again: show what changes first, and record the source | A new `$extensions` key | [258](https://github.com/mikepaggi/Screens/issues/258) |
| 8 | An MCP tool for importing tokens. Agents need the CLI for it today | None | [259](https://github.com/mikepaggi/Screens/issues/259) |

## Not checked

- In-house design systems, and paid or private ones.
- Figma files and docs sites as a source. Both would go through an agent.
- How often agents get values wrong on a source harder than color sets.
- The counts of names come from a script that reads the CSS with a pattern, so
  they can be a few off.
