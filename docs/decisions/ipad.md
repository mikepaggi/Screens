# Decision: Screens on iPad

Status: accepted, 2026-12-29. For
[issue 183](https://github.com/mikepaggi/Screens/issues/183). A
[spike](#what-the-spike-showed) drew one screen in an iPad simulator. [The app](../architecture.md#the-ipad-app) opens
and shows projects, at each breakpoint and in each state, mode and language, and
handles comments.

## Decision

- **The first version is for reviewing.** Open a project, look at its screens, and
  read, add, answer and resolve comments. Editing comes later.
- **It has no git of its own.** It reads and writes the project's files in a folder
  picked in Files. Something else commits them.
- **It is a separate app over shared code:** the same Rust core and JSON commands, and
  the Swift files that don't depend on AppKit. The Mac app keeps its own target.
- **Agents stay on the computer.** They see comments from the iPad once the changed
  files reach the project there.
- **The file format doesn't change.**

One thing has to work before any of this is built:
[opening and saving through Files](#test-this-first).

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
  the test below shows that it works.
- **A synced folder,** such as iCloud Drive, with the commit made on the Mac. The Mac
  app already warns about this: a sync service copies a repository file by file, and
  can damage it. Suggest it only for a copy of the project without its `.git` folder.

**Comments can conflict.** They are stored in the screen's own file, so a comment on the
iPad and an edit to that screen on the Mac change the same file. Git, or the Mac app
when it pulls, has to merge them. A sync service may instead keep only one, or two copies.

Look at B again if people using the first version ask to commit from it.

## What the spike showed

[`apps/ipad-spike`](../../apps/ipad-spike) opens the starter example and draws its Home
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

The spike has no touch, editing or accessibility, and is not the start of the app.
Remove it when the real target draws a screen.

## Test this first

On a real iPad, with a project in iCloud Drive and one in a git app:

1. Pick the project's folder in Files, and open it.
2. Add a comment, and see it in the file on the computer or in the git app.
3. Change a file from outside, and see it in the app.
4. Quit, open the app again, and reach the same folder without picking it.
5. Open a project whose files are not downloaded yet, and one with its library in
   another folder. Permission for one folder doesn't cover another.

If saving from step 2 isn't dependable, a review app isn't either, and option B or C
has to be decided first.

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
| 1 | Test opening and saving a project through Files, on an iPad | |
| 2 | Try the rest of a font list when the first isn't installed. Helps every platform | |
| 3 | Move the Swift code both apps need into a shared target, starting with `Core.swift` and `DocumentModel.swift` | 1 |
| 4 | iPad app: open a project and move around its screens, with accessibility | 1, 3 |
| 5 | iPad app: breakpoints, states, modes and languages | 4 |
| 6 | iPad app: comments | 4 |
| 7 | Build the iPad app in CI | 4 |

## Not checked

- A real iPad: the build for one, its speed and its memory use.
- Anything through Files. The spike's project is inside the app.
- Playing Lottie images, large projects, and more than one screen at a time.
- Whether a git app shares its folders in a way that works here.
- How much of the Swift code can be shared. About 6,700 of 21,700 lines, without the UI
  tests, name no common AppKit class. That is a search, not a build.
- App Store distribution: signing, review and price.
