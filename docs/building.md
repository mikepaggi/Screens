# Building and testing

The Rust workspace builds on macOS, Linux and Windows. The Mac app needs macOS.

## Everyone: Rust

- [rustup](https://rustup.rs). The repository pins Rust 1.101.0 with `rustfmt`
  and `clippy` in `rust-toolchain.toml`; rustup installs it on the first
  `cargo` command. The minimum is 1.89.
- Network access on the first build: `skia-safe` downloads a prebuilt Skia
  binary for your platform. If there is no prebuilt binary for your target it
  builds Skia from source, which needs Python 3, Ninja and a C++ toolchain, and
  takes a long time.
- A C++ compiler and libclang, for [ThorVG](https://www.thorvg.org), which plays
  Lottie files and is built from source in under a minute. On a Mac both come
  with Xcode or its command line tools. For [Linux](#linux) and
  [Windows](#windows), see below.

```sh
cargo build                 # debug build of every crate
cargo build --release       # target/release/screens
cargo test --workspace      # all tests
```

Try the CLI on a new project ([CLI reference](cli.md)):

```sh
cargo build --release
alias screens=./target/release/screens

screens init demo.screens --name Demo
screens -C demo.screens validate          # format, tokens, accessibility
screens -C demo.screens a11y home         # what VoiceOver would read
screens -C demo.screens render home       # writes home.png at 2x
screens -C demo.screens inspect home      # fully resolved JSON for agents
screens -C demo.screens breakpoints       # the design system's breakpoints
screens -C demo.screens render home -b lg # a screen at a breakpoint
screens -C demo.screens render home -m color-mode=dark # in a token mode
screens -C demo.screens export --a11y     # every screen and breakpoint, with
                                          # reading-order review images
screens -C demo.screens tokens import ~/Downloads/figma-variables.tokens.json
screens -C demo.screens tokens import brand.css
screens -C demo.screens fmt --check       # canonical formatting, for CI
screens schema screen                     # JSON Schema
```

Add `--json` to any command for machine-readable output.

Before opening a pull request, run what CI runs:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -q -p screens-cli -- -C examples/starter.screens validate
cargo run -q -p screens-cli -- -C examples/starter.screens fmt --check
cargo run -q -p screens-cli -- -C examples/multi-brand.screens validate
cargo run -q -p screens-cli -- -C examples/multi-brand.screens fmt --check
cargo run -q -p screens-cli -- -C design/screens.screens validate
cargo run -q -p screens-cli -- -C design/screens.screens fmt --check
```

Run one crate's tests with `cargo test -p screens-core`, or one test with
`cargo test -p screens-core <name>`.

## macOS

- macOS 26 or newer and Xcode 26 or newer, for the app. The Rust crates alone
  build on older macOS with the Xcode command line tools.

Build and run the app:

```sh
apps/mac/build.sh                       # builds the Rust library with Metal, then the app
apps/mac/build.sh run                   # and opens examples/starter.screens
apps/mac/build.sh run /path/to/my.screens  # full path: the script changes folder
```

`build.sh` runs `cargo build --release -p screens-ffi --features metal`, then
`swift build -c release` in `apps/mac`. It then wraps the executable in
`apps/mac/.build/Screens.app` with `apps/mac/Resources/Info.plist` and compiles
the app icon (`apps/mac/Resources/AppIcon.icon`) with `actool`. Open that
bundle with `open apps/mac/.build/Screens.app`. The app links
`target/release/libscreens_ffi.a`, so rebuild the Rust side after changing it.

Test the Metal renderer as the macOS CI job does:

```sh
cargo test --workspace --features screens-ffi/metal
```

### Testing the Mac app

```sh
apps/mac/build.sh
apps/mac/test-ui.sh            # about two minutes
apps/mac/test-ui.sh main       # one part: main, languages, states, explorations, sections, platforms, conflicts, pulls, component, slots, images, repository, setup, import or slow
```

It prints pass or fail for each check and exits 1 when one fails or the app
leaves a git command running, or 2 when the app isn't built or is older than
its code. **The app comes to the front
and needs the keyboard, so don't type or click until it is done.**

Turn on System Settings > Keyboard > Keyboard navigation first, or Tab skips
buttons and menus and those checks fail.

The app tests itself: it sends key events through its own event queue and
reads its own accessibility tree, so macOS asks for no permission. What this
can't show is a shortcut that macOS or another app takes first, or typing with
another keyboard layout or input method.

Everything is in `apps/mac/.build/ui-tests`, made again on each run:

- a copy of the app with a bundle identifier, and so preferences, of its own.
  The test mode starts only in that copy
- scratch projects with a local folder as their remote, and stand-ins for
  `gh` and `git`, from `apps/mac/uitests/fixtures.sh`. Nothing reaches GitHub.
  They use Helvetica Neue where the examples have Inter, which not every Mac
  has.
  The `git` one runs the real git, slowly when `SlowGitTests.swift`
  or `SlowActionsTests.swift` asks.
  `SlowFilesTests.swift` uses a pipe as a file that is slow to read
- `results/`: screenshots to look over, and the accessibility tree of the
  main window and each sheet as text

`main` goes through the sidebar, the bars over the canvas, the inspector's
tabs, the popovers, the small sheets, the comparison and Settings. It does so
again at the largest text size, in the smallest window, and checks that
nothing overlaps or goes past the edge of its panel. `checkCanvasText` does the
same for the names and labels drawn on the canvas, which aren't controls. It can't tell when a name
is shortened with "…", so look at the `text-` screenshots for that. To add a
place, add it to `places` in `MainWindowTests.swift`.

Display settings are set inside that copy only, never on your Mac. Reduce
Motion and Differentiate Without Color are set and checked to reach the app,
but have no screenshots: the first can't be seen in a still picture, and
nothing draws anything differently for the second.

If the app hangs, so its report doesn't grow for two minutes, the script saves
what it was doing in `results/hang.txt`, stops it and fails.
`SCREENS_UI_TESTS_HANG` sets another number of seconds.

To add a sheet, write an extension of `UITests` like `ConflictTests.swift`,
call it from `runAll` in `Driver.swift`, and make its project in
`fixtures.sh`. To try a project by hand, `apps/mac/test-ui.sh listen sections`
(or another part with a script in the [guide](voiceover-testing.md#scripts))
opens it without running the tests, and `apps/mac/test-ui.sh session` goes
through all of those.
`largeText` checks the open sheet at two larger text sizes.

`checkSaid` does something and checks what the app then has VoiceOver say: the
messages listed, in that order, each once and no others. Announcements go
through `postAnnouncement` in `Announcements.swift`, mostly by way of the
model's `announce`, so the tests hear them all; don't post one another way.
VoiceOver drops a message when another comes right after it, so give one that
belongs to another, such as how the checks went, `follows: true` to add it to
that one. Give one about what a sheet did before it closed `afterSheet: true`:
VoiceOver says that the sheet closed, and would drop it.

Give a list row its name and details with `spokenRow`. VoiceOver reads only the
value of a text that has both a label and a value, and leaves out the name;
`checkBasics` fails on those.

`apps/mac/test-ui.sh speech` checks what VoiceOver really says
([how to run it](voiceover-testing.md#checking-the-words-by-machine)). It isn't
part of the full run, as a person has to turn VoiceOver on.
`uitests/speech.js` writes down each new phrase, and `checkSpoken` in
`SpeechTests.swift` compares them.

Check the rest by hand when you change the app:

- VoiceOver, by following [Testing with VoiceOver](voiceover-testing.md). You
  don't need to know VoiceOver
- full keyboard navigation
- Reduce Transparency, Increase Contrast and Reduce Motion, in System Settings >
  Accessibility > Display, in light and dark appearance

## iPad

The [iPad app](architecture.md#the-ipad-app) opens a project from Files to look at
it, comment on it and change it from the inspector. You need Xcode 26 or newer and Rust's targets for the iPad:

```sh
rustup target add aarch64-apple-ios-sim   # the simulator
rustup target add aarch64-apple-ios       # an iPad
```

For the simulator, build it and install it in the one that is open:

```sh
apps/ipad/build.sh
xcrun simctl install booted target/ipad/Build/Products/Release-iphonesimulator/Screens.app
xcrun simctl launch booted io.github.mikepaggi.Screens.iPad
```

The project's folder has to be in the simulator's Files app before you can open it.

For an iPad with iPadOS 26 or newer, run `apps/ipad/build.sh device`, open
`apps/ipad/Screens.xcodeproj`, choose your team under Signing & Capabilities, and run
it. Leave the team out of what you commit. It has not been tried on an iPad yet
([issue 396](https://github.com/mikepaggi/Screens/issues/396)).

### Testing the iPad app

```sh
apps/ipad/test-ui.sh                          # all, after building the app
apps/ipad/test-ui.sh KeyboardTests            # one class
apps/ipad/test-ui.sh KeyboardTests/testZoom   # one test
```

The tests in `apps/ipad/UITests` open a project, go between screens and layers, read and
edit in the inspector, type on the canvas, add, drag and resize layers there, undo, choose what the View panel shows, comment, export, undo outside changes, pause images that move, and press the keyboard shortcuts.
They also check the names and order that VoiceOver gets. You can keep using the Mac
meanwhile.

- They run in a simulator called "Screens UI tests", made the first time, so your other
  simulators stay as they are. `SCREENS_UI_TESTS_WORKERS=2` runs them in two at once.
- Each test gets its own copy of `examples/multi-brand.screens`. The app opens it without
  the Files picker because of `TestProject.swift`, which does nothing in the app built for
  an iPad. So the tests don't cover picking a folder, or permission for it.
- The tests can't send the Escape key, so they press Command-period, which iPadOS takes for
  it. Try Escape itself with a keyboard.
- They can't put a second finger down during a drag, or press a key during one. So the test
  of canceling a drag has the app cancel it after two seconds (`TestProject.swift`).
- The simulator hides its keyboard once a test presses a key. So the test that text stays above
  the keyboard presses none, and is skipped where the simulator uses the Mac's.
- The report is `target/ipad/ui-tests.xcresult`. Open it in Xcode to see a failure's steps
  and screenshot.

They run nightly with the Mac app's. When you change the app, also check VoiceOver, Dynamic
Type at its largest, Increase Contrast, and dark appearance by hand.

## Linux

Skia needs fontconfig and FreeType headers, and ThorVG needs a C++ compiler and
libclang. On Debian or Ubuntu:

```sh
sudo apt-get install -y libfontconfig1-dev libfreetype6-dev libclang-dev g++
```

On Fedora: `sudo dnf install fontconfig-devel freetype-devel clang-devel gcc-c++`.

Everything except the Mac app and the Metal renderer builds and is tested on
Linux in CI. There is no Linux app yet.

## Windows

The Rust crates build with the MSVC toolchain (install "Desktop development
with C++" from the Visual Studio Build Tools) and are tested on Windows in CI.
They also need [LLVM](https://releases.llvm.org) for libclang. If the build can't
find it, set `LIBCLANG_PATH` to its `bin` folder.
Git for Windows checks out with CRLF by default, which the git tests do not
expect: run `git config --global core.autocrlf false`, as CI does.

The app shell is WinUI 3 (Windows App SDK, C#) in `apps/windows`, thin over the
same JSON commands the Mac app uses. It needs the .NET 8 SDK. Build it with
`apps/windows/build.ps1`, which builds the core as a DLL (`screens_ffi.dll`)
and copies it beside the app; `build.ps1 run [dir]` builds and opens a project
(default: the starter example), the way `apps/mac/build.sh` does.

After building, run `dotnet run --project apps/windows/tests` from the repository
root. This checks the shell models and DLL together on temporary projects,
including state rendering, edits, undo and redo, reload, libraries and agent
instructions. It also imports a captured page, edits a path, compares renders
and resolves a conflict between two temporary local Git branches.
The SDK writes machine-specific paths to ignored `obj` folders.
Keep those folders and the `bin` build outputs out of git.

Run `.\apps\windows\build.ps1 run` to open the starter project. Use Tab to
reach the lists, arrows to select rows and Enter to choose a combo box item.

- Use the Sidebar and Inspector buttons to give the canvas more room. F6
  and Shift+F6 skip hidden panes. Narrow the window until just one panel
  fits, then switch between panels. At the smallest widths a panel replaces
  the canvas until you close it. Widen the window and check that the panes
  return to your previous choices.
- **File** opens or creates a project, creates screens, captures pages,
  imports and exports artwork, manages the library and connects an agent.
  **Edit** has undo, redo and clipboard commands. **View** has All Screens,
  Design system, comments, changes and zoom. **Screen** organizes the project
  and manages states. **Layer** renames, groups and rearranges layers.
- Use Alt and the menu's access key, or focus the menu bar and use the arrow
  keys. At narrow widths the menus move onto a separate row.
- Above the canvas, select Base or a named breakpoint. Use Left and Right
  to move between widths. A narrow window combines the widths into a
  picker. Its tooltip gives the width in points. The plus button offers
  unused breakpoints when editing Base in the Default state. Choose
  the state and design system preview beside the breakpoints. Language and
  playback move to a second row when space is tight.
- Below the canvas, check that the drawing tools stay centered when there
  is room and move left as the window narrows. Zoom sits at the bottom
  right and moves above the tools if the two groups would overlap.
- Home opens first. In **Layers**, select Settings and press Down to see
  What's new. The Section filter appears when there are sections or
  explorations to choose from. Indent guides show nesting. An unnamed
  text layer shows its text in quotes.
- Choose **Library** and filter by component name, token path or value.
  Press Enter on a match to see its details and usages. Follow a screen
  usage to return to Layers with that layer selected. The design system
  button opens the full browser, including mode previews and library setup.
- Choose a layer or click the canvas. Check its outline and inspector, then
  choose the first row in Layers to inspect the screen. At the md breakpoint
  the starter screen should fit at 768 × 1024 points. Resize the window and
  check that it stays centered. Motion follows the Windows animation setting.
- On a disposable project, select a text layer, choose an unspecified state
  and edit its text. Apply writes immediately. State edits apply at all widths.
  In Default, breakpoint edits apply from that width up. Check Default, return
  to the state, then try Undo and Redo. Changes from another editor reload
  automatically and keep the selection when it still exists.

New project scans the folder you pick for an app and tokens. Review the
suggested settings, name and destination before creating. Library previews
the effects of attaching, replacing or detaching a library. Connect agent
shows the core's setup steps for the chosen agent. You can select and copy
the instructions. The app leaves agent configuration to you.

![The Windows workspace with Home open, the layer hierarchy on the left, view and drawing controls around the canvas and the inspector on the right.](images/windows-workspace.png)

### Windows settings

Open **File > Settings** with or without a project. By default, Screens
reopens the last project that loaded successfully. A folder supplied on
the command line takes precedence. If the remembered project is missing,
use Open to pick another. Turn off reopening to forget the path.

Canvas appearance follows Windows by default. Choose Light or Dark to
override it. Optionally preview matching light and dark token modes when
a collection has both. Width-based collections keep following width.
An explicit mode preview wins until you switch back to Canvas appearance
or open another project. These preferences live on this PC in
`%LOCALAPPDATA%\Screens\window.json`. Tests override the directory with
`SCREENS_STATE_DIR`.

With a project open, you can also require design tokens and enter CSS
colors for the light and dark canvas backgrounds. Clear Dark to use Light,
or clear both to restore the default. Save applies the shared settings
in one undoable edit. If validation fails, correct the entries in the
dialog and save again.

Run `dotnet run --project apps/windows/tests -- --settings` for startup
and preference checks. After building the app, run
`./apps/windows/tests/keyboard-ui.ps1 -Settings` on an interactive desktop
to check validation, saving, relaunch, reset and opt-out.

### Windows canvas authoring

Open a disposable project and press Ctrl+N. Enter a name and an unused ID
using letters, digits, underscores or hyphens. Choose Blank or a project
template. The built-in Blank uses the project's `color.surface.default`
fill token when available so text and background change modes together.
Create opens and focuses the new screen in the sidebar. Press F and Enter
to place a frame immediately. Changes save immediately.

- Use Default for drawing and structural edits. Resize with the handle on Base. Press F
  for Frame, T for Text or V for Select. Click or drag to draw. For keyboard
  placement select the screen or a frame in Layers, then press F and Enter.
  With the new frame selected, press T and Enter, type the title, check
  Heading and choose Apply. Double-click text or press Enter on a text layer
  to edit it. Enter applies the text and Escape cancels.
- Drag a layer to move it, including into another frame. Drag the selection's
  bottom right handle to resize. In auto layout a line shows the insertion
  point. Absolute layers stay free. Use Move into frame and the layer order
  commands for keyboard placement. Release the pointer to
  save one step or press Escape before releasing to cancel. Ctrl+R opens
  width and height. Ctrl+arrow nudges one point, Ctrl+Shift+arrow ten.
  Plain arrows on the canvas follow reading order. F6 travels between panes.
- Turn the wheel to zoom around the pointer. Use the minus and plus buttons
  or Ctrl+minus and Ctrl+plus to zoom around the selection. Choose the
  percentage for Zoom to fit, 50%, 100%, 200% or 400%. Ctrl+1 shows actual
  size and Ctrl+0 fits the page.
  Middle-drag, Space-drag or Alt+arrows pan. Fit resets the pan. Selecting
  a layer from Layers or reading order brings it into view at the current zoom.
- Right-click a layer in either view, choose Layer or press Shift+F10.
  Ctrl+X/C/V cut, copy and paste one layer as JSON. Select a frame to paste
  inside it. Ctrl+D duplicates, Delete removes, F2 renames, Ctrl+G wraps
  the selection in a frame and Ctrl+Shift+G ungroups. Ctrl+[ and Ctrl+]
  send back or bring forward one place. Add Shift for backmost or frontmost.
  Use Move into frame or Move out to change the parent. Undo with Ctrl+Z,
  redo with Ctrl+Y or Ctrl+Shift+Z.
- **File** exports the screen to PNG or SVG, exports the selected layer to
  SVG, or imports SVG paths into a new frame. Import can be undone. The
  project still checks colors, text contrast and other rules. Review any
  import warnings. If writing a PNG or SVG fails, the status message includes
  the destination and the system error. Embedded images are tracked separately in #382.

Run `dotnet run --project apps/windows/tests -- --canvas` for the disposable
card, history, rejection, hit testing, export and import checks. The keyboard
script below also creates a screen, frame and heading, checks UI Automation
bounds at fit and actual size, resizes by keyboard, cancels an edit and checks
layer history, grouping, reparenting and disabled menu explanations. Add
`-TestClipboard` with an empty clipboard to exercise copy, cut and paste.
The shell tests lock existing PNG and SVG files to verify that failed exports
identify the destination and leave the files and project unchanged.

For a manual pass, repeat the card workflow once with the pointer and once
using only the keyboard. At both zoom levels click the heading and compare
the outline with keyboard focus after resizing the window and moving it
between displays. Check that Escape during a drag leaves the file unchanged.
Reopen after redo and check the positions, order, parent and text. Cancel
each picker, then open the three exports and check that the layer SVG omits
its siblings. Import an SVG and undo. Repeat with Narrator, a contrast theme
and animations off. Record these observations separately from script results.

### Windows responsive canvas

- On Home in the starter project, choose **All** beside Base or press
  Ctrl+Alt+B. Ctrl+0 fits all widths. Click a layout to activate it, use
  Left and Right on the width buttons or choose a width in the narrow picker.
  The outline marks the active layout. Its layers and reading order are
  the ones available to the inspector and Narrator.
- In Default at md, drag Sign in after Create account or press Ctrl+].
  Check the order in Base, md and lg. Adding and pasting layers shows them
  from md up. Delete hides them from md up. Grouping, ungrouping and moving
  to another parent change the tree at every width. Use the inspector to
  change dimensions at md. The minus button explains which overrides will
  be lost before removing a breakpoint. Cancel once, then remove md. Undo,
  redo and reopen. Check that lg retains its own overrides.
- In **View → All Screens**, drag a screen within or between sections or
  outside them. Drag a section by its name or margin and a note within its
  section. Escape cancels the drag. Tab follows the rows. Enter opens a
  screen, section actions or a note. Ctrl+M or right-click offers placement
  by keyboard, including a destination for a screen. Use Fit or Ctrl+0 to
  see the whole project. Escape returns to the editor.

Run `dotnet run --project apps/windows/tests -- --phase13` for breakpoint
geometry and edit history and `--organization` for drop destinations.
Run `apps/windows/tests/keyboard-ui.ps1 -PhaseThirteen` after a Release build
for the board, removal history and opening a screen. Separately check the
gestures above by hand and listen to Narrator as you Tab through sections,
screens and notes. Repeat with a contrast theme and increased text size.

### Windows linked platforms

Open a disposable copy of `design/screens.screens`. The three
Main window screens already share a view. Creating these links in the app is separate
work ([#459](https://github.com/mikepaggi/Screens/issues/459)).

- Choose Mac, iPad or Windows above the canvas. Use Left and Right on the buttons
  or the **Platform** picker when space is tight. **View → Previous
  platform** (Ctrl+Page Up) and **Next platform** (Ctrl+Page Down) also
  change the active screen. A switch clears the selected layer and opens
  the base layout. A shared designed or described state stays selected.
  A missing state falls back to Default. Standalone screens and
  explorations have no platform bar.
- Choose **All platforms** (Ctrl+Alt+P) to compare base layouts at one
  zoom. Fit with Ctrl+0, zoom with the wheel and pan with Space and drag.
  Click another frame to edit it without changing the zoom. The outline,
  status, layers and inspector follow the active platform. Check that an
  edit changes only that screen, then undo. Selecting a breakpoint or
  showing all widths ends platform comparison. **All Screens** opens the
  project overview and returns to a single layout.
- Toggle **Show platform strip** beside the choices or in **View**.
  Tab to a thumbnail and press Space to edit that platform. The strip and
  Previous and Next commands keep a comparison open.
- Linked production screens in the same section share a sidebar row.
  **View → Combine platforms in sidebar** switches to separate rows and
  back. Move a combined row from Sections or **Screen → Organize** and
  undo once. Drag just one screen in **All Screens** to split the row.
  It remains in the platform bar. Reopen the project and check the strip,
  grouping and last platform in each combined row. These preferences stay
  in the user's app data, outside the project.

After building, run `dotnet run --project apps/windows/tests -- --platforms`
for model and DLL checks. On a Windows desktop,
`./apps/windows/tests/keyboard-ui.ps1 -Platforms` checks UI Automation
labels, keyboard navigation, comparison, resizing, grouping, reopening
and file hashes on a copy.
For hands-on verification, repeat the workflow on Mac and Windows,
including frame activation after zoom and pan, keyboard focus after undo,
Narrator's active labels, contrast themes, enlarged text and reduced motion.

### Windows responsive inspector

Choose a layer and press F6 from the canvas. Tab through the inspector
and use Space to choose **Design**, **Accessibility** or **Checks**.
The tabs stay visible as the properties scroll. Design groups size,
appearance, type and layout for the selection. Increase Inspector text
under Canvas to stack values below their labels.
The scope under the layer name also appears beside the active field. Base edits
apply wherever no override replaces them. A breakpoint changes that width
and wider. A state changes every width, even when previewed at a breakpoint.
Select the screen in Base and Default to add a project breakpoint.

- Choose X or Y for a position inside the parent. Auto layout places flow
  children. Turn on Absolute position to place one freely. Width and Height
  accept points, a dimension reference, `hug` for content and `fill` for flow
  children. Component descendants belong to their component.
- Press Enter on a property to edit it in place. Type a value or pick a
  compatible token. Color swatches include the token name and value. Use
  **Choose color** for a custom color or **Installed fonts** for a font family.
  Image source takes a project-relative path or file reference. **Preview**
  draws a temporary change. Escape, Cancel or changing the selection drops
  the draft. **Apply** saves one edit. Enter also saves a single line.
  A refusal appears beside the field so you can correct it. Clear an optional
  field to remove it at the current scope.
- Under **Behavior**, choose **Opens screen** and **Shows state** independently.
  **Normal design** returns to the default state. **None** removes the
  destination or transition. Edit **When used**, **Rules** and **Notes** on
  a layer or select the screen for **Screen notes**. Enter one rule or
  screen note per line. Ctrl+Enter saves multiline text. Behavior applies
  at every width and in every state. Try clearing one field, undoing,
  redoing and reopening the project to check the other fields stayed intact.

![The Windows inspector edits the selected heading’s screen destination inline. The change applies at all widths and in all states.](images/windows-inline-behavior.png)

- On a disposable screen, place two or more cards in a frame, then choose
  Add auto layout. The frame stacks them vertically. Wrap in auto layout
  makes a new parent in Base and Default. At md choose row, enable Wrap,
  and set a fixed width narrow enough to start a second line. Drag a gap
  or padding handle and release to save, or press Escape to cancel. The
  Gap and four Padding fields give keyboard access to the same values.
  Use Move earlier or Move later on a child. Check Base, return to md,
  reset sibling order, reset the frame and reopen. Reset layer removes all
  its overrides here as one undo step. Show buttons restore hidden layers.
- Open **Checks** and activate a diagnostic with Enter to select its state,
  width and layer. A missing accessible name opens **Accessibility**.
  For a component descendant, inspect the owning instance. Set Role,
  Accessible name, Hint or Decorative and compare the refreshed diagnostics
  and reading order with the canvas. Inspector text follows Windows unless
  changed for this window. [Canvas appearance](#windows-settings) persists.

![The Intro frame selected on Windows, with blue spacing handles on the canvas and the Gap and Padding controls in extra-large inspector text.](images/windows-inspector.jpg)

Run `dotnet run --project apps/windows/tests -- --inspector` for the temporary
layout, spacing, type, appearance, image source, accessibility, behavior,
rejection, history and reopen checks. Run the keyboard script below with `-Cli` for a
deliberately unnamed button in the empty state. The fixture reports an
expected accessibility error until the script corrects its name. It also
checks the inline pickers, preview cancellation, rejection, selection changes,
behavior notes, large text focus and wide gap reset.
For manual verification, repeat the spacing drag and cancellation at two zoom
levels. With Narrator, listen for each field's name, scope, refusal and
restored focus after Apply or Cancel. Check the reading order and focus
with a contrast theme, enlarged Windows text and animations disabled.

### Windows design systems and components

![The Windows Library sidebar lists components and tokens. Accessibility shows the selected heading’s role and the screen’s reading order.](images/windows-library.png)

Open **View → Design system** or search in the **Library** sidebar. Details
open in the workspace. Use **Back to canvas** or Escape to leave. After
following a screen usage, choose **Return to selection** to restore the
previous screen, breakpoint, state and layer. Type the first letters in a token or
component picker and press Enter to select it. The page lists collections,
defaults, file sources, project overrides and validation problems. **Manage
library** and **Library** both show the proposed changes before you attach,
replace or detach a folder. Library definitions are read-only. Creating the
first project override of a shared token is tracked in [#383](https://github.com/mikepaggi/Screens/issues/383).

- Open **Token details and usages** for the value in each applicable mode,
  source, aliases and references. Copy the reference or follow a screen
  usage to its layout and layer. In the inspector, choose a compatible
  token or snap a numeric gap or padding to the spacing scale. Use **Create
  token** beside a raw value to name it in this project. Undo restores both
  files. Project rules can require tokens. Check Preview or the status line
  for the reason an edit was refused.
- Choose **Preview** for a collection to change the view without saving.
  The Design system button’s tooltip names the preview. Choose **As designed** to clear it.
  To save a mode, select the screen, a frame or an instance in Layers
  and choose **Set** for the collection in the inspector. **Inherit**
  clears that assignment. A screen state can set modes on frames and
  instances. Width-based collections follow the layout automatically.
- In Base and Default, select a layer and choose **Create local component**.
  Open its contract from the instance or the design system. Inspect props,
  code mappings and usages. **Place instance** adds another copy to the
  screen or a frame. Change props and toggle states on the instance.
  Select an appearance in Preview to zoom in. **Edit state appearance**
  changes a local definition for all matching instances. Enter a state
  such as `focus` or `hover+focus`, choose a variant or all variants, then
  a layer and field. Reset clears just that field in that look.
- Select an instance to outline its named slots on the canvas. Select a
  slot in Layers to place a component or move an existing layer into it.
  The frame and text tools also accept a slot as their destination.
  Slot content belongs to this instance, including for library components.

Run `dotnet run --project apps/windows/tests -- --system` for disposable
Shop and Starter checks. Shop tests attachment, overrides, usages, promotion
and refusals. Starter supplies the mode collections, component states and
slots. The keyboard script below checks token details, mode preview, slot
access, prop isolation, undo, variant navigation and usage focus.

For manual checks, repeat with Narrator, a contrast theme and animations
disabled. Listen for the collection and selected mode, the slot name, the
state and variant, and the refusal reason. Check the focus indicator after
following a usage and after undo. Record these observations separately.

### Windows project organization and review

- In **New project**, scan a folder and select detected apps, the first
  platform and any other targets. Choose token files to import or use the
  starter tokens for the sample screens, form or list. Review the destination,
  content, size and optional code link before creating the project.
- Open **Screen → Organize → Add platform** to preview changes. Uncheck changes to
  exclude them and review the remaining set. Cancel leaves the project alone.
- Choose **Sections** in Layers to list screens and notes in reading order.
  Create a section, move the selected screen, or open a section to rename,
  reorder or remove it. A section needs a production screen to have a position.
  Removing a section deletes its notes and keeps its screens. Select a note
  to edit its text or position it before the first screen or after a named screen.
  Remove individual notes from the section’s actions. Ctrl+Z restores removals.
  **View → All Screens** [lets you rearrange the canvas](#windows-responsive-canvas). Tab to a section, note or screen
  and press Enter to arrange it, edit the note or return to the screen list.
- Use **Organize → Explore a copy** to try a design. The sidebar identifies
  production and its explorations. On a copy, open production or review
  promotion. Compare the two previews, sizes and states, and check for a
  warning that production has changed. Promote separately to keep both.
- In **Screen → States and behavior**, create and rename states, explain why one
  isn't needed or remove it. Review changed and hidden layers in the current
  layout, reset a layer or follow a control's screen or state target.
- Press C or choose **Add comment** to click a point or drag an area on
  the active canvas. Escape cancels. Press C then Enter on a layer to
  comment on it. **View → Comments** (Ctrl+Shift+C) also accepts coordinates.
  Select a pin or a thread to read replies and move between threads. Copy
  one thread or choose **Copy all open threads for Agent** in Comments.
  Resolved threads stay in the list for reopening and lose their pins.
- **Outside changes** announces a batch and marks affected screens and
  layers. Choose a screen to inspect it. Undo the batch while it is still
  last in history or dismiss it to keep the edits. If a dialog reports
  newer work, review that version before trying again.

Run `dotnet run --project apps/windows/tests -- --organization` after
building. The test uses disposable projects and a second editor session.
Run `apps/windows/tests/keyboard-ui.ps1 -Organization` for keyboard and
UI Automation checks on a temporary Starter copy. Add `-TestClipboard`
only when it is OK to replace the clipboard with the test requests. The
standard run checks the pin names and thread controls without copying.

Record manual results separately. With Narrator, check the name and status
of a thread, the outside-change announcement and focus after opening a
screen from All Screens. Repeat with a contrast theme and animations off.
Check pin and outline visibility, keyboard focus and menu access at narrow widths.
Repeat the same tasks on Mac with the same projects. Follow a shared token
usage and return, move a note, remove a populated section, undo and reopen.
Zoom and pan before placing a point and dragging an area in both directions.
Check that an outside edit during confirmation prevents a stale removal.

### Windows GPU canvas

The Windows build script enables `screens-ffi/d3d` by default and
downloads a separate prebuilt Skia on first build. The first frame draws
on the CPU. While Direct3D starts in the background the CPU keeps drawing.
Once ready, the app redraws the latest view into a WinUI swap chain on
a hardware adapter. If initialization or drawing fails, the CPU handles
the rest of that window's lifetime.
Exports and comparisons still use the raster renderer.

Set `$env:SCREENS_SHOW_RENDERER = '1'` before launch to see the active
renderer and canvas size in physical pixels in the title bar. Set
`$env:SCREENS_RENDERER = 'cpu'` to force raster drawing with the same DLL.
Remove those variables to return to normal behavior. Use
`./apps/windows/build.ps1 -Gpu:$false` to omit Direct3D from the build.

Windows CI compiles the GPU tests. On a machine with Direct3D 12 hardware,
run these from the repository root in an interactive session with the
renderer override unset.

```powershell
cargo test -p screens-render -p screens-ffi --features screens-ffi/d3d --lib d3d_ -- --ignored
./apps/windows/build.ps1
./apps/windows/tests/keyboard-ui.ps1 -Renderer d3d
./apps/windows/build.ps1 -Gpu:$false
./apps/windows/tests/keyboard-ui.ps1 -Renderer cpu
```

The hardware tests compare a GPU frame to the CPU rendering and check
presentation across size and scale changes. The keyboard test checks the
active renderer before and after resizing the window when given `-Renderer`.

To compare renderers, run `./apps/windows/tests/benchmark.ps1` on an
interactive desktop. Keep the test windows visible and leave their size
alone. The script builds a separate Release executable with timing enabled.
It opens copies of the starter and Mac app examples at two window sizes,
alternating CPU and Direct3D launch order over four rounds. Use `-Runs 1`
for a quick check. On multi-adapter systems, `-Adapter Radeon` selects a
hardware adapter by a case-sensitive substring of its DXGI name for the
test process only. An unmatched filter fails the GPU measurement.
Each launch moves the cached design slightly on each
WinUI composition callback, warms up for 24 redraws and measures 120.
After timing, the Direct3D runs simulate a rejected panel attachment and
check that two consecutive frames draw on the CPU.

Look in the printed `bin/measurements` folder for raw JSON, `runs.csv`
and `summary.csv` (medians across launches). Startup ends when the first
CPU draw returns. For GPU runs, `GPUReadyMs` counts from that point through
the first GPU draw. `HandoffDrawMs` times that draw including panel attachment.
`PendingDraws` counts CPU redraws during setup and `MaxGapMs` records the
longest gap between composition callbacks through the switch. The timed
GPU samples start after the switch and warmup. Draw times cover UI thread
work through bitmap invalidation or swap chain presentation. Redraw
intervals measure callback cadence.
Neither metric tells you when a frame reached the display. CPU time covers
the whole process and can include work on multiple threads.

### Windows packages

Use the same build tools as above, including the Visual Studio x64 C++ runtime
redistributable files. From the repository root in PowerShell, run

```powershell
./apps/windows/package.ps1 -Version 0.1.0
./apps/windows/tests/package.ps1 -PackageDir apps/windows/bin/packages/Screens-0.1.0-win-x64-unsigned
```

The first command restores the pinned WiX tool, publishes the x64 app with
.NET, Windows App SDK and the C++ runtime, and writes an MSI, a portable ZIP
and SHA-256 checksums under `apps/windows/bin/packages`. Use a higher
`major.minor.patch` for each release (maximum `255.255.65534`). The MSI installs
in `%LOCALAPPDATA%\Programs\Screens` for the current user and adds Screens to
Start. Remove it from Installed apps. For the portable build, extract the whole
ZIP before running `Screens.exe`. Capture pages needs the WebView2 Runtime
and stores its profile in `%LOCALAPPDATA%\Screens\WebView2`. Git and GitHub
actions use the user's own `git` and `gh`.

The second command checks the hashes, installer version, scope and shortcut,
then extracts the MSI without installing it and compares every file with the
ZIP. Add `-Interactive` on a Windows desktop to run keyboard, organization,
text and playback tests against the ZIP. It also tests single and batch capture
and Changes against the extracted MSI. All use temporary projects.

For a signed build, install the Windows SDK signing tools and pass
`-CertificateThumbprint` for a code-signing certificate in Current User > Personal
and `-TimestampUrl` for its RFC 3161 service to `package.ps1`. SignTool signs
and verifies the executable, managed DLL, Rust DLL and installer. The ZIP
contains the same signed binaries. Unsigned packages have `-unsigned` in their
names. A signing error stops the build.

[Windows release](../.github/workflows/windows.yml) runs manually. Enter the
version and select signing only on `main`. For signing, restrict the
`windows-release` environment to `main` and configure its `WINDOWS_PFX_BASE64`
and `WINDOWS_PFX_PASSWORD` secrets and `WINDOWS_TIMESTAMP_URL` variable.
The runner imports the certificate for this build and removes its key afterward.
The workflow keeps the checked packages as an artifact for 14 days. Publishing
a GitHub release is a separate step.

#### Windows installer lifecycle

Use x64 PowerShell 7 from the repository root with two trusted package folders
from Git builds. Keep each MSI, ZIP and checksum file together. Checksums
detect changes to the files but do not authenticate their source.

```powershell
./apps/windows/package.ps1 -Version 0.17.0
./apps/windows/package.ps1 -Version 0.17.1
$pair = @{
    Older = 'apps/windows/bin/packages/Screens-0.17.0-win-x64-unsigned'
    Newer = 'apps/windows/bin/packages/Screens-0.17.1-win-x64-unsigned'
}
./apps/windows/tests/installer.ps1 @pair
./apps/windows/tests/installer.ps1 @pair -Rehearse
```

The default check verifies both releases by administrative extraction. It
checks version order, product codes, upgrade family, per-user layout, Start
shortcut metadata, signatures, app commits and matching ZIP and MSI payloads.
On an interactive desktop, `-Rehearse` also opens the ZIP builds through
temporary shortcuts. UI Automation saves a unique note on the starter
project's title, reads it back in the newer app and checks the project files
for changes. Neither command installs anything. CI uses synthetic inventory
and simulated MSI operations in `tests/installer-selftest.ps1` plus a single
unsigned package comparison.

**Only run the following in a fresh disposable Windows account or VM.** Use
an interactive standard user with a local profile. A separate desktop or
worktree shares installation state. Copy the checkout and package folders
into the test environment and set `$pair` there. Type the disposable user's
exact `whoami` output in place of the example. The script checks the name,
but only the operator can confirm the account is disposable.

```powershell
./apps/windows/tests/installer.ps1 @pair -InstallInDisposableAccount -DisposableUser 'TESTVM\ScreensTest'
```

The check refuses administrators, running copies and existing Screens
registration, folders or shortcuts. It installs the older MSI, launches the
actual Start link with a temporary starter copy, saves the note and upgrades
in place. It checks one matching per-user registration and shortcut, the
running executable path and hash, and the saved note. The test verifies
the installation context and user SID with Windows Installer. On Windows
build 26300 the uninstall entry appeared under HKLM even for a standard
user, so its registry location alone cannot establish the install scope.
The older MSI must
then fail with the downgrade message and the new app must still reopen the
edit. Cleanup attempts removal by product code only for successful test
installs with matching per-user registration. It checks for leftovers and
compares the project again before deleting its temporary workspace. If it
fails, inspect the disposable profile and discard it before retrying.

Keep the JSON report from `apps/windows/tests/bin/installer-*.json`. It
records mode, Windows build, account type, package identities, SHA-256
hashes, results, skips and leftovers. Keep console output and verbose MSI
logs private. A passing rehearsal or simulation leaves installation unverified.
For an approved signed run, set `Newer` to the signed package directory and
pass `-ExpectedPublisher` with the independently verified certificate subject.
All four signed files must match it and have valid timestamped signatures.

### Windows keyboard and Narrator

Run `apps/windows/tests/keyboard-ui.ps1` from the repository root after building,
in an interactive Windows session. It opens a temporary starter copy, posts
keys only to that app's focused window and reads its UI Automation tree.
It checks names, roles, bounds, reading order, pane navigation, selection and
screen changes. With a debug CLI build, add `-Cli .\target\debug\screens.exe`
to check that an outside text edit updates the focused heading in place.

- F6 moves between the toolbar, sidebar, layout controls, canvas and inspector.
  The drawing tools below the canvas belong to the layout controls pane.
  Shift+F6 goes back. Tab and Shift+Tab move between controls.
- The canvas is one Tab stop. Arrow keys follow the core's reading order.
  Home and End jump to the first and last entries. Focus selects the layer
  for inspection. Escape returns to Layers, where decorative layers are
  available too. A button or link in the design describes what the design
  contains. It does not perform an action in the editor.
- For a listening check, start Narrator and turn scan mode off to send arrows
  to the app. On Home, Tab from State through Preview language and Playback
  to “Welcome back” and listen for a
  level-one heading. Arrow through the text and group to “Sign in” and
  “Create account”. Each button should be read once. The decorative logo
  should be skipped. Check the focus indicator with a Windows contrast theme,
  then try Shift+F6 and listen for the layout controls. The optional Speech
  Recap test below checks two phrases when Narrator makes them available.

#### Windows accessibility reports

Use PowerShell 7 on Windows with Visual Studio C++ tools and the Windows SDK.
The first run builds a small UI Automation and Windows OCR probe. Run from
the repository root.

```powershell
./apps/windows/tests/accessibility.ps1 -SelfTest
./apps/windows/build.ps1
cargo build --locked -p screens-cli
./apps/windows/tests/accessibility.ps1 -Isolated -Workflow canvas
./apps/windows/tests/accessibility.ps1 -Isolated
```

Only `-SelfTest` runs in CI. It raises zero, one and two real live region events
on hidden Windows Forms controls, includes an unrelated sender, and checks
that wrong focus, missing or repeated events and wrong text fail. It tests
English OCR on a synthetic image if available. None of these steps opens
Screens or measures Narrator.

The other commands need a signed-in Windows desktop. **Without `-Isolated`
the test windows take focus.** Leave the keyboard alone during those runs.
`-Isolated` creates a temporary Windows desktop in the same session without
switching to it. This still uses your Windows account and accessibility
settings. It does not simulate a fresh account or a physical display change.
The tests post keys only to the disposable app's focused window.

Choose one workflow or omit `-Workflow` for all except speech. Each starts
from a temporary project. The keyboard paths share setup and checks.

| Workflow | Checks |
| --- | --- |
| `canvas` | Reading order, pane focus, compact layouts, drawing tools, authoring, zoom and undo |
| `inspector` | Outside edit with focus, inline validation, Apply and Cancel, inspector text size and diagnostics |
| `systems` | Library search, mode preview, instance edits and usage navigation |
| `organization` | Sections, notes, return from All Screens, pins, threads and outside changes |
| `platforms` | Linked views, active labels, narrow picker, grouping and reopen |
| `breakpoints` | Fit, cancel and confirm removal, undo, redo and All Screens |
| `playback` | Playback controls, text spans, translation and overflow |
| `capture`, `batch` | Loopback WebView2 capture, Changes and batch retry |

The script prints the JSON path under `apps/windows/tests/bin`. Use
`-Report path.json` to choose another. A failed workflow records the error,
skips its remaining steps and lets other workflows run before returning
failure. Check each result, including skipped and inconclusive steps.
The report records the checkout and app DLL hash, Windows settings,
window DPI, renderer when available, control properties, keyboard focus
and bounds. In `canvas`, selecting Pen and Select must each produce exactly
one Status live region event and the expected status text. Events are
counted from the app window, with 750 ms for duplicates. Text is read from
the control separately. Neither proves speech.

To check larger system text, a contrast theme or reduced motion, rerun the
same workflow in a session with that setting enabled. Compare the recorded
settings and bounds. The runner changes no system preferences. Restore any
settings you changed by hand. Record visual clipping, contrast, pointer use
and listening separately.

Run `./apps/windows/tests/keyboard-ui.ps1 -ToolContrast` before and after
switching to a contrast theme. It switches between Select and Pen, returns
focus to the heading and checks that each button visibly changes in the
test window. It keeps the images in memory and leaves Windows settings alone.

#### Optional Narrator Speech Recap

Use a clean, dedicated desktop session with English Narrator, no unrelated
speech and no open recap. Start Narrator and turn scan mode off. Run
`./apps/windows/tests/accessibility.ps1 -Workflow speech`. After the random
heading and “Create account” have been read, press **Narrator+Alt+X** and
leave Speech Recap in front for the probe. Close it afterward, restore scan
mode and turn off Narrator if you started it.

On build 26300 UI Automation exposed panes without transcript text. The probe
only asks the foreground Speech Recap window owned by Windows Narrator to
paint its client area into memory. It never reads the desktop or clipboard.
Local Windows OCR returns only counts for the random test heading, “Create
account” and an absent phrase. Each digit in `110` is a count capped at two.
Only that result passes. An unavailable reader is skipped and empty, partial,
duplicate or unexpected matches are inconclusive. A match shows words in
the recap. It cannot establish timing, intelligibility or whether a person
heard them.

### Windows capture, Changes and paths

After building, run `apps/windows/tests/capture-ui.ps1` from the repository
root in an interactive desktop session. It opens a disposable starter copy,
serves a page on loopback and uses UI Automation to import and compare it.
Run it again with `-Popup` on the input desktop to check that a sign-in page
can notify its opener and close. Leave the keyboard alone during this check.

- Capture pages needs the WebView2 Runtime. Enter an HTTP or HTTPS address,
  choose Go and navigate in the preview. Choose Capture for the current page,
  optionally including every project breakpoint and a dark color pass. Review
  the address before choosing Add screen. Visible personal data can end up in
  Git. Each import adds a screen under Imported and is one undo step. Repeat
  for each page, or use Discover app screens with a project linked to code.
  Select only the missing pages you want. Copy agent request copies their
  routes and source files for an agent. Capture selected uses the address's
  origin for web routes. Check the destination and privacy notice first.
  The reader waits for requests and page changes to settle, up to a limit.
  When you open a sign-in window, the dialog shows its site above a separate
  web view. The original page stays open to receive the result. The dialog
  returns to that page when the sign-in window closes. Choose **Return to page**
  to leave it yourself. Only the original page can be captured. Automatic
  popups and additional windows from the sign-in page are blocked.
  Cancel batch stops remaining work. Imported pages stay. Review losses
  and failures, then use Capture selected again to retry checked pages.
- Changes uses Git for Windows. Start local history if the project is outside
  a repository. Choose a file to read its diff or discard its changes. Commit
  project includes all changed files in the project folder. Compare screens
  shows before and after images and field changes at a chosen layout and state.
  Choose a changed layer to outline it on both sides, including in PR review.
  File diff opens the unified diff. Screen conflicts show both commits with
  the field choices. If a local history sits inside another repository, use
  Choose repository to keep it, decide later or back it up and switch.
  Reopen Changes and choose the repository again to restore the backup.
  Branches switches or creates a branch. Fetch, Pull and Push use the configured
  remote. Pull asks which side to keep for each conflict before merging.
- Pull requests uses the signed-in GitHub CLI. Select a request to compare
  its commits, submit a review or merge if allowed. New pull request pushes
  the current branch when you confirm. For offline testing use the DLL tests
  above and avoid these network actions.
- On Base and Default, choose Pen (P) and click points. From the keyboard,
  move with arrows (Shift for ten points) and press Space to add an anchor.
  Backspace removes the last point. Enter finishes an open path and C closes
  it. Pencil fits curves to a drag. Escape cancels. Select a shape and choose
  Combine shapes to preview union, subtract, intersect or exclude. The bottom
  shape keeps its appearance. Apply affects all layouts. Ctrl+Z undoes it.
- Edit points on canvas shows anchors and the selected point's handles.
  Drag either, holding Alt to split handles. Page Up and Page Down select
  points. Arrows nudge by one, Shift by ten. S smooths, K makes a corner,
  Delete removes a point, C toggles closure and Escape ends editing.
- Select a path in Layers or on the canvas. Edit path lists anchors by subpath
  and position. Tab through the controls to move a point, edit its incoming
  or outgoing handle, insert near a coordinate, delete, smooth, make a corner,
  or toggle the subpath closed. Coordinates use screen points. Apply changes
  the displayed design. Convert to path changes a rectangle or ellipse at all
  widths. Use Undo to reverse either edit.
- In a text layer's inspector choose Style or link a range, select words,
  then choose bold, italic, underline or link. Create localized string assigns
  an ID. Edit string opens the language tag, then the words. Enter a different
  tag such as `ar` to add a translation. Preview language switches the canvas
  and export, including expanded and right-to-left test languages. An outline marked **!**
  identifies text that does not fit. Choose its overflow message to locate it.
- Playback pauses, resumes, restarts or shows stills. With Windows animations
  disabled, choose Play from start to opt in for this view. Select an animated
  image and choose Duration, loop and still to set looping or a time in seconds.
  Files → Export PNG uses the still even while the canvas plays.

![The Windows text style dialog with just “Welcome” selected in the starter heading.](images/windows-text-range.png)

Run `dotnet run --project apps/windows/tests -- --phase10` for disposable
drawing, translation, still export, discovery and history checks. The full
shell suite also compares local commits and renders both sides of a conflict.
Run `apps/windows/tests/keyboard-ui.ps1` for keyboard and accessible control
checks. Add `-PhaseTen` for playback controls, range selection and translation.
Run `apps/windows/tests/capture-ui.ps1 -Batch` for selected routes,
multiple widths, dark colors, a failed route, retry, cancellation and undo on loopback.

Record manual results separately. Repeat with Narrator and a contrast theme.
Check point selection announcements, outlines at two zoom levels, translation
focus and the unchanged source text. With animations disabled compare the
chosen still with a PNG, play explicitly, pause, resume and export again.
Cancel a batch mid-page, check the loss report and undo each imported page.
Use temporary repositories for conflict choices and history restoration.

## Troubleshooting

- **Skia download fails:** check the network, or set `SKIA_BINARIES_URL` as
  described in the [skia-safe docs](https://github.com/rust-skia/rust-skia#prebuilt-binaries).
- **`swift build` can't find `screens_ffi`:** run `apps/mac/build.sh` rather
  than `swift build` on its own, so the Rust library is built first.
