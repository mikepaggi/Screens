# Decision: Screens on iPad

Status: accepted, 2026-12-29. For
[issue 183](https://github.com/mikepaggi/Screens/issues/183). A
[spike](#what-the-spike-showed) drew one screen in an iPad simulator. [The app](../architecture.md#the-ipad-app) opens
and shows projects, at each breakpoint and in each state, mode and language, and
handles comments.

Extended 2026-12-30: the first version is built, and [editing comes next](#after-the-first-version).
Git is still left out.

## Decision

- **The first version is for reviewing.** Open a project, look at its screens, and
  read, add, answer and resolve comments. Editing [comes after it](#after-the-first-version).
- **It has no git of its own.** It reads and writes the project's files in a folder
  picked in Files. Something else commits them.
- **It is a separate app over shared code:** the same Rust core and JSON commands, and
  the Swift files that don't depend on AppKit. The Mac app keeps its own target.
- **Agents stay on the computer.** They see comments from the iPad once the changed
  files reach the project there.
- **The file format doesn't change.**

Opening and saving through Files [works in a simulator](#files-access). Nobody has tried
it on an iPad, and the work goes ahead with that risk.

## What the first version does

| In | Later | Not planned |
| --- | --- | --- |
| Open a project from Files, and reopen it at the next launch | Edit layers, text and tokens | The MCP server on iPad |
| Move between screens, sections and explorations | Draw with Apple Pencil | Capturing a running web app |
| Pan and zoom with touch, trackpad and keyboard | Commit, push and pull | |
| Switch breakpoint, state, mode and language | Pull requests | |
| Read, add, answer and resolve comments | Compare with an earlier version | |
| Show changes made outside the app | Create a project | |

**Why review first.** It is useful alone: a design can be looked at and commented on
away from a desk. It also needs the smallest part of the Mac canvas. Dragging,
spacing handles, the pen and text editing are most of what would have to be made
again for touch.

A comment needs an author. The Mac app uses the name of the Mac's account, and iPadOS
doesn't give apps one, so the app asks for a name the first time.

## After the first version

Decided 2026-12-30: the iPad app gets the Mac app's editing, and git is decided later.
[What each app supports](../platform-support.md) has every feature it lacks. The steps:

| | Step | Needs |
| --- | --- | --- |
| 1 | Automated tests for the iPad app | |
| 2 | Finish reviewing: layers list, read-only properties, checks, export, images that move, and outlines and Undo for outside changes | |
| 3 | Edit from panels: undo, text, properties, tokens, delete and duplicate | 1, 2 |
| 4 | Edit on the canvas: add, drag, resize, type, spacing handles | 3 |
| 5 | Organize: projects, platforms, screens, sections, explorations, states, breakpoints and translations | 3 |
| 6 | Components and design systems | 3 |
| 7 | Apple Pencil and paths | 4 |

- **Building can start without an iPad.** A simulator can't show how VoiceOver, a trackpad
  or Pencil work, how fast an iPad is, or whether Files saves to iCloud Drive or a git app.
- **Editing isn't released before the [Files test](#files-access) passes on an iPad.**
  Editing changes more files than comments do, so two copies that both changed are more
  likely, and nothing on the iPad can merge them.
- **Git is decided after that test,** along with comparing versions and pull requests,
  which need it. Options B and C below are still open.
- **Agents and capturing web apps stay on the computer.**

## How changes get back to git

`screens-core` runs the `git` and `gh` programs, and iPadOS doesn't let an app run
other programs.

| Option | For | Against |
| --- | --- | --- |
| **A. Leave git out** (chosen) | Smallest. The person picks where the project is kept | Needs a second app or a computer to commit |
| B. A git library in the core | Commit, push and pull in the app | A second way to do everything `git.rs` does, plus sign-in and keys. Pull requests need GitHub's API too |
| C. GitHub's API, with no local repository | Nothing to set up in Files | Only works with GitHub, and needs a connection |

With A, there are two ways to keep a project where both can reach it:

- **A git app for iPad** that offers its repositories in Files. The person commits and
  pushes there. This keeps history in one place, so it is the one to recommend, if
  a [test on an iPad](#files-access) shows that it works.
- **A synced folder,** such as iCloud Drive, with the commit made on the Mac. The Mac
  app already warns about this: a sync service copies a repository file by file, and
  can damage it. Suggest it only for a copy of the project without its `.git` folder.

**Comments can conflict.** They are stored in the screen's own file, so a comment on the
iPad and an edit to that screen on the Mac change the same file. Git, or the Mac app
when it pulls, has to merge them. A sync service may instead keep only one, or two copies.

Look at B and C again after the Files test on an iPad, or if people ask to commit from the app.

## What the spike showed

[`apps/ipad-spike`](../../apps/ipad-spike) opened the starter example and drew its Home
screen with Skia on Metal, in an iPad Pro 11-inch (M5) simulator with iOS 26.1.

- **The core builds for the simulator** with seven lines changed, in the platform
  checks around the Metal code, the system font's name and a comment. Skia comes
  ready-built for it, and ThorVG compiles.
- **Drawing is fast after the first time.** The first draw after installing took 1.1 s,
  and 64 ms at a later launch. Drawing again after turning the iPad took 3.7 ms. Each is
  one measurement in a simulator, so none says how fast an iPad is.
- **Text can look different from the Mac.** The example asks for Inter, then the system
  font. Only the first is tried, and an iPad doesn't have Inter, so text fell back to
  another font. Asking for `system-ui` directly works. A font in the project's `assets/`
  should too, which the spike didn't try.

The spike had no touch, editing or accessibility. It has since become the
[Files test](../../apps/ipad-spike/README.md), and is not the start of the app.
Remove it when the real target draws a screen.

## Files access

Tried on 2026-12-29 with the [Files test](../../apps/ipad-spike/README.md), in the same
simulator, on copies of the examples in On My iPad:

| | Simulator | iPad |
| --- | --- | --- |
| Pick a project's folder and open it | Works | Not tried |
| Add a comment, and find it in the file | Works, with and without file coordination | Not tried |
| Show a change made outside the app | Works | Not tried |
| Quit, and reach the folder again without picking it | Works | Not tried |
| Use a library in another folder | Opens, but a simulator doesn't limit file access | Not tried |
| Open files that are not downloaded yet | Can't be tried | Not tried |
| Get a comment from the iPad to iCloud Drive or a git app | Can't be tried | Not tried |

**We go ahead on the simulator's results,** as there is no iPad to test with for now. The
app builds for one, unsigned. What could still go wrong there:

- **Changes may not reach a git app or iCloud Drive.** Then a review app without git
  isn't enough, and option B or C has to be decided again.
- **A library outside the picked folder may be out of reach,** as permission is for one
  folder. The app would have to ask for the library's folder too, or for one that holds
  both.
- **Opening may wait for downloads.** The app has to read files in the background, as the
  Files test does.

So keep file access in one place in the app, use file coordination, and run the Files test
on an iPad before the app is released.

## Accessibility

These are part of the first version, not a later step:

- VoiceOver reads the canvas and its layers in the same order and words as on the Mac.
- Everything works from a hardware keyboard, and with Switch Control and Voice Control.
- Pinching and dragging have buttons that do the same.
- Dynamic Type, Increase Contrast and Reduce Motion are respected.

UIKit has its own accessibility classes, so the canvas's elements have to be written
again. What they say should come from code both apps share.

## Follow-up issues

To open once this is merged:

| | Issue | Needs |
| --- | --- | --- |
| 1 | Test opening and saving a project through Files, on an iPad. Before release | An iPad |
| 2 | Try the rest of a font list when the first isn't installed. Helps every platform | |
| 3 | Move the Swift code both apps need into a shared target, starting with `Core.swift` and `DocumentModel.swift` | |
| 4 | iPad app: open a project and move around its screens, with accessibility | 3 |
| 5 | iPad app: breakpoints, states, modes and languages | 4 |
| 6 | iPad app: comments | 4 |
| 7 | Build the iPad app in CI | 4 |

## Not checked

- Running on a real iPad: signing, speed and memory use.
- Files on an iPad, with iCloud Drive or a git app. See [Files access](#files-access).
- Playing Lottie images, large projects, and more than one screen at a time.
- Whether a git app shares its folders in a way that works here.
- How much of the Swift code can be shared. About 6,700 of 21,700 lines, without the UI
  tests, name no common AppKit class. That is a search, not a build.
- App Store distribution: signing, review and price.
