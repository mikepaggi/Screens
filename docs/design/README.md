# Design references

Screenshots kept next to the code as visual references for the apps.

- [Windows Settings](windows-settings.png) shows startup and preview preferences above the shared project controls. Render the `settings` state of `main-window-windows` to compare the light and dark designs.

- `screens-liquid-glass-foundation.png`: the Liquid Glass foundation of the Mac app (macOS 26), with the screens and layers sidebar, canvas, and inspector showing checks and the VoiceOver reading order.
- `screens-visual-diff.png`: a changed screen next to how it looked at the last commit, opened from the Changes popover, with added, removed and changed layers outlined and listed.
- `screens-outside-changes.png`: the home screen just after it was changed outside the app, with a changed, an added and a removed layer outlined, marks in the sidebar, and the note that lists the screens and offers Undo.
- `screens-adaptive-layouts.png`: Show All with a row of chips that wraps at phone width, and is one line in another order from md up, with the inspector's Wrap switch and "Changed here: layer order, layout".
- `screens-token-modes.png`: the home screen previewed in dark mode from the bar over the canvas, with a card that the inspector's Modes section sets to light, so it keeps light colors.
- `screens-large-text.png`: the smallest window at the largest text size, with panel text twice its default size, values below their labels in the inspector, the breakpoints in one menu, and the design at its own size.
- `screens-connect-agent.png`: the Connect an Agent sheet with VS Code's setup for a team: the file it goes in, the JSON with the project's path in the repository, and the Copy JSON button.
- `screens-v0-home-preview.png`: the starter project's home screen as rendered by the v0 CLI renderer.

## Our own project

[`design/screens.screens`](../../design/screens.screens) is where we design Screens in Screens.
Open it in the app, or give it to an agent with `screens mcp -C design/screens.screens`.

- **A section for each view,** such as Main window, with a screen for each platform, such as
  `main-window-mac`, `main-window-ipad` and `main-window-windows`. All Screens shows them side by side. The section's
  notes say what differs on purpose.
- **Screens of one view are linked** with `view` and `platform`, as in
  `"view": "main-window", "platform": "ipados"`, so agents find the other versions.
- **A screen also sets the mode of its platform,** as in `"modes": { "platform": "ipados" }`.
  It changes text sizes, spacing, corners and colors, so
  most components are shared. One that is built differently has its own, such as `layer-row-ipad`.
- **iPad colors** are in `color.ipad`, with a light and a dark value. `tokens/platform/ipados.tokens.json`
  points the shared names at them, so dark works on both platforms.
- **Windows colors** are in `color.windows` the same way, with the sizes and text in
  `tokens/platform/windows.tokens.json`. Dark is measured from captures of the app. Light is from
  WinUI's own values. We can't run the Windows app on a Mac, so draw what is in the window from
  `apps/windows/MainWindow.xaml`, then compare it with a capture from a Windows PC.
- **Try an idea as an exploration of each platform's screen,** in the same section.
- **To compare ideas for one screen,** put them in a section of their own, such as "Idea: platforms
  side by side", with a note on each. Explorations are shown by file name, so number them, as in
  `platforms-1-row`. The note on the one we picked says so.
- **The target size is 24,** the Mac's, as a project has one for all its platforms. On the iPad,
  check for 44 yourself.
- **The views still to draw** are listed in [#496](https://github.com/mikepaggi/Screens/issues/496).

### Keeping it in step with the apps

The design and the code change together:

- **A change to how an app looks** updates that app's screen here in the same pull request, when
  the view is drawn. Draw it from the running app, not from memory. If the same change belongs on
  the other platforms, update them too, or say in the section's notes why they differ.
- **A design that comes first** is an exploration until the code has it. Promote it in the pull
  request that builds it, so the screens always show the apps as they are on `main`.
- **A view that isn't drawn yet** can stay that way. Say so in the pull request, and leave its task
  in #496.

Agents use the [Screens CLI](../cli.md) to edit the design project. From the repository root,
run `screens -C design/screens.screens list` to find the screen IDs. After editing, run
`screens -C design/screens.screens validate` and `screens -C design/screens.screens fmt --check`.
Render each changed screen and compare it with the running app or a current capture. For example,
`screens -C design/screens.screens render main-window-windows -o target/main-window-windows.png`.

[Drawing native controls](../native-controls.md) says how to measure an app and draw it.

## App icon

Windows uses `apps/windows/Screens.ico` for the executable, window and MSI.
When the preview changes, regenerate the icon from `app-icon-preview.png`
with transparent PNG frames at 16, 20, 24, 32, 40, 48, 64, 96, 128 and 256 px.

![The Screens app icon: a white screen with a header block and two rows, a translucent screen behind it, and an orange pointer, on violet.](app-icon-preview.png)

The source is the Icon Composer file `apps/mac/Resources/AppIcon.icon`: three SVG layers in `Assets/` (back screen, front screen, pointer) on a violet background fill, each in its own group so macOS 26 gives them Liquid Glass depth. Open it in Icon Composer (Xcode > Open Developer Tool > Icon Composer) to adjust the glass, dark, clear and tinted appearances. `apps/mac/build.sh` compiles it with `actool` into the app bundle. `app-icon-preview.png` is a flat 512 px render, also shown at the top of the main README and the docs landing page. When the artwork changes, export it again from Icon Composer (File > Export) over the same file.

Accessibility: the white screen is at least 4.8:1 against the violet (rising to 10.9:1 at the bottom), the content rows are cut out of the screen so they keep their shape in clear and tinted appearances, and the shapes are large enough to read as a screen and a pointer at 16 and 32 pt. Check it with Increase Contrast and the tinted and clear appearances after any change.

## Color in the app's own interface

The system accent color appears only on the canvas selection outline, the drop line when dragging to reorder, the active tool, the active breakpoint's title in Show All, the mode being previewed, and the focus rings and default buttons AppKit draws. Layer icons use neutral label colors and the sidebar and inspector tabs use a neutral selected fill, so a purple accent never makes everything look like a component.

Components and their instances use a fixed purple (`Palette.component` in `apps/mac/Sources/Screens/Palette.swift`) in the layers panel, the library, and the canvas selection outline. An instance's slots share it: a dashed square in the layers panel, and long dashes over white on the canvas. Contrast against the sidebar and canvas backgrounds:

| Appearance | Color | Lowest contrast |
| --- | --- | --- |
| Light | `#8A38F5` | 4.0:1 |
| Dark | `#A879FF` | 4.2:1 |
| Light, Increase Contrast | `#6A1FD0` | 5.9:1 |
| Dark, Increase Contrast | `#C4A3FF` | 6.1:1 |

WCAG asks for 3:1 for icons and outlines.

The selection outline, its handles and the drop line sit on the design, not on the app's background. There, both colors are darkened to at least 4.5:1 against white (`onDesign` in `Shared/SelectionOutline.swift`), and the outline has a white edge for dark designs.
