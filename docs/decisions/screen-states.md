# Decision: screen states and behavior

Status: proposed, 2026-12-26. For
[issue 158](https://github.com/mikepaggi/Screens/issues/158).
Not built: the format, app, CLI and MCP server are unchanged. Merging this
accepts the approach.

## Decision

- **A screen's states are overrides on that screen,** stored as breakpoints are:
  only what differs. A state that looks completely different names another screen.
- **State names are a suggested list,** and a team can add its own.
- **Behavior is short text attached to layers,** plus links to the screen or state
  that comes next. It is for people and agents to read. Screens never runs it.
- **Component states are a separate mechanism,** beside variants. An instance says
  which one it shows.
- **Nothing warns about missing states** until a team asks for it. Agents can always
  see which ones nobody has described.

## The example

The Rooms screen of the multi-brand example, with three states added
([rooms.json](../../bench/screen-states/rooms.json)):

| Normal | Loading | Empty | Error |
| --- | --- | --- | --- |
| ![Two room cards, each with a price and a Choose button](../images/states-ready.png) | ![Finding rooms, above two gray placeholder cards](../images/states-loading.png) | ![No rooms free on these dates, with a Change dates button](../images/states-empty.png) | ![We couldn't load the rooms, with a Try again button](../images/states-error.png) |

```json
"states": {
  "empty": {
    "when": "The search worked, and no room is free on the dates.",
    "announce": "No rooms free on these dates",
    "overrides": { "rooms": { "visible": false }, "none": { "visible": true } }
  },
  "error": {
    "when": "The rooms could not be fetched, or took longer than 10 seconds.",
    "focus": "problem-title",
    "overrides": { "rooms": { "visible": false }, "problem": { "visible": true } }
  },
  "signed-out": { "notNeeded": "Signing in is only asked for when booking." }
},
"behavior": {
  "notes": ["The whole page scrolls when the rooms don't fit. Nothing sticks."],
  "layers": {
    "garden/choose": { "action": "Starts a booking for this room.", "goesTo": "booking" },
    "retry": { "action": "Fetches the rooms again.", "shows": "loading" }
  }
}
```

The layers a state adds, such as `none`, are in the screen's normal `children`
with `visible: false`, as layers for one breakpoint are today.

## Screen states

**The suggested names:**

| Name | The screen when |
| --- | --- |
| `loading` | Its content is on the way |
| `empty` | Everything worked, and there is nothing to show |
| `error` | Its content could not be fetched |
| `partial` | Some of the content is there, and some is missing or failed |
| `offline` | The device has no connection |
| `no-permission` | The person is signed in, but may not see this |
| `signed-out` | The person has to sign in first |

The screen's own design is the normal state, called `default`. No state can take
that name. Any other name works, such as `empty-search`, and must have a `when`.

**The fields:**

| Field | Meaning |
| --- | --- |
| `when` | What causes the state, in a sentence |
| `overrides` | Layer id to the fields that change, with the rules breakpoints have |
| `screen` | Instead of `overrides`: the id of the screen shown in this state |
| `notNeeded` | Instead of everything else: why this screen never has the state |
| `announce` | What a screen reader announces when the state appears, without moving focus |
| `focus` | The layer that gets focus when the state appears. Left out, focus stays where it is |

So each suggested state of a screen is one of four things: designed, described
with only a `when`, not needed, or not mentioned.

**Rules:**

- **One state at a time.** If two can happen together and look different, that is a
  state of its own.
- **With breakpoints:** the normal design, then the breakpoints up to the width,
  then the state. The state wins, so a layer it hides stays hidden at every width.
  Layers that only a state shows can still change at breakpoints: the placeholders
  above sit side by side from `md`.
- **With token modes and languages:** no connection. Each state can be shown in any
  of them, and a state can't set a mode.
- **Checks:** every state is checked at every breakpoint like the normal design.
  This is needed: with text too pale to read in the error state only, the normal
  design passed and the state failed.
- **Words** in `announce` can be [string references](translations.md), as people hear
  them. `when`, `notNeeded` and behavior are notes for the team, and stay plain.

## Behavior

`behavior.notes` is about the whole screen. `behavior.layers` is keyed by layer id,
which can be inside an instance, as `garden/choose` is.

| Field | Meaning |
| --- | --- |
| `action` | What happens when the control is used |
| `goesTo` | The id of the screen that opens |
| `shows` | The state this screen changes to |
| `rules` | What input is accepted, one rule in each entry |
| `notes` | Anything else, such as what sticks or what animates |

**Where it stops.** One control has one result, in words. There are no conditions,
variables, timers or data. If the text needs an "if" for more than one case, it
belongs in the team's spec, linked from a note. Motion is left to
[issue 43](https://github.com/mikepaggi/Screens/issues/43).

## Component states

The suggested names are `hover`, `pressed`, `focus`, `disabled`, `selected` and
`invalid`. **This part is reasoned from the format, not tried in an example.**

```json
"states": {
  "focus": { "overrides": { "button": { "stroke": "{color.focus}", "strokeWidth": "{border.width.focus}" } } },
  "disabled": {
    "overrides": { "button": { "fill": "{color.surface.subtle}" } },
    "variants": { "variant": { "secondary": { "button": { "stroke": null } } } }
  }
}
```

- **Why not an enum prop with variants?** A variant is one choice the code passes in.
  Hover, focus and pressed are not passed in; the platform sets them, and several can
  be true at once. As a prop, every one would show up in the code binding.
- **What it takes from variants:** the same overrides, applied after them. `variants`
  inside a state covers a variant that needs its own look.
- **Several at once** apply in a fixed order, later ones winning: `selected`,
  `invalid`, `hover`, `focus`, `pressed`, `disabled`.
- **An instance shows one** with `"state": "disabled"`. A screen state can override
  that, so a button can be disabled while the screen is loading.
- **Web or native?** The names are the same for both. `hover` is for anything with a
  pointer, including iPad and Mac. An app without one leaves it out.

## Missing states

`screens_inspect_screen` lists what each suggested state is: designed, described,
not needed or not mentioned. That is information, not a warning.

A team that wants a check adds `"requiredStates": ["loading", "empty", "error"]` to
`rules` in `screens.json`. A production screen that doesn't design one, or say why it
isn't needed, then gets the warning `state-missing`. Explorations don't.

It is off by default because a static screen has no loading state, and a warning
on every screen teaches people to ignore warnings.

## Accessibility

- **Every state gets the checks the normal design gets,** including headings, names
  and target sizes.
- **Status messages.** A designed state with neither `announce` nor `focus` gets a
  warning, because someone using a screen reader may never learn that the screen
  changed ([WCAG 4.1.3](https://www.w3.org/WAI/WCAG22/Understanding/status-messages.html)).
- **Focus must be visible.** A component with an interactive role and no `focus` state
  gets a warning
  ([2.4.7](https://www.w3.org/WAI/WCAG22/Understanding/focus-visible.html)). It is a
  warning so that existing projects keep passing.
- **Not by color alone.** `selected` and `invalid` that change only colors get a warning
  ([1.4.1](https://www.w3.org/WAI/WCAG22/Understanding/use-of-color.html)).
- **Disabled controls:** low contrast is a warning, not an error, as WCAG
  [exempts them](https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum.html).

## Why not the other options

| | Overrides (chosen) | A screen for each state | Notes only |
| --- | --- | --- | --- |
| The example's size | 389 lines, with behavior | 1,279 lines in four files, without it | Not measured |
| Changing the title | One edit | Four, which can drift apart | One edit |
| Can be drawn and checked | Yes | Yes | No |
| A state that looks completely different | Awkward, so `screen` covers it | Natural | Only described |
| What it costs | Hidden layers in the screen's file | Many files | Builders guess the look |

## What we tested

**Drawing and checking.** [apply.mjs](../../bench/screen-states/apply.mjs) turns each
state into a screen that today's Screens can read. All four pass `validate` with no
errors or warnings, at all three widths and in every mode.

**A fresh agent.** We gave [15 questions](../../bench/screen-states/ask.mjs) and one
screen file to agents with no tools and no explanation of the format, and told them to
answer "not specified" rather than guess. Three runs each:

| Right answers of 45 | With states and behavior | Today's file |
| --- | --- | --- |
| Claude Haiku 5.5 | 43 | 45 |
| Claude Sonnet 5.6 | 45 | 45 |

- **The scores can't be compared across columns.** For today's file, the right answer
  to all 15 is "not specified". With the proposal, 12 have a real answer.
- Three questions had no answer in either file: offline, the pressed button, and a
  booking that fails. No agent made one up.
- Both misses were Haiku saying "not specified" when asked what sticks while
  scrolling, though a note says nothing does. It missed a note; it didn't guess.
- We first counted two answers for today's file as wrong because they said "the file
  does not say" in other words, and corrected the grading.

This shows that the names explain themselves on one small screen. It doesn't show how
well agents write states, or build from them.

**Older versions of Screens** can't open a screen with these fields: `unknown field
states`. So they are written only when used.

## Answers to the open questions

| Question in the issue | Answer |
| --- | --- |
| One mechanism or two? | Two, with the same overrides. Component states sit beside variants |
| Fixed list, free names or suggested? | Suggested, and can be extended |
| With breakpoints and modes? | The state applies after breakpoints. Modes are separate |
| Warn about missing states? | Only if the team lists them in `requiredStates`. `notNeeded` says one doesn't apply |
| How much behavior? | One result for each control, in words, with no conditions |
| Does hover depend on web or native? | On having a pointer, not on the platform |

## Order of work

1. **Format and core:** screen states and behavior, with checks. Everything else
   needs it.
2. **CLI and MCP server:** show, draw, export and edit a state.
3. **Mac app:** a state picker beside the breakpoints.
4. **Component states:** their own format change, after 1.

## Not checked

- Screens with many states, where hidden layers could make the file hard to read.
- A layer that needs a different value in a state at each width. For now, use a layer
  that only the state shows.
- How two people's changes to one state merge.
- Whether `validate` stays fast. Each state adds a layout pass for each breakpoint.
- Agents that aren't Claude.
