# What each app supports

What works in Screens on Mac, iPad, Windows and Linux, and where the code for it is.
Checked against the code on `main` at `4127112`, 2026-12-30.

A pull request that changes what an app supports [updates this page](#keeping-this-page-current).

## At a glance

| Platform | What there is | Biggest gaps |
| --- | --- | --- |
| **Mac** | The full app. macOS 26 or newer | Nothing below is missing |
| **iPad** | An app for reviewing projects, commenting on them, typing on the canvas, and changing words, sizes, colors, spacing, fonts, modes and accessibility in the inspector, adding, moving, resizing and spacing layers on the canvas, copying, grouping, ordering and deleting them, creating and arranging screens, sections, notes, states and breakpoints, saying what layers do when used, looking through components and tokens, and making components. iPadOS 26 or newer. Never run on a real iPad | Drawing on the canvas, git, creating projects |
| **Windows** | A port in progress, with the Mac app's features as the goal. Most editing, including [inline properties and behavior](building.md#windows-responsive-inspector), and git | The [responsive canvas](building.md#windows-responsive-canvas) needs pointer and Narrator checks. [Phase 10](building.md#windows-capture-changes-and-paths) and the inline inspector need manual accessibility checks |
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
| **Not ported yet** | Missing on Windows, and no issue is open for it. The Mac app's features are still the goal |
| **Not planned** | Decided against, with a link to why |

**The tables say how far each app has come, not what it will end up with.**

**These words are about the code, not about testing.** What was tried on each platform is
under [Tested](#tested).

The **Linux** column is what the command line tool (CLI) and MCP server do. Both also
run on Mac and Windows. "n/a" is for things only an app has. There is no CLI or MCP server
on iPad.

## Projects

| Feature | Mac | iPad | Windows | Linux |
| --- | --- | --- | --- | --- |
| Open a project | Yes | Yes, from Files | Yes | Yes |
| Open the last one again at launch | Yes | Yes | Not ported yet | n/a |
| Create a project, with what was found in an app's folder | Yes | Next | Yes | Yes |
| Add a platform | Yes | Next | Yes | Yes |
| Create a screen | Yes | Yes | Yes | Yes, MCP |
| List screens, sections and explorations | Yes | Yes | Yes, with a section filter and sidebar notes | Yes |
| Edit and reorder sections and notes | Yes | Yes, in the list of screens: menus, keys and dragging. Rearranging on All Screens is next | Yes, in the [Sections sidebar](building.md#windows-project-organization-and-review). Removing a section keeps its screens | Yes |
| Link the versions of a view for several platforms | Planned ([issue 459](https://github.com/mikepaggi/Screens/issues/459)): it shows linked ones, but can't link them | Later | Shows existing links only | Yes: the CLI lists them, MCP also sets them |
| One row for a view's platforms in the list of screens | Yes, or one for each | Later | Yes, within a section. Move together or show separate rows | n/a |
| Explore a copy, promote it | Yes | Next | Yes | Yes |
| Show changes made outside the app | Yes, with outlines and Undo | Yes, with outlines and Undo. Redo is in the same note, for a while | Yes, with outlines and Undo | n/a |

## Canvas

| Feature | Mac | iPad | Windows | Linux |
| --- | --- | --- | --- | --- |
| Draw a screen | Yes, Metal | Yes, Metal | Yes, Direct3D 12 or CPU | Yes, to PNG on the CPU |
| Pan and zoom | Yes | Yes: touch, trackpad, keys and buttons | Yes, with zoom buttons, presets and Fit | n/a |
| Show or hide the sidebar and inspector | Yes | Yes | Yes, one panel at a time in narrow windows | n/a |
| Select a layer | Yes | Yes | Yes | n/a |
| Layers list | Yes | Partly: selecting, and a menu for each layer. Dragging and renaming are next | Yes | Yes, as JSON |
| All Screens on one canvas | Yes | Partly: looking and picking, not rearranging | Yes, drag screens, sections and notes or use Ctrl+M | n/a |
| Play Lottie and GIF images | Yes | Yes. Playback settings are shown, not edited | Yes, including pause, resume, loop and stills | Still frame |

## Editing

| Feature | Mac | iPad | Windows | Linux |
| --- | --- | --- | --- | --- |
| Undo and redo | Yes | Yes | Yes | Use git |
| Add, move and resize layers | Yes. Resizing is in the inspector | Yes, on the canvas, with handles for resizing. Also from menus and keys | Yes, with auto layout insertion lines. Resize at a breakpoint in the inspector | Yes |
| Copy, paste, duplicate, group, reorder, delete | Yes | Yes, from menus and keys. Dragging in the layers list is next | Yes, including breakpoint order and hiding | Partly: no clipboard |
| Edit text | Yes, on the canvas | Yes, on the canvas | Yes, on the canvas | Yes |
| Links and styles in part of a text | Yes | Yes | Yes | Yes, as [marks](../spec/format-v0.md#links-and-styles-in-a-text) in the text |
| Draw with a pen or pencil | Yes | Next, with Apple Pencil | Yes | n/a |
| Edit the points of a path | Yes, on the canvas | Next | Yes, on the canvas and by number | Yes, MCP |
| Combine shapes | Yes | Next | Yes | Yes |

## Inspector and checks

| Feature | Mac | iPad | Windows | Linux |
| --- | --- | --- | --- | --- |
| See a layer's properties | Yes | Yes | Yes, with Design, Accessibility and Checks tabs | Yes |
| Edit size, position, fill, outline, fonts and auto layout | Yes | Yes | Yes, inline with installed fonts, a color picker and token swatches | Yes |
| Spacing handles on the canvas | Yes | Yes. Also from menus and keys | Yes | n/a |
| See errors and warnings | Yes, and go to the layer | Yes, and go to the layer | Yes, and go to the layer | Yes |
| Edit accessibility names and roles | Yes | Yes | Yes | Yes |

## Components, design systems and tokens

| Feature | Mac | iPad | Windows | Linux |
| --- | --- | --- | --- | --- |
| Attach, replace or detach a shared design system | Yes | Next. Shows projects that use one, and says when it can't be reached | Yes | Yes |
| Browse components, tokens and where they are used | Yes | Yes | Yes, with [workspace details and usages](building.md#windows-design-systems-and-components) and a return to the previous selection | Yes |
| Choose a token for a field | Yes | Yes, or a raw value, which can become a new token | Yes | Yes |
| Make a component, place it, set its props | Yes | Yes | Yes | Yes |
| Edit how a component looks in each state | Yes | Next | Yes, in dialogs | Yes |
| Slots | Yes | Next | Yes, including placement at a breakpoint | Yes |

## Breakpoints, states, modes and languages

| Feature | Mac | iPad | Windows | Linux |
| --- | --- | --- | --- | --- |
| Show a breakpoint | Yes | Yes | Yes, with buttons or a compact picker | Yes |
| Show every breakpoint side by side | Yes | Yes | Yes, with Fit and active layout selection | No: one picture each |
| Switch between a view's platforms on its page, and show them in a strip or side by side | Yes | Later | [Yes](building.md#windows-linked-platforms) | No: one picture each |
| Add or remove a breakpoint | Yes | Yes | Yes, with confirmation before removal | Yes, MCP |
| Show a screen's state | Yes | Yes | Yes | Yes |
| Create, rename and remove states, and edit behavior | Yes | Yes | Yes, including layer actions, destinations, transitions, rules and notes, and screen notes | Yes, MCP |
| Preview token modes, such as dark | Yes | Yes | Yes. Doesn't follow the system's dark appearance | Yes |
| Save a mode on a frame | Yes | Yes | Yes | Yes |
| Preview a language, the test languages and right-to-left | Yes | Yes | Yes | Yes |
| Edit strings and translations | Yes | Partly: the words of a layer that has a string. The rest is next | Yes | Yes |
| Outline text boxes that overflow | Yes | Yes | Yes | Partly: `validate` lists them |

## Comments, git and pull requests

| Feature | Mac | iPad | Windows | Linux |
| --- | --- | --- | --- | --- |
| Read, add, answer and resolve comments | Yes | Yes | Yes, including clickable pins, dragged areas and keyboard entry | Yes, MCP |
| Copy comments as a request for an agent | Yes | Yes | Yes, one thread or all open threads on the screen | n/a |
| Commit, discard, branch, pull and push | Yes | Later. iPadOS doesn't let an app run `git` ([why](decisions/ipad.md#how-changes-get-back-to-git)) | Yes | Use git |
| Compare with an earlier version | Yes | Later | Yes, with layer outlines | Use git |
| Resolve conflicts | Yes, with both versions drawn | Later, with git | Yes, with both versions of conflicted screens | Use git |
| Open, review and merge pull requests | Yes | Later. Needs GitHub's API | Yes | Use `gh` |
| Move to a surrounding repository's history | Yes | Not planned while there is no git | Yes | n/a |

## Import, export and agents

| Feature | Mac | iPad | Windows | Linux |
| --- | --- | --- | --- | --- |
| Capture screens from a running web app | Yes | [Not planned](decisions/ipad.md#what-the-first-version-does) | [Single pages and selected batches](building.md#windows-capture-changes-and-paths), with one user-initiated sign-in window at a time. The wait for late data is bounded. | Yes, with [a script you run in a browser](cli.md#capture-script) |
| Export a screen as PNG or SVG | Yes | Yes, through the share sheet | Yes | Yes |
| Import SVG | Yes | Next | Yes | Yes |
| Show how to connect an agent | Yes | [Not planned](decisions/ipad.md#decision): agents stay on the computer | Yes | Yes, `screens mcp setup` |
| Tell an agent what is selected | Yes | Not planned, as above | Yes | Reads it |

## Keyboard and accessibility

| Feature | Mac | iPad | Windows | Linux |
| --- | --- | --- | --- | --- |
| Screen reader reads the canvas in reading order | Yes, VoiceOver | Yes, VoiceOver | Yes, Narrator | n/a. `screens a11y` prints it |
| Application menus | Yes, macOS menu bar | Yes, for opening and viewing projects, undo, commenting, and adding and changing layers | Yes, File, Edit, View, Screen and Layer in the window | n/a |
| Everything it does works from a keyboard | Yes | Partly known: the canvas's and menus' keys are tested, the panels aren't | Yes | Yes |
| Larger text in the app | Yes, in Settings | Yes, Dynamic Type | Yes, Windows' text size, and a size for the inspector until the window closes | n/a |
| More contrast | Yes | Yes | Yes | n/a |
| Reduced motion | Yes | Yes: images stay still until you play them | Yes, still until explicit playback | n/a |

## Tested

| | Automated | By hand | Not tried |
| --- | --- | --- | --- |
| **Mac** | Rust tests with Metal, [UI tests](building.md#testing-the-mac-app), and VoiceOver's words. Run nightly, except VoiceOver's words | Described in each pull request | VoiceOver by ear for much of it. [A person's check isn't required yet](voiceover-testing.md#who-checks-for-now) |
| **iPad** | [UI tests](building.md#testing-the-ipad-app) in a simulator, nightly: opening a project, going between screens, layers, reading and editing in the inspector, choosing tokens and fonts, saving modes, adding, moving and resizing layers by dragging, keys and menus, canceling a drag, dragging and stepping a frame's padding and gap, typing on the canvas, links and styles in part of a text, copying, grouping, ordering and deleting layers, creating and moving screens, sections, notes, states and breakpoints, what layers do and notes on a screen, the library of components and tokens and where they are used, making a component and placing it, undo, views, comments, export up to the share sheet, undoing outside changes, pausing images that move, names and reading order, and the keyboard shortcuts | In an iPad Pro 11-inch simulator: opening, moving around, layers and their menus, creating a screen and a state, dragging a screen to another place, the Delete key, pasting from another app, the inspector, export, outlines and Undo for outside changes, text boxes, images that move, comments, views, dark appearance, largest text, Increase Contrast except on comment pins, Reduce Motion, and Tab and the arrow keys through the canvas and the sidebar, with Device Hub's simulated keyboard. Typing on the canvas and styling the words selected, with the keyboard on the screen and the simulated one, turned both ways. A frame's padding and gap with a finger and from the menu, on a white and a dark design, in dark appearance with Increase Contrast and the largest text. The library's pages, turned both ways, in light and dark appearance, with Increase Contrast and the largest text, and from a component to a use of it with Tab, the arrow keys and Return. Making a component, and placing it with a tap, in light and dark appearance, with Increase Contrast and the largest text | **A real iPad** ([#396](https://github.com/mikepaggi/Screens/issues/396), [#399](https://github.com/mikepaggi/Screens/issues/399)), so also iCloud Drive and git apps. VoiceOver, Switch Control, Voice Control, a trackpad, the Escape key, copying and pasting while the layers list has the keyboard, and moving through the panels with only a keyboard. Full Keyboard Access, which doesn't move its focus in the simulator, even in Settings |
| **Windows** | Rust tests, app build, shell tests and packages in CI. Shell tests cover behavior and property history across base, breakpoint and state, breakpoint removal and order, All Screens drop destinations, section and note removal with undo, zoomed pin coordinates, open-thread requests, platform comparison, isolated edits, grouped moves, undo, outside unlinking and reopen. Desktop scripts check keyboard navigation, UI Automation names, inline drafts and refusals, pane toggles, breakpoint switching, Library navigation and return from a usage, sidebar removal and undo, pin and thread navigation, zoom, linked platform switching, the compact picker, sidebar grouping, active thumbnail labels, reopening a linked view, read-only browsing and loopback capture. [Accessibility reports](building.md#windows-accessibility-reports) on build 26300 covered nine workflows at 96 DPI with D3D, including breakpoint cancellation and reopen, focus after an outside edit and one live status event each for Pen and Select. All nine workflows also ran at 150% text with a contrast theme and animations off on e143e08. On 4004f97, keyboard checks covered all three linked views. UI Automation confirmed focus after an invalid opacity, Cancel, Apply and populated section removal. Each of two outside edit batches raised one status event. With animations off, a selected still matched the 80 × 80 area of its PNG at 100% zoom on whole pixels. Explicit playback advanced, paused, resumed and looped. Window screenshots at 560, 920 and 1100 pixels showed menu wrapping and separate drawing and zoom controls. Live Speech Recap returned no counts. No listening result was recorded. Hidden controls and synthetic OCR check the test harness. The unsigned ZIP and extracted MSI passed interactive tests on a separate desktop. On build 26300, both unsigned [installer checks](building.md#windows-installer-lifecycle) matched 519 files per version. Temporary ZIP shortcuts opened 0.17.0 and 0.17.1, saved and reopened a note. A disposable standard user installed the unsigned 0.17.0 MSI, launched from Start, saved a note and upgraded to 0.17.1. The newer app reopened the edit from Start after upgrade and again after the installer refused a downgrade. Uninstall removed the registration, shortcut and binaries and preserved the project | Starter workspace reviewed in light and dark at desktop size and in dark at narrow widths | Hands-on comparison with Mac for [linked platforms](building.md#windows-linked-platforms), including pointer activation after pan and zoom, keyboard focus after undo, Narrator and system appearance settings. Hands-on comparison with Mac for the [Library, sidebar and comment pins](building.md#windows-project-organization-and-review). Pointer gestures and Narrator order on the [responsive canvas](building.md#windows-responsive-canvas). System text scaling, listening to Narrator, a contrast theme and reduced motion with the [inline inspector](building.md#windows-responsive-inspector), design systems, sections, comments and [Phase 10](building.md#windows-capture-changes-and-paths). Live [Speech Recap](building.md#optional-narrator-speech-recap) transcript. Two displays with different scaling ([#414](https://github.com/mikepaggi/Screens/issues/414)), and [publisher verification and the installer lifecycle with a signed upgrade candidate](https://github.com/mikepaggi/Screens/issues/487) |
| **Linux** | All Rust tests, the CLI on the example projects, and that the MCP server starts, in CI | | |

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
| Editing | `edit`, `path`, `spans` | `DocumentModel`, `LayerDragModel`, `LayerActionsModel`, `PathEditingModel`, `SpacingHandlesModel` | Gestures for dragging, the text editor, the pen |
| Inspector and checks | `validate`, `a11y` | `DocumentModel`, `TokensModel` | Fields and pickers |
| Components and tokens | `design_system`, `library`, `component_states`, `slots`, `usages` | `DesignSystemModel`, `ComponentsModel`, `LooksModel`, `SlotsModel`. The library's pages too, in `Shared/Views` | Making a component, editing its looks, slots, attaching |
| Views | `breakpoints`, `states`, `modes`, `strings`, `views` | `StatesModel`, `ModesModel`, `LanguagesModel`, `PlatformsModel` | Menus, the platform strip |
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
