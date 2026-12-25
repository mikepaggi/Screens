# Decision: sections and exploration on the canvas

Status: accepted, 2026-12-22. The [plan](#plan) is built, except for step 8, which was dropped. Covers
[issue 35](https://github.com/mikepaggi/Screens/issues/35) (sections) and
[issue 13](https://github.com/mikepaggi/Screens/issues/13) (exploration).

## Recommendation

**Store the two separately, and show them on one canvas.**

- **Exploration is a folder.** A screen in `explorations/` may use raw colors
  and sizes. One in `screens/` follows the project's rules, as today. Promoting
  a screen checks it, then moves the file.
- **A section is a small file** in `sections/` that names a group of screens and
  holds its notes. It never changes the rules, so a variation can sit beside the
  production screen it is for.
- **The production screen is always the final one.** An exploration records which
  screen it explores, so an agent can tell
  [which one to use](#which-screen-is-final).
- **Accessibility stays on in exploration,** with one allowance: a problem seen
  only in a mode the screen isn't set to, such as dark, is a warning until
  promotion.
- **Build exploration first.** It needs no new canvas. Sections as issue 35
  describes them do: **the canvas shows one screen at a time today**, and showing
  several is the largest piece of this work.

## What was decided

1. **Model: B, separate storage.** [A and C](#three-models) are kept below for the
   record.
2. **Accessibility errors still block edits in exploration,** in the modes the
   screen is set to. Warnings until promotion would allow looser sketching, but
   leave more to fix later.
3. **A section may mix production and exploration,** each screen labeled.
   Promoting a screen leaves it in its section.
4. **Placement is automatic.** Free placement needs coordinates, brings more
   conflicts, and makes reading order a guess. Layers inside an exploration can
   be placed freely either way.
5. **The multi-screen canvas waits.** Decide after step 5 of the [plan](#plan),
   once exploration and sidebar sections have been used on a real project.
   *Update, 2026-12-22:* the go-ahead for step 6 came right after step 5, before
   that use. Step 6 changes nothing people see.
6. **An exploration names the screen it explores,** in `explores`. Being in
   `screens/` is what makes a screen final. There is no separate "final" mark,
   which could disagree with the folder.

## How it works today

| | Today |
| --- | --- |
| Canvas | One screen. Show All puts that screen's breakpoints side by side, not other screens |
| Order | `screens` in `screens.json`, changed by dragging in the sidebar. Unlisted screens follow by file name |
| Position | Not stored anywhere |
| Comments | In the screen's file, on a layer, point or area of that screen. Nothing can hold a note about several screens |
| Rules | One set for the project. With `strictTokens` on, a raw value is an error. With it off, it isn't reported at all |
| Edits | An edit that adds an error to its screen is undone, unless forced. Warnings never block |

## What people would do

**A designer tries two checkouts.** They right-click Checkout and choose Explore
a Copy. "Checkout B" opens, marked Exploration. They try a raw orange
divider, which gets a warning and is kept. Pale gray text is still refused. They choose Promote,
see two raw values to replace, pick tokens, and replace Checkout.

**An agent is asked for three options.** It creates three explorations from
`checkout`. Each reply says `"area": "exploration"` and `"explores": "checkout"`,
and lists raw values as warnings. It can't promote by accident: that is a
separate tool, described as "only when the person asks".

**A designer groups a flow.** On Welcome they choose New Section, name it
"Onboarding flow", move Sign up and Verify into it, and add the note "Three steps
at most". An agent asked to "tidy the onboarding flow" now knows which screens
that means, and reads the note.

## Three models

| | A. One shared model | B. Separate (chosen) | C. Boards |
| --- | --- | --- | --- |
| Idea | A section has a kind. Its kind sets the rules for its screens | A folder sets the rules. Sections only group | Pages, each a free canvas with its own rules |
| Variation beside its production screen | No, they need different sections | Yes | Only if the board mixes rules |
| Promoting, in git | One ID moves between two lists | The file moves to `screens/` | A frame moves between boards |
| Review production only (`CODEOWNERS`) | No, all files are in `screens/` | Yes, by folder | No |
| A Screens build from before the change | With `strictTokens` on, reports raw values in explorations as errors, so CI fails | Ignores explorations | Same as A |
| Needs the new canvas first | For sections | For sections drawn on the canvas | For everything |

The JSON below is illustrative. What was built is in the
[file format](../../spec/format-v0.md#sections-sectionsidjson).

### A. One shared model

```json
{
  "format": "screens/0",
  "id": "checkout-ideas",
  "name": "Checkout ideas",
  "kind": "exploration",
  "screens": ["checkout-b", "checkout-c"]
}
```

Dragging a screen out of this section promotes it. That is one idea to learn, but
a screen's rules now depend on another file, and regrouping can promote. To be
safe, a screen in no section, or in two, counts as production.

### B. Separate storage, one canvas

```
explorations/checkout-b.json   same document as a screen, plus "explores": "checkout"
sections/onboarding.json       below
```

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

- Order still comes only from `screens.json`. A section stands where its first
  screen does, and moving it moves its screens there.
- There are no coordinates. The canvas places everything in order, with `columns`
  screens to a row. A note follows a screen, so it has a place in the reading
  order.

Moving "Onboarding flow" ahead of Home is a diff in one file:

```diff
   "screens": [
-    "home",
     "welcome",
     "sign-up",
     "verify",
+    "home",
     "settings"
```

Promoting shows as a move, plus whatever was fixed:

```
rename {explorations => screens}/checkout-b.json (99%)
```

### C. Boards

```json
{
  "format": "screens/0",
  "id": "checkout-ideas",
  "name": "Checkout ideas",
  "rules": "exploration",
  "frames": {
    "checkout-b": { "x": 0, "y": 0 },
    "checkout-c": { "x": 510, "y": 0 }
  }
}
```

This is the freest, and closest to pages in other tools. But a screen on two
boards has two sets of rules, and VoiceOver order has to be guessed from
positions.

### When two people move things

We merged small examples with git:

| Two people... | Result |
| --- | --- |
| Move different screens in the order | Merges |
| Move the same screen in the order | Merges, but lists it twice. `screen-order` warns, and the sidebar would show it twice, which needs fixing first |
| Add different screens at one spot in a section | Git conflict. The app's merge should keep both, as it does for other ID lists |
| Put one screen in two sections (A, B) | Merges, because they are two files. Needs a new warning. The first section by ID keeps it |
| Promote a screen, and edit it (B) | Merges. The edit follows the moved file |
| Drag the same frame (C) | Conflict on `x` and `y`, for a person to settle |

### Old files, and old builds

Old projects load unchanged in all three models. Old builds are the harder case,
because they reject fields they don't know. We tried it:

- A new field in `screens.json` stops the **whole project** from opening.
- A new field in a screen file drops that screen, with a `parse` error.
- New folders are ignored. An exploration listed in `screens.json` gets a
  `screen-order` warning.

So B adds only folders, and no fields to existing files. `explores` is allowed only
in `explorations/`, which old builds ignore, and promoting removes it.

### How agents know where they are

- `screens_project` lists each screen's `area` (`production` or `exploration`)
  and `section`, and the sections with their notes.
- `screens_get_screen`, `screens_inspect_screen`, `screens_selection` and every
  edit reply include `area`. In B the file path says it too, for agents that read
  files directly.
- `screens_new_screen` takes `area` and `from`. The default stays production.
  Exploring a copy sets `explores`.
- IDs are unique across both folders, so other tools need no new parameter.

### Which screen is final

Several versions of a screen can sit side by side, so position never says which
one counts. Two questions have separate answers:

| | Which screen | Used for |
| --- | --- | --- |
| **Active** | The one open or selected in the app, from `screens_selection` | "Make this bigger". The edit goes there, even in an exploration |
| **Final** | The production screen, in `screens/` | "Build the checkout page". Agents use it unless the person names an exploration |

- **From an exploration:** replies that include `area` also include `explores`, the
  ID of the final screen. A copy of an exploration explores the same screen, so
  the answer is always one step away.
- **From a production screen:** `screens_project` and `screens_get_screen` list its
  `explorations`.
- **A new idea has no `explores`.** Replies say there is no final screen yet, and
  agents ask before building from it.
- **A missing screen is a warning.** If `explores` names a screen that isn't in
  `screens/`, `screens validate` says so.
- **The rule goes where agents read it:** the MCP server's instructions and the
  `screens_selection` description.

Final means "the version to use", not "approved" or "ready to build". That would
be a separate status, and isn't part of this design.

## What exploration relaxes

| Check | Exploration | Why |
| --- | --- | --- |
| Raw values (`raw-value`) | Warning, when `strictTokens` is on | The point of exploring. Still listed, so promotion holds no surprises |
| Accessibility, as shown, at every breakpoint | **Same as production** | Contrast, names, labels and target size are cheapest to fix while exploring, and winning ideas get copied |
| Accessibility, only in other modes | Warning | A raw white background fails contrast in dark mode. As an error, that would block most raw colors |
| Unknown tokens and components, bad values, duplicate IDs, layout | **Same as production** | The screen can't be drawn correctly |
| Components | **Same as production** | They are shared. Making one from an exploration must check it for raw values, which nothing does today |

**Promoting:**

1. Checks the screen with production rules, at every breakpoint and in every
   mode, and lists what to fix. It must have no errors at all, and there is no
   `force`.
2. Moves the file and removes `explores`, keeping its ID, comments and section, as
   one undo step.
3. Or replaces a production screen, keeping that screen's ID, name and `code`
   link, and both screens' comments. This is the default when `explores` is set.
   Other explorations of that screen still point to it.

`screens validate` checks explorations too. `screens export` leaves them out
unless asked.

## Accessibility of the feature

- **Create:** New Section and Explore a Copy are menu items with shortcuts.
- **Move:** Move Up, Move Down and Move to Section, also as VoiceOver actions,
  which say where it landed.
- **Resize:** Return on a section's edge handle, then arrows, changes the screens
  per row. To VoiceOver it is a slider: "Screens per row, 3".
- **Names and order:** "Onboarding flow, section, 3 screens", then its screens
  and notes in order. A screen reads "Checkout B, exploration of Checkout". Only
  the open screen exposes its layers, so the canvas stays short to move through.
- **Not by color alone:** explorations have a text label and a dashed outline.
  Increase Contrast thickens outlines and strengthens labels. Reduce Motion skips
  the move animation.

## Showing several screens at once

The Metal renderer already draws a list of frames, which is how Show All works.
The rest assumes one screen:

- **Drawing** laid screens out again on every redraw, until step 6. 23 screens, 20 of them with
  200 layers, took 57 ms to lay out in `screens bench`, against about 16 ms for a
  smooth frame. Step 6 added a cache, and skips what is off screen.
- **Editing:** selection is a layer ID with no screen. Comment pins, spacing
  handles, path editing, outside-change outlines and VoiceOver all read the one
  open screen, across about ten Swift files.

**Size:** four pull requests, about half of all the work here, judging from the
code. Editing should stay in one active screen, picked by a click or Return, as
Show All does for breakpoints. That avoids rewriting selection.

## Plan

**The smallest useful version is steps 1 to 3:** explore, stay out of production,
promote. Steps 4 and 5 give agents and the sidebar sections. Steps 6 to 9 are the
canvas. We can stop after any group.

| | Pull request | Main files |
| --- | --- | --- |
| 1 | Load `explorations/`, relax its rules, report `area`, `explores` and `explorations`, create from a copy | `spec/format-v0.md`; core `project.rs`, `validate.rs`, `resolve.rs`, `edit.rs`, `git.rs`, `review.rs`; ffi `commands.rs`; mcp `lib.rs`; cli `main.rs`; `docs/` |
| 2 | Promote, and replace | core `edit.rs`; ffi `commands.rs`; mcp `lib.rs`; cli `main.rs`; `docs/` |
| 3 | Mac: Exploration group in the sidebar, canvas label, Promote sheet | `Sidebar.swift`, `DocumentModel.swift`, `CanvasView.swift`, `ScreensApp.swift`, a new sheet; `docs/mac-app.md` |
| 4 | Section files, checks, commands and tools | `spec/` with a new schema; core `model.rs`, `project.rs`, `validate.rs`, `edit.rs`, `git.rs`, `merge.rs`; ffi, mcp, cli |
| 5 | Mac: sections and notes in the sidebar | `Sidebar.swift`, `DocumentModel.swift`, a new file |
| 6 | Lay out and draw all screens, with a cache | ffi `commands.rs`, `lib.rs`; render `metal.rs`, a new file; core, a new file; `bench/budgets.json` |
| 7 | Mac: All Screens view, to look and to pick one | `CanvasView.swift`, `DocumentModel.swift`, `ContentView.swift`, `Core.swift`, a new file |
| 8 | Dropped, see below. Mac: edit the active screen in that view | `CanvasView.swift`, `Comments.swift`, `PathCanvas.swift`, `SpacingHandles.swift`, `OutsideChanges.swift` |
| 9 | Mac: create, move and resize sections (#173) and show notes (#174) on the canvas | `CanvasView.swift`, a new file |

**Step 8 was dropped** on 2026-12-22 (#172). Opening a screen from All Screens to
edit it, then going back with the toolbar's back button, is enough. Step 9 does
not depend on it.

Other branches are changing the CLI, MCP server and Mac app. Start step 1 once
they land, as it touches many of the same files.

## How we checked

We read the code at commit `9bffb38`, and ran the load tests and `screens bench`
with a release build from 21 December. Merges used git on small files. We didn't
run the app's own merge on section files, build a prototype, or try any of this
with VoiceOver.
