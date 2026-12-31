# What each app supports

What works in Screens on Mac, iPad, Windows and Linux, and where the code for it is.
Checked against the code on `main` at `0ab14ae`, 2026-12-30.

A pull request that changes what an app supports [updates this page](#keeping-this-page-current).

## At a glance

| Platform | What there is | Biggest gaps |
| --- | --- | --- |
| **Mac** | The full app. macOS 26 or newer | Nothing below is missing |
| **iPad** | An app for looking at projects and commenting on them. iPadOS 26 or newer. Never run on a real iPad | All editing, git, creating projects, tokens and components, checks, export |
| **Windows** | An early app: looks at screens, edits text, opacity and paths, captures pages, and has git | On `main`: drawing and moving layers, most of the inspector, tokens and components, comments, modes, languages. [Four open pull requests](#windows-work-in-review) add much of this |
| **Linux** | No app ([issue 21](https://github.com/mikepaggi/Screens/issues/21)). The [command line tool](cli.md) and [MCP server](mcp.md) | An app |

## How to read the tables

| Word | Means |
| --- | --- |
| **Yes** | In the code on `main` |
| **Partly** | Some of it, with what is there or missing |
| **In review** | In an open pull request, not on `main` |
| **Planned** | An issue is open for it, and no code yet |
| **Next** | Agreed for iPad, as a [step after the first version](decisions/ipad.md#after-the-first-version). No code yet |
| **Later** | Not decided yet. For iPad, [git and what needs it](decisions/ipad.md#after-the-first-version) wait for a test on a real iPad |
| **Undecided** | Missing, and no issue or decision says whether it will come |
| **Not planned** | Decided against, with a link to why |

**These words are about the code, not about testing.** What was tried on each platform is
under [Tested](#tested).

The **Linux** column is what the command line tool (CLI) and MCP server do. Both also
run on Mac and Windows. "n/a" is for things only an app has. There is no CLI or MCP server
on iPad.

## Projects

| Feature | Mac | iPad | Windows | Linux |
| --- | --- | --- | --- | --- |
| Open a project | Yes | Yes, from Files | Yes | Yes |
| Open the last one again at launch | Yes | Yes | No | n/a |
| Create a project, with what was found in an app's folder | Yes | Next | Partly: takes the suggested platforms, tokens and first screens as they are. Choosing them is in review ([#425](https://github.com/mikepaggi/Screens/pull/425)) | Yes |
| Add a platform | Yes | Next | In review ([#425](https://github.com/mikepaggi/Screens/pull/425)) | Yes |
| Create a screen | Yes | Next | In review ([#412](https://github.com/mikepaggi/Screens/pull/412)) | Yes, MCP |
| List screens, sections and explorations | Yes | Yes | Partly: sections are a filter, and their notes don't show | Yes |
| Edit and reorder sections and notes | Yes | Next | In review ([#425](https://github.com/mikepaggi/Screens/pull/425)) | Yes |
| Explore a copy, promote it | Yes | Next | In review ([#425](https://github.com/mikepaggi/Screens/pull/425)) | Yes |
| Show changes made outside the app | Yes, with outlines and Undo | Partly: a note and marks in the sidebar. No outlines or Undo | Partly: reloads without saying so. The rest is in review ([#425](https://github.com/mikepaggi/Screens/pull/425)) | n/a |

## Canvas

| Feature | Mac | iPad | Windows | Linux |
| --- | --- | --- | --- | --- |
| Draw a screen | Yes, Metal | Yes, Metal | Yes, Direct3D 12 or CPU | Yes, to PNG on the CPU |
| Pan and zoom | Yes | Yes: touch, trackpad, keys and buttons | In review ([#412](https://github.com/mikepaggi/Screens/pull/412)). On `main` the screen is always fitted | n/a |
| Select a layer | Yes | Yes | Yes | n/a |
| Layers list | Yes | Next | Yes | Yes, as JSON |
| All Screens on one canvas | Yes | Partly: looking and picking, not rearranging | In review ([#425](https://github.com/mikepaggi/Screens/pull/425)) | n/a |
| Play Lottie and GIF images | Yes | No: shows the still frame. Next | Partly: plays. Pause and playback settings are planned ([#407](https://github.com/mikepaggi/Screens/issues/407)) | Still frame |

## Editing

| Feature | Mac | iPad | Windows | Linux |
| --- | --- | --- | --- | --- |
| Undo and redo | Yes | Next, with editing | Yes | Use git |
| Add, move and resize layers | Yes | Next | In review ([#412](https://github.com/mikepaggi/Screens/pull/412)) | Yes |
| Copy, paste, duplicate, group, reorder, delete | Yes | Next | In review ([#412](https://github.com/mikepaggi/Screens/pull/412)) | Partly: no clipboard |
| Edit text | Yes, on the canvas | Next | Partly: in a dialog. On the canvas is in review ([#412](https://github.com/mikepaggi/Screens/pull/412)) | Yes |
| Links and styles in part of a text | Yes | Next | Planned ([#407](https://github.com/mikepaggi/Screens/issues/407)) | Yes, as [marks](../spec/format-v0.md#links-and-styles-in-a-text) in the text |
| Draw with a pen or pencil | Yes | Next, with Apple Pencil | Planned ([#407](https://github.com/mikepaggi/Screens/issues/407)) | n/a |
| Edit the points of a path | Yes, on the canvas | Next | Partly: with numbers in a dialog | Yes, MCP |
| Combine shapes | Yes | Next | Planned ([#407](https://github.com/mikepaggi/Screens/issues/407)) | Yes |

## Inspector and checks

| Feature | Mac | iPad | Windows | Linux |
| --- | --- | --- | --- | --- |
| See a layer's properties | Yes | Next | Yes, as text | Yes |
| Edit size, position, fill, outline, fonts and auto layout | Yes | Next | Partly: opacity only. The rest is in review ([#422](https://github.com/mikepaggi/Screens/pull/422)) | Yes |
| Spacing handles on the canvas | Yes | Next | In review ([#422](https://github.com/mikepaggi/Screens/pull/422)) | n/a |
| See errors and warnings | Yes, and go to the layer | Next | Partly: a list of messages. Going to the layer is in review ([#422](https://github.com/mikepaggi/Screens/pull/422)) | Yes |
| Edit accessibility names and roles | Yes | Next | In review ([#422](https://github.com/mikepaggi/Screens/pull/422)) | Yes |

## Components, design systems and tokens

| Feature | Mac | iPad | Windows | Linux |
| --- | --- | --- | --- | --- |
| Attach, replace or detach a shared design system | Yes | Next. Shows projects that use one, and says when it can't be reached | Yes | Yes |
| Browse components, tokens and where they are used | Yes | Next | In review ([#424](https://github.com/mikepaggi/Screens/pull/424)) | Yes |
| Choose a token for a field | Yes | Next | In review ([#424](https://github.com/mikepaggi/Screens/pull/424)) | Yes |
| Make a component, place it, set its props | Yes | Next | In review ([#424](https://github.com/mikepaggi/Screens/pull/424)) | Yes |
| Edit how a component looks in each state | Yes | Next | In review ([#424](https://github.com/mikepaggi/Screens/pull/424)) | Yes |
| Slots | Yes | Next | In review ([#424](https://github.com/mikepaggi/Screens/pull/424)) | Yes |

## Breakpoints, states, modes and languages

| Feature | Mac | iPad | Windows | Linux |
| --- | --- | --- | --- | --- |
| Show a breakpoint | Yes | Yes | Yes | Yes |
| Show every breakpoint side by side | Yes | Yes | No. Undecided | No: one picture each |
| Add or remove a breakpoint | Yes | Next | Partly, in review: adding one ([#422](https://github.com/mikepaggi/Screens/pull/422)) | Yes, MCP |
| Show a screen's state | Yes | Yes | Yes | Yes |
| Create, rename and remove states, and edit behavior | Yes | Next | In review ([#425](https://github.com/mikepaggi/Screens/pull/425)) | Yes, MCP |
| Preview token modes, such as dark | Yes | Yes | In review ([#424](https://github.com/mikepaggi/Screens/pull/424)) | Yes |
| Save a mode on a frame | Yes | Next | In review ([#424](https://github.com/mikepaggi/Screens/pull/424)) | Yes |
| Preview a language, the test languages and right-to-left | Yes | Yes | Planned ([#407](https://github.com/mikepaggi/Screens/issues/407)) | Yes |
| Edit strings and translations | Yes | Next | Planned ([#407](https://github.com/mikepaggi/Screens/issues/407)) | Yes |
| Outline text boxes that overflow | Yes | Next | Planned ([#407](https://github.com/mikepaggi/Screens/issues/407)) | Partly: `validate` lists them |

## Comments, git and pull requests

| Feature | Mac | iPad | Windows | Linux |
| --- | --- | --- | --- | --- |
| Read, add, answer and resolve comments | Yes | Yes | In review ([#425](https://github.com/mikepaggi/Screens/pull/425)) | Yes, MCP |
| Copy comments as a request for an agent | Yes | Yes | In review ([#425](https://github.com/mikepaggi/Screens/pull/425)) | n/a |
| Commit, discard, branch, pull and push | Yes | Later. iPadOS doesn't let an app run `git` ([why](decisions/ipad.md#how-changes-get-back-to-git)) | Yes | Use git |
| Compare with an earlier version | Yes | Later | Partly: before and after pictures with a list. Outlines are planned ([#407](https://github.com/mikepaggi/Screens/issues/407)) | Use git |
| Resolve conflicts | Yes, with both versions drawn | Later, with git | Partly: a choice for each, not drawn ([#407](https://github.com/mikepaggi/Screens/issues/407)) | Use git |
| Open, review and merge pull requests | Yes | Later. Needs GitHub's API | Yes | Use `gh` |
| Move to a surrounding repository's history | Yes | Not planned while there is no git | Planned ([#407](https://github.com/mikepaggi/Screens/issues/407)) | n/a |

## Import, export and agents

| Feature | Mac | iPad | Windows | Linux |
| --- | --- | --- | --- | --- |
| Capture screens from a running web app | Yes | [Not planned](decisions/ipad.md#what-the-first-version-does) | Partly: one page at a time, and misses late content and sign-in windows ([#393](https://github.com/mikepaggi/Screens/issues/393), [#407](https://github.com/mikepaggi/Screens/issues/407)) | Yes, with [a script you run in a browser](cli.md#capture-script) |
| Export a screen as PNG or SVG | Yes | Next | In review ([#412](https://github.com/mikepaggi/Screens/pull/412)) | Yes |
| Import SVG | Yes | Next | In review ([#412](https://github.com/mikepaggi/Screens/pull/412)) | Yes |
| Show how to connect an agent | Yes | [Not planned](decisions/ipad.md#decision): agents stay on the computer | Yes | Yes, `screens mcp setup` |
| Tell an agent what is selected | Yes | Not planned, as above | Yes | Reads it |

## Keyboard and accessibility

| Feature | Mac | iPad | Windows | Linux |
| --- | --- | --- | --- | --- |
| Screen reader reads the canvas in reading order | Yes, VoiceOver | Yes, VoiceOver | Yes, Narrator | n/a. `screens a11y` prints it |
| Everything it does works from a keyboard | Yes | Partly known: the canvas and menus have keys, few of them tried | Yes | Yes |
| Larger text in the app | Yes, in Settings | Yes, Dynamic Type | Yes, Windows' text size. A setting for the inspector is in review ([#422](https://github.com/mikepaggi/Screens/pull/422)) | n/a |
| More contrast | Yes | Yes | Partly: theme colors. A clearer outline is in review ([#412](https://github.com/mikepaggi/Screens/pull/412)) | n/a |
| Reduced motion | Yes | Nothing on the canvas moves by itself | Yes: images stay still | n/a |

## Tested

| | Automated | By hand | Not tried |
| --- | --- | --- | --- |
| **Mac** | Rust tests with Metal, [UI tests](building.md#testing-the-mac-app), and VoiceOver's words. Run nightly, except VoiceOver's words | Described in each pull request | VoiceOver by ear for much of it. [A person's check isn't required yet](voiceover-testing.md#who-checks-for-now) |
| **iPad** | Only that it builds for the simulator, nightly. No tests of its own | In an iPad Pro 11-inch simulator: opening, moving around, comments, views, dark appearance, largest text, and Increase Contrast except on comment pins | **A real iPad** ([#396](https://github.com/mikepaggi/Screens/issues/396), [#399](https://github.com/mikepaggi/Screens/issues/399)), so also iCloud Drive and git apps. VoiceOver, Switch Control, Voice Control, a trackpad, and most keyboard shortcuts |
| **Windows** | Rust tests, app build, shell tests and packages in CI. Keyboard, Narrator's tree and capture with scripts someone runs on a Windows desktop | Described in each pull request | Two displays with different scaling ([#414](https://github.com/mikepaggi/Screens/issues/414)), and installing a signed package |
| **Linux** | All Rust tests, the CLI on the example projects, and that the MCP server starts, in CI | | |

### Windows work in review

Four pull requests, each on top of the one before, so they merge in this order:
[#412](https://github.com/mikepaggi/Screens/pull/412) canvas editing,
[#422](https://github.com/mikepaggi/Screens/pull/422) the inspector,
[#424](https://github.com/mikepaggi/Screens/pull/424) design systems, and
[#425](https://github.com/mikepaggi/Screens/pull/425) organizing projects and comments.
The ticks in issues 403 to 406 are about these branches, not `main`. "In review" entries
come from the pull requests' descriptions and a search of their code, and weren't run.

## Where the code is

[Architecture](architecture.md) lists each file. In short:

| Layer | What it has | Used by |
| --- | --- | --- |
| `crates/screens-core` | All design logic: the format, layout, edits, checks, tokens, components, comparing, git, capture's import | Everything |
| `crates/screens-render` | Drawing: Metal, Direct3D 12 and CPU | Everything |
| `crates/screens-ffi` | The [JSON commands](ffi.md), undo and the check on every edit | The apps and the MCP server |
| `apps/mac/Sources/Screens/Shared` | App state, edits and spoken words in Swift, without an interface | Mac and iPad |
| `apps/mac/Sources/Screens` | The Mac's views, canvas gestures, menus and sheets | Mac |
| `apps/ipad/Sources` | The iPad's views, touch canvas and access to Files | iPad |
| `apps/windows` | Everything of the Windows app, in C#. None of the Swift is shared | Windows |

So an app usually lacks a feature because nobody has built its interface there, not
because the logic is missing:

| Area | In the Rust core | In shared Swift | For each app |
| --- | --- | --- | --- |
| Projects | `project`, `setup`, `sections` | `NewProjectModel`, `SectionsModel`, `ExplorationsModel` | Pickers, sidebar, sheets |
| Canvas | `screens-render`, `all_screens` | `AllScreensModel`, `CanvasWords`, `SectionCanvasModel` | Gestures, keys, outlines, accessibility elements |
| Editing | `edit`, `path`, `spans` | `DocumentModel`, `LayerActionsModel`, `PathEditingModel`, `SpacingHandlesModel` | Dragging, the text editor, the pen |
| Inspector and checks | `validate`, `a11y` | `DocumentModel`, `TokensModel` | Fields and pickers |
| Components and tokens | `design_system`, `library`, `component_states`, `slots`, `usages` | `DesignSystemModel`, `ComponentsModel`, `LooksModel`, `SlotsModel` | Library pages |
| Views | `breakpoints`, `states`, `modes`, `strings` | `StatesModel`, `ModesModel`, `LanguagesModel` | Menus |
| Comments | Commands in `screens-ffi` | `CommentsModel` | Pins and panel |
| Git | `git` (runs `git` and `gh`, so not on iPad), `review`, `merge` | `GitModel`, `CompareModel`, `ConflictsModel`, `PullRequestsModel` | Changes, comparison and conflict views |
| Capture | `capture` | None | The browser it runs in |

## Keeping this page current

A pull request that adds, removes or finishes something in an app changes this page too:

1. Change the platform's cell, and add a row for a new feature, with a word for every
   platform. A feature new to one app is a gap in the others.
2. Say "Yes" only for what is on `main` once the pull request merges. When one opens for
   work that is only planned here, "In review" with a link is enough.
3. Change [Tested](#tested) if something was tried for the first time, or can't be.
4. Change [At a glance](#at-a-glance) if the biggest gaps are different now.
5. When you check a whole platform against its code again, change the commit and date at the
   top. Leave them for a single row.

If you find a cell that is wrong, fix it in the pull request you are working on.
