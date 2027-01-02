# Drawing native controls

How to make a screen of a Mac app look like the app, with the system's own
controls. Screens draws shapes, text and paths. It never runs SwiftUI or AppKit, so
a switch or a pop-up button is a component someone drew. Measure the real one first:
an agent that only reads the code gets the wording right and the controls wrong.

[`native-look.swift`](../apps/mac/tools/native-look.swift) does the measuring. It
needs Xcode's command line tools, and works for any Mac app that is running.

[`design/screens.screens`](../design/screens.screens) has the main window of Screens drawn
this way, for the Mac, the iPad and Windows. The sidebar, toolbar, canvas and inspector are frames in one auto layout, so when
one changes size the others make room. Its symbols are simple ones drawn for it, not
SF Symbols, so you can copy them. The accessibility warnings left in it are how macOS and the
app look, such as gray section titles, and lists that scroll in the app but not in a drawing.

## 1. Capture the app

Open the window as it should be drawn, in light and in dark. Take a picture of it
without its shadow: press Shift-Command-4, then Space, and Option-click the window. For our own
app, [`docs/images/capture.sh`](images/README.md) starts a clean copy at a fixed size.

## 2. Measure it

List every control, with its role, name and frame in points from the window's corner. The
terminal needs permission under System Settings > Privacy & Security > Accessibility.

```sh
swift apps/mac/tools/native-look.swift tree "$(pgrep -n Screens)"
```

Then what the system gives on this version of macOS: its colors in light and dark,
text styles, and the size each control takes.

```sh
swift apps/mac/tools/native-look.swift system
```

A glass sidebar or a grouped form isn't drawn in any color the system names. Take those
from the captures, at points from the window's corner:

```sh
swift apps/mac/tools/native-look.swift pick window.png 8,700 1100,133
```

Check it with a color you know first. Our canvas is `#e8e8ea` in light appearance and
`#1e1e20` in dark, and `pick` gives exactly those.

## 3. Bring over the symbols

macOS gives SF Symbols only as pixels, so `symbol` draws one large and traces it. Give it the name
in the code, the text size and the weight:

```sh
swift apps/mac/tools/native-look.swift symbol icons plus@17 chevron.up.chevron.down@9@semibold
screens svg import main-window icons/plus-17.svg --ink "{color.text.primary}"
```

Apple's [license](https://developer.apple.com/sf-symbols/) limits what SF Symbols can be used for.
Read it before you publish a project that has them.

## 4. Draw it

- **Layout:** the places you measured are for checking, not for copying. Start with one frame with
  `layout` that fills the window, and make the sidebar, toolbar, content and inspector frames in
  it. Inside those, each `HStack`, `VStack` or form in the code is a frame with `layout` too. Take
  gaps, padding and fixed widths from the measurements, and let the rest `fill`. Keep `x` and `y`
  for what lies on top of something else. `screens validate` gives `fixed-layout` for the rest.
  Bars that float over the edges of the content are better as rows of its layout, as in our
  project: a layer over it needs a fixed size, and is cut off when there is less room.
- **Font:** use the family `system-ui`. On a Mac it is San Francisco, on Windows Segoe UI Variable,
  and neither needs installing. On other systems it is another font, with no warning, so export
  pictures on the platform whose app you are drawing.
- **Colors:** make each one a token with a value for light and one for dark, as
  [modes](../spec/format-v0.md#collections-and-modes).
- **Controls:** make each one a component, with a `selected` state for one that can be on.
  The next section has the sizes.
- **Lists and forms:** give the rows the heights from `tree`. The system doesn't always center them.

### An iPad app

`native-look.swift` can't list a simulator's controls, as `tree` reads Mac apps. Take the frames
from Xcode's Accessibility Inspector, and the picture from the simulator. `pick` and
`compare` work on it as they do on a Mac window:

```sh
xcrun simctl io booted screenshot window.png
```

The sidebar's color comes from what is behind the glass, so it differs a little between captures.

## 5. Compare

Render at twice the size, as a Retina display does, and compare it with the capture:

```sh
screens render main-window --scale 2 -o drawn.png
swift apps/mac/tools/native-look.swift compare window.png drawn.png different.png
```

What differs is red. Thin red edges on text are fine. A solid shape, or two copies of a word side
by side, is something to fix.

## What the controls look like

Measured on macOS 27.3 in our main window. Measure again for another version: sizes changed
in macOS 26.

| Control | Drawn as |
| --- | --- |
| Switch | 54 × 24 capsule. White knob, 32 × 20 capsule, 2 from the edge |
| Pop-up button in a form | No border. The value, 13 of space, then a 20 circle with `chevron.up.chevron.down` at 9 semibold |
| Segmented control | 24 high, corners of 6. The line between two segments shows only when neither is selected |
| Color well | 48 × 24 capsule, with the color in a 40 × 16 capsule |
| Form section | Corners of 11, rows 36 to 41 high, half-point lines inset 10 |
| Sidebar row | 32 high, inset 10, corners of 8. Symbols at 17 |
| Toolbar button | 36 high glass capsule, shared by the buttons in a group. Symbols at 17 |
| Text | Body 13 / 16. Section titles 11 / 14 semibold, footers 11 / 14, both `secondaryLabelColor` |

## What can't be drawn yet

- **Shadows, blur and the shine of glass.** The format has none of them. Use the color the glass has in
  the capture and a half-point line around it.
- **Exact letter spacing.** Text in San Francisco comes out about 1% wider than in the app.
- **The two tones of a symbol,** such as the gray inside `iphone` in a sidebar. A traced symbol is one color.

The checks also report what the system itself does. `secondaryLabelColor` on a sidebar is 3.8:1, under
the 4.5:1 of WCAG AA. Keep the app's color, and leave the warning.
