# Testing with VoiceOver

How to check a change to the Mac app with VoiceOver when you don't use a screen
reader yourself. You compare what you hear with what is written here. You don't
have to judge whether it is good.

Most people need [Before you start](#before-you-start), one of the
[scripts](#scripts) and [Reporting](#reporting). Allow about 20 minutes the
first time.

## What each kind of testing shows

| Testing | Shows | Doesn't show |
| --- | --- | --- |
| `apps/mac/test-ui.sh` | Every control has a name and role, the keyboard reaches it, the reading order is right, and in the parts with a script here, the app sends the right announcements, once each | What VoiceOver says: whether it reads an announcement in full, or one cuts off another |
| `apps/mac/test-ui.sh speech` | The words VoiceOver gives for the main steps of three scripts here, and whether another phrase replaced them at once | The sound: which voice was used, or whether you can follow it |
| Following a script here | Speech that is missing, wrong, repeated, cut off or in the wrong voice | That the app is usable with a screen reader |
| Someone who uses VoiceOver daily | Whether the app is good to use: whether it is quick, clear and what they expect | Problems for people with other needs |

**Never report a script run as "works with VoiceOver" or "accessible".** Say
what you did: "Followed the sections script, 2 differences."

### What a beginner can judge

| You can tell | Leave to someone who uses VoiceOver daily |
| --- | --- |
| Nothing was said | Whether it says too much |
| The words differ from the script | Whether the words are the best ones |
| It said something twice, or one message cut off another | Whether the order of the details helps |
| It named something you can't find on the screen, or the reverse | Whether there is a quicker way they would expect |
| You got stuck, and the [fixes below](#if-you-get-stuck) didn't help | Whether an experienced person would get stuck |
| German was read with an English voice | Whether the pronunciation is good, if you don't speak the language |

Your sight can mislead you: it is easy to miss that something on the screen was
never spoken. For each step, read the caption panel before you look at the app.

## When to do it

Run the script for the part you changed when a change to the Mac app does any of
these:

- adds or rewords a control, a label or an announcement
- moves the keyboard focus, or opens or closes a sheet or popover
- adds something drawn on the canvas, or changes the reading order

There is no need when `test-ui.sh` passes and the change is only in how things
look. If no script covers the part, do the
[check for any part](#any-other-part).

## Before you start

1. Build the app, then open a practice project. Use the name of your script:

   ```sh
   apps/mac/build.sh
   apps/mac/test-ui.sh listen sections    # or languages, conflicts, pulls
   ```

   This opens a copy of the app with settings of its own. Nothing you do in it
   reaches GitHub or your own projects. Each run starts afresh.
2. Turn VoiceOver on: Command-F5. On a keyboard with Touch ID, hold Command and
   press Touch ID three times quickly. If a welcome window opens, choose to use
   VoiceOver.
3. Show the caption panel, which has everything VoiceOver says as text:
   VO-Fn-Command-F10. **VO** means holding Control and Option together.
4. Click the app's window once, so that it has the keyboard.

Leave VoiceOver's own settings as they are. If you have changed them before, say
so in your report.

When you are done, turn VoiceOver off with Command-F5 and quit the app.

### The commands you need

| To | Press |
| --- | --- |
| Stop the talking | Control |
| Move to the next or previous thing | VO-Right Arrow, VO-Left Arrow |
| Go into a group or list, and out of it | VO-Shift-Down Arrow, VO-Shift-Up Arrow |
| Press the thing you are on | VO-Space |
| Go to the menu bar | VO-M |
| Hear the last phrase again | VO-Z |
| Copy the last phrase, to paste in your report | VO-Shift-C |

Keys without VO, such as Tab, the arrows and Return, go to the app as usual.
The rest are in Apple's
[VoiceOver commands](https://support.apple.com/guide/voiceover/general-commands-cpvokys01/mac).

### What is normal

- VoiceOver adds words of its own, such as "button", "heading level 1",
  "selected", "row 3 of 12" or "You are currently on…". They vary with the macOS
  version. Compare only the words in quotes in the script.
- After a pause it may read a hint on how to use the thing.
- Moving on quickly cuts off what it was saying. Wait for it to finish before
  you call something missing.
- It reads the window's title when a window or sheet opens.
- "Dimmed" means that a control is off for now.

### If you get stuck

| What happens | Try |
| --- | --- |
| The arrow keys move VoiceOver and not the app | Quick Nav is on. Turn it off with VO-Shift-Q |
| Letters jump around and don't type | Single-key Quick Nav is on. Turn it off with VO-Q |
| VO-Right Arrow does nothing but make a sound | You are at the end of a group. Go out with VO-Shift-Up Arrow |
| It talks about another app | Click the Screens window |
| You are lost | Press Escape, then Tab, and listen for where you are |
| None of this helps | Turn VoiceOver off, write down the step, and go on with the next one |

Getting stuck is a result, not a failure. Report the step.

## Scripts

Do the steps in order. Use the pointer only where a step says "click": it saves
you a long way with Tab, which goes through every layer on the canvas. For each
step, note **same**, **different** (paste what it said) or **stuck**.

The words come from the app's code. `test-ui.sh` checks that the app sends the
announcements, so the scripts have only enough of them to hear that VoiceOver
reads them out. **Nobody has followed the
scripts with VoiceOver on yet**, so the first runs may find mistakes in the
steps too. Fix them here, and take this note out once each script has been run.

If a change rewords something on purpose, update it here and in the test in the
same pull request.

### Sections and All Screens

`apps/mac/test-ui.sh listen sections`

| | Do | Listen for |
| --- | --- | --- |
| 1 | Click "Main flow" in the sidebar | "Main flow, section, 3 screens, expanded" |
| 2 | Down Arrow | "Three steps at most, note" |
| 3 | Down Arrow | "Home" |
| 4 | Down Arrow | "People skip this one, note" |
| 5 | Down Arrow | "Home B, exploration of Home", and "Checks: 3 warnings". Is either one cut off? |
| 6 | Up Arrow four times, to Main flow, then Left Arrow | The section says it is "collapsed" |
| 7 | Right Arrow | It says it is "expanded" |
| 8 | Down Arrow twice, to Home, then Control-Command-Down Arrow | "Home, moved to position 2 of 3 in Main flow" |
| 9 | Command-Z | "Undone" |
| 10 | VO-M, then View > Show All Screens | "Showing all screens" |
| 11 | Tab until you hear "Canvas, all screens". Go in with VO-Shift-Down Arrow, then VO-Right Arrow through all of it | In this order: "Main flow, section, 3 screens"; "Home"; "Home B, exploration of Home"; "What's new"; "Settings"; "Later, section, 0 screens". One of the screens also says "picked" |
| 12 | Go out with VO-Shift-Up Arrow, then Right Arrow | "Picked Home B, exploration of Home. Checks: 3 warnings", **once** and in full |
| 13 | Left Arrow | "Picked Home. Checks: All checks pass", **once** and in full |
| 14 | Return | "Showing Home" |

### Languages

`apps/mac/test-ui.sh listen languages`

First, with VoiceOver off, check in System Settings > Accessibility > Spoken
Content (or VoiceOver) that a German and an Arabic voice are installed. Without
them, steps 3 and 6 can't be judged, so mark them "no voice".

| | Do | Listen for |
| --- | --- | --- |
| 1 | Tab to "Canvas, Home". Go in with VO-Shift-Down Arrow, then VO-Right Arrow | "Welcome back", then "Sign in to pick up where you left off.", in an English voice |
| 2 | VO-M, then open View > Language and choose German | "Showing German, not saved in the design. Checks: 1 warning", in full |
| 3 | On the canvas again, read the first two texts | "Willkommen zurück" in a **German** voice, then "Sign in to pick up…" in an **English** one |
| 4 | Stay on "Willkommen zurück" and wait | That "Willkommen" is split across lines |
| 5 | View > Language > Arabic | "Showing Arabic, right to left, not saved in the design. Checks: All checks pass", in full |
| 6 | Read the first two texts | "مرحبا" in an **Arabic** voice, then the English in an **English** one |
| 7 | View > Language > English (Source). On the canvas, go to "Welcome back" and press VO-Space | "Selected Welcome back, heading, in Content" |
| 8 | Click the Text field in the inspector, on the right, then press Tab | "String of Text" |
| 9 | Press Space, then VO-Right Arrow through what opened | "String", "welcome", "Use Plain Text Here" and "Plain text can’t be translated. The string stays in the project." |

### Conflicts

`apps/mac/test-ui.sh listen conflicts`

| | Do | Listen for |
| --- | --- | --- |
| 1 | VO-M, then View > Show Changes. Tab to "Pull" and press Space | "Pulling…", then "3 conflicts to resolve". Is either one cut off? |
| 2 | Wait for the sheet to open | "Conflicts", the name of the list you are now in |
| 3 | Up Arrow until it stops, at the first conflict | "Title from mine, Not chosen yet. Text: yours Title from mine, theirs Title from theirs" |
| 4 | Left Arrow | "Keeping yours for Title from mine. 1 of 3 chosen" |
| 5 | Down Arrow, then Right Arrow, then Up Arrow | The first conflict again, now with "Keeping yours" |
| 6 | Tab through the sheet until you are back in the list | A name for every stop, among them "Zoom In", "Choose All", "Cancel" and "Breakpoint" |
| 7 | Go to the last conflict and press Left Arrow | "Keeping yours for Settings from mine. 3 of 3 chosen" |
| 8 | Command-Return | "Pulled 1 commit from origin/main" |

### Pull requests

`apps/mac/test-ui.sh listen pulls`

GitHub is replaced by a stand-in, so you can approve and merge freely. Whatever
title you type, the new pull request is called "New".

| | Do | Listen for |
| --- | --- | --- |
| 1 | VO-M, then View > Pull Requests… | "Title", the field you are now in |
| 2 | Type a title, then Tab through the form | "Description", "Into", and "Draft, not ready for review" |
| 3 | Command-Return | "Opened the pull request" |
| 4 | In the list, press Down Arrow until the last one | "Say hello again, #7 by agent, Checks passed" |
| 5 | Tab until you are back in the list | A name for every stop, among them "Description", "Review comment", "Approve" and "Merge…" |
| 6 | Tab to "Review comment", type a word, Tab to "Comment" and press Space | "Commented on #7" |
| 7 | Tab to "Merge…" and press Space | A question, with a "Squash and Merge" button |
| 8 | Return | "Merged #7. Pull on main to get it" |
| 9 | Escape | Something in the main window, so that you know the sheet closed |

### Any other part

Open the practice project that is closest, go to what changed, and answer:

1. Can you reach it with Tab or VO-Right Arrow, and leave it again?
2. Does it say a name that matches what is on the screen?
3. Does it say what it is, such as a button, and its state, such as on or off?
4. When you use it, does VoiceOver say what happened, once?
5. When something opens or closes, does it say where you are now?

If the part is likely to change again, add a script for it here.

### Checking the words by machine

`test-ui.sh speech` goes through the main steps of the sections, languages and
conflicts scripts, reads VoiceOver's last phrase as it changes, and fails when
the words are missing or were replaced at once. Run it before a release, or
after a change to how rows or announcements are spoken. It takes about a minute
and a half.

1. In VoiceOver Utility, choose **General** and turn on **Allow VoiceOver to be
   controlled with AppleScript**. While it is on, any script on this Mac can
   control VoiceOver and read what it says.
2. Turn VoiceOver on with Command-F5.
3. Run it, and leave the Mac alone until it is done. If its window opens behind
   another, click it once. Allow it if macOS asks whether your terminal may
   control VoiceOver.

   ```bash
   apps/mac/test-ui.sh speech
   ```

4. Turn VoiceOver off with Command-F5, and turn the setting off again.

Everything VoiceOver said, with the times, is in
`apps/mac/.build/ui-tests/spoken.tsv`. The words are in English, so use it with
VoiceOver set to English. It doesn't replace following a script: it can't hear.

## Reporting

Paste this in the pull request, or in the issue that asked for the check:

```markdown
**VoiceOver script:** Sections and All Screens
**Tester:** new to VoiceOver / used it a few times / uses it daily
**Commit:** (git rev-parse --short HEAD)
**macOS:** (sw_vers -productVersion)
**VoiceOver settings:** as they come / changed: …
**Voices** (languages script only): …

**Same:** steps 1–6, 8
**Different:** step 7: expected "…", heard "…"
**Stuck:** none
```

Paste the words with VO-Shift-C, or add a screenshot of the caption panel with
the words typed out beside it.

- **Different** goes in a bug report, unless a VoiceOver setting or the list of
  [what is normal](#what-is-normal) explains it. Not sure? Report it, and say so.
- **Stuck** means these steps need fixing, or the app does. Say where.
- If something sounds odd but matches the script, note it as a question for
  someone who uses VoiceOver daily. Don't open a bug for it.

## Asking people who use VoiceOver daily

Only they can say whether the app is good to use. This is a proposal: nobody has
been asked yet.

- **When:** before a release meant for more people than contributors, and after a
  large new way of working is added, such as All Screens. Not for each change.
- **Who:** two or three people who use VoiceOver on a Mac every day, at least one
  of whom designs or builds software. One person's habits aren't everyone's.
- **How to find them:** ask in communities of people who use Apple's screen
  reader, such as [AppleVis](https://www.applevis.com/), after reading their
  rules.
- **Make it easy:** offer a build that is ready to run, and give more time than
  you think you need.
- **What to ask:** give goals, not steps: "Move Home into the other section",
  "Two people changed the same title: keep yours." Watch, and don't help at
  once. Then ask what was slow, what was too much, and what they expected.

## What could be automated

| Idea | Finding |
| --- | --- |
| Check the app's announcements in `test-ui.sh` | **Done** for the parts with a script here: `checkSaid` in `Driver.swift`. It shows which messages were sent, in which order and how often, not that VoiceOver spoke them in full |
| Capture what VoiceOver says | **Done** as [`test-ui.sh speech`](#checking-the-words-by-machine), to run on your own Mac. **Not for the nightly tests:** a person has to turn on a VoiceOver setting that lets every script on that Mac control it, and [others report](https://developer.apple.com/forums/thread/790283) that turning it on fails on GitHub's Macs from macOS 15 |
