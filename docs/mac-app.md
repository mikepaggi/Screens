# Using the Mac app

The app needs macOS 26 or newer. To build and open it, see
[Building and testing](building.md#macos). The interface uses Liquid Glass, and
follows Reduce Transparency, Increase Contrast and Reduce Motion.

- Text size: Settings > Appearance makes the text and controls in the sidebar,
  the inspector, a component's uses, popovers, sheets and Settings larger, up to
  twice the size.
  The bars over the canvas, and the names, notes and labels the app draws on it,
  grow up to one and a half times. Designs keep their
  size. In large text the comparison and pull request sheets put some choices
  in one menu, to leave room for the designs. It is a setting of the app because
  macOS shares its own Text Size only with the apps listed in System Settings.
  Menus, alerts and the window's title bar don't follow it.

- Starting a project: without one to open, the window offers New Project and
  Open Project. File > New Project (Shift-Cmd-N) asks for the folder your app is
  in, looks there for web, Apple, Android, React Native and Flutter apps and for
  design tokens, in CSS and in JSON files such as `tokens/colors.json`, and shows what it found with the
  file each came from. It suggests a name, platforms, tokens and first screens,
  all of which you can change. The token files it suggests come first in the list. It says when a token file is the dark theme of another,
  which then becomes the dark mode. If the app's colors look like they are in files
  Screens can't import, such as Xcode color sets, it names them and links to
  [what to do](importing-tokens.md). The project goes to the top of the git repository
  around that folder, or in the folder itself outside one, unless you choose
  another place. Nothing is written until you click Create, and a project
  that is already there is never replaced.
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/app-welcome-dark.webp">
    <img src="images/app-welcome-light.webp" alt="The window without a project: the app’s icon, Welcome to Screens, and the buttons New Project and Open Project.">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/app-new-project-dark.webp">
    <img src="images/app-new-project-light.webp" alt="The New Project sheet for a folder named Shop. It found a Next.js app for the web and an Xcode project for iOS and iPadOS, each with its file and a checkbox. Below are the suggested name, the folder with a Change button, a switch that links to the app’s code, and the platforms. Create is at the bottom.">
  </picture>
- Adding a platform: File > Add Platform gives the open project what another
  platform needs, such as when an iPhone app gets a Mac or Android version. It
  lists the breakpoints to add and a larger smallest touch target, each with a
  checkbox to leave it out, and the screens with controls that would then be too
  small. It never lowers or removes a value you set, and changes no screen. The
  built-in breakpoints a project has without its own are replaced, except those
  a screen uses. One Undo takes it all back.
- Tools: Select (V), Frame (F), Pen (P), Pencil (Shift-P), Text (T) and Comment (C), as icons in the
  tool bar; point at one for its name and shortcut. Components are in Layer >
  Component Tool. Click or drag on the canvas to place a layer, or press Return
  to place it without a pointer.
  New layers start with tokens from the design system.
- Vectors: the Pen and Pencil share a button in the tool bar, which shows the
  last one used; the arrow beside it switches. With the Pen, click for corners
  and drag for curves; click the first point to close the path, or press Return
  to end it. From the keyboard, arrows move the pen and Space places a point.
  Artwork that goes past the artboard stays visible around it, with a thin
  outline where its color would get lost; exports stop at the edge. The Pencil follows a freehand stroke.
  Double-click a path, or press Return, to edit its points: drag points and
  handles (Option moves one handle alone), double-click a point to switch it
  between smooth and corner, or the outline to add one. Tab moves through
  points and handles and arrows nudge them; Layer > Points has the rest. Edit
  Points (Option-Cmd-E) turns a rectangle or an ellipse into a path. Union,
  subtract, intersect and exclude, in the Layer menu, combine a shape with the
  one below it. File > Import SVG and Export as SVG move artwork in and out.
- Comments (C): click to drop a pin or drag over an area to leave a review note;
  areas show with a dashed outline and open comments as yellow pins. Click a
  pin to open its thread, reply, or resolve it. The
  Comments button in the toolbar (Shift-Cmd-C) shows how many are open, lists
  and resolves them, and copies them as a request for an agent.
- Delete removes the selection; Cmd-Z and Shift-Cmd-Z undo and redo.
- Screens and layers scroll separately in the sidebar. The Screens list takes the
  height of its rows, up to half the sidebar, so the layers stay in view. Drag the
  divider between them to give either more room, or Tab to it and press Up or Down
  Arrow; the app remembers it. Double-click the divider, or press Return on it, to
  fit the screens again.
- Drag screens in the sidebar, or right-click one for Move Up / Down / to Top /
  to Bottom, to put them in flow order. The order is saved in `screens.json`;
  files are not renamed.
- Sections group screens in the sidebar, such as the steps of a flow, with notes
  between them. File > New Section (Control-Cmd-N) starts one with the open
  screen. Drag screens, sections and notes to move them, or use the Screen
  menu: Move Up and Move Down (Control-Cmd-Up and Down Arrow), Move to Section,
  Move Out of Section, and items to add, edit and delete notes, to rename and
  remove a section, and to choose its screens per row. The menu acts on the section or note picked in the sidebar, or
  else on the open screen. The same items are in each row's right-click menu and
  VoiceOver actions. Left and Right Arrow close and open a section. Delete removes
  the picked section or note; a removed section's screens stay. An exploration can
  be in a section beside its final screen. All Screens shows them on
  the canvas too, with their notes. Notes can use Markdown for bold, italics, lists,
  links and inline code; VoiceOver reads the words without the symbols. A note's
  menu opens its web and email links.
- All Screens (All, at the top of the sidebar's Screens list, or Control-Cmd-A) shows every screen on one
  canvas, in its base design and grouped by section. Click a screen, or use the arrow keys or Tab,
  to pick it: the layers and inspector are then about it. Double-click it,
  press Return, or pick any screen in the sidebar to open it alone. Picking a layer or a tool opens it too. The back button
  at the start of the toolbar returns to all of them, with that screen still picked. Explorations
  have a dashed outline and say what they explore. To edit a screen,
  open it. Drag a screen into, out of or within a section, or a section by its name or
  the space around its screens; a line shows where it lands, and Escape cancels.
  A note can be dragged to follow another screen of its section.
  Places stay automatic: a drag only changes the order, which the sidebar shows
  too. A section moves once its edge passes the middle of the next one. One with
  no production screen always comes last, as the order is that of the screens. Click a section's name to
  pick it, double-click or press Return to rename it, and Delete to remove it and
  keep its screens. Drag its right edge to change its screens per row, or press Tab
  to reach the edge, Return, then the arrow keys. To VoiceOver the edge is a slider.
  Right-click for the same moves, or an empty place for a new section. Notes stand side by side after the screen
  they follow, and are picked in the same ways. Return or a double click edits the
  picked note, and Delete removes it. Zoomed out, its text
  stays large enough to read. Below about 10% notes are only colored cards, but the
  picked one still shows its text. To add one, right-click a
  screen or an empty part of a section, or use the Screen menu.
- Explorations: File > Explore a Copy (Option-Cmd-N), or right-click a screen, makes
  a copy to try an idea in and leaves the screen alone. Those in no section have
  their own group in the sidebar. They have a label and a dashed outline on the canvas, and
  say which screen is the final one. Raw values are allowed in them, with
  warnings. File > Promote to Production, also in the inspector with nothing
  selected, puts the design in the final screen or adds it as a new one, as one
  undo step. It lists what to fix first, and warns when the final screen was
  changed after the copy was made.
- Turn on Wrap in the inspector to let an auto layout frame's layers flow onto
  new lines when they don't fit, in the base design or from a breakpoint up.
- Right-click (or Control-click) a layer on the canvas or in the layers panel
  for quick actions: cut, copy, paste, duplicate (Cmd-D), delete, group
  (Cmd-G), ungroup (Shift-Cmd-G), add auto layout (Option-Cmd-A), bring
  forward and send backward (Cmd-] and Cmd-[, with Option to the front or
  back), add comment (Shift-Cmd-K) and rename (Cmd-R). The same actions are
  in the Layer menu. Right-click empty canvas to paste or drop a comment
  there. Copied
  layers are JSON on the clipboard, so they paste into an agent chat and an
  agent's JSON pastes back as layers. With VoiceOver, VO-Shift-M opens a
  layer's menu.
- Design system: the sidebar's Library tab starts with the one the project uses,
  by the `name` in its [resolver file](../spec/format-v0.md#collections-and-modes),
  or as "Design system" without one, and the file it comes from. Pick it to see
  its token files and modes.
- Shared design systems: File > Attach Design System, or the button on the design
  system's page, uses the tokens, components, images and fonts in
  [another folder](../spec/format-v0.md#libraries), which Screens never changes.
  Before it does, it shows what the folder has, which tokens the project has its
  own value for, and any new errors. The Library tab then lists the project's own
  components and tokens first, and those from the folder under headings that say
  "(shared)". Replace and Detach are on the same page. If the folder is gone, the
  page and the Checks tab say so, with Locate to choose it again. Each is one undo
  step.
- Tokens: pick one in the Library tab to see its value in each mode, the file and
  token that gives it, the tokens that refer to it, and every layer whose own file
  uses it, with the field. Return or a double-click goes to that layer, component
  or token; a template's uses can be seen but not opened. A value that was
  [worked out](../spec/format-v0.md#where-tokens-are-from), not read from the design
  system, is marked "Inferred" in lists. [Motion
  tokens](../spec/format-v0.md#motion) show their times and easing in words, with a
  still drawing of the easing's curve. Right-click a token to
  copy its reference. A [group's own
  token](../spec/format-v0.md#a-group-with-a-value-of-its-own) goes by the group's
  name. Escape, Back or the Layers tab returns to the screen.
- Components: pick one in the sidebar's Library tab to see it and its variants
  in place of the screen, with a list of every screen, component and template
  that uses it. Pick a use to see it outlined where it is; Return, a double-click
  or Open goes to its screen with the layer selected, at a breakpoint that
  shows it. A template's uses can be seen but not opened. Escape, Back or the Layers tab
  returns to the screen you were on. Its [states](../spec/format-v0.md#component-states), such as
  Hover and Focus, are shown beside the variants. Pick one under States in the inspector to
  change how the component looks in it: the picture then shows it beside the normal look of
  each variant. Choose every variant or one, then a layer, and its colors, outline, sizes
  and opacity; Reset takes one change back. Together With gives two states a look of their
  own, such as invalid and focus, and New State adds one that isn't suggested. A shared
  library's components can only be looked at. To show some on an instance, turn them on
  under States in the inspector; in a state of the screen, that only changes that state.
  VoiceOver says how many places use the
  component, and reads each use with its screen. Pictures follow the modes and
  language in view.
- Slots: a component can have [slots](../spec/format-v0.md#slots), places for
  layers of your own. Each one an instance has is a row under it in the layers
  panel, marked when it is empty or shows the component's default content, and
  is outlined on the canvas with its name while the instance is selected. Drag
  layers in, out and around as with a frame, or select a slot and paste, or pick
  a tool and press Return. Move Into Frame Above (Option-Cmd-Right Arrow) puts a
  layer in the last slot of the instance above it, and again in the slot before;
  Move Out of Frame (Option-Cmd-Left Arrow) takes it out. The inspector says what
  a slot is meant for. VoiceOver finds empty slots in the layers panel, and on
  the canvas after the design's own layers while the instance is selected.
- Breakpoints: the bar floating over the top of the canvas switches between a screen's base
  design and the breakpoints from the design system's tokens, and adds or
  removes them. Edits at a breakpoint apply from that width up; Delete there
  hides the layer instead, and reordering layers there (by dragging, or Cmd-]
  and Cmd-[) leaves narrower layouts as they were. Control-Cmd-[ and ] step narrower and wider.
  Show All (Option-Cmd-B) lays the base design and every breakpoint side by
  side; click a frame to edit it. For a view on several platforms, the
  breakpoints are a menu.
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/app-breakpoints-dark.webp">
    <img src="images/app-breakpoints-light.webp" alt="Show All on the Home screen: the base design at 390 points, md from 768 and lg from 1024 side by side. The two buttons are stacked in the base design and sit in a row in the wider ones.">
  </picture>
- Platforms: screens that are [one view on several platforms](../spec/format-v0.md#one-view-on-several-platforms)
  share a page. The bar over the canvas has a button for each platform and All, or a
  menu where those don't fit. A button makes that platform's screen the one on the
  canvas, with its layers and inspector, in the same state. All (Control-Cmd-P) lays every
  platform side by side at one zoom, in its base design, to compare them; click one to edit it.
  The last button, or View > Show Platform Strip, shows every platform small in a strip
  under the canvas, with the one being edited outlined and its name in bold; click
  another to edit that. The app remembers whether the strip shows. View > Next and
  Previous Platform (Option-Control-Cmd-] and [) go between them. An edit stays on the platform
  it was made on; only shared components and tokens change them all.
  In the sidebar, a view's platforms in the same section share one row, with the words
  their names start with. It opens the platform last worked on, which the app remembers for
  each project, or else the first. Moving the row, or using a menu to move one of
  its screens, moves them together, in one undo step; dragging a screen on All
  Screens moves only that one. Turn off View > Combine Platforms in Sidebar for a
  row for each. An exploration is not on the page of the view it is for yet.
- States: the State menu beside the breakpoints, also in View > State, switches the
  canvas between a screen's normal design and its [states](../spec/format-v0.md#screen-states),
  such as loading, empty and error. It lists the usual ones that a screen has no
  design for yet. A change made while a state is shown belongs to that state, at every
  width; Delete hides the layer there instead. New State names one and says when it
  happens. Rename, Mark as Not Needed (with the reason) and Remove act on the one shown.
  Shift-Control-Cmd-[ and ] step through the designed ones. The inspector has when the
  state happens, what VoiceOver announces, where focus moves, and what the state hides
  or changes.
- Behavior, in the inspector, says in words what a layer does when it is used, which
  screen it opens and which state it shows, with a button to go there, and what input it
  takes. With nothing selected, it has notes on the whole screen.
- Images: File under Image in the inspector shows an image's path, and picks a
  token instead when the project has [image tokens](../spec/format-v0.md#images),
  so a logo can follow the brand or color mode in view. Label on the
  Accessibility tab shows the token's name for it until you type another.
- Images that move: [Lottie animations and GIFs](../spec/format-v0.md#images-that-move)
  play on the canvas, at their own frame rate. Pause Motion, beside the zoom buttons and in the View menu
  (Option-Cmd-P), stops them where they are, and Play Motion goes on. With Reduce Motion
  on, each shows its still frame until you choose Play Motion. Playback in the inspector
  has the animation's length, whether it loops, and which frame is the still one.
- Text: under Type in the inspector, Font, Weight and Italic change one part of a
  text layer's typography token and leave the rest. Font lists the project's
  font tokens, then the fonts in its `assets/` folder, then the ones on this
  Mac, and Weight what that font comes in. A note says when a font is missing
  or has no italic. From style goes back to the token; at a breakpoint, Same as
  narrower layout takes away what was chosen there.
- Links and styles in a text: select words while typing on the canvas, then press
  Cmd-K for a link, Cmd-B for bold, Cmd-I for italic or Cmd-U for an underline,
  or right-click them. Style Some of the Text, under Links and styles in the
  inspector, does the same for words you type. Each one is listed there with its
  own style, weight, italic, underline and color, and Remove leaves the words as
  the rest of the text. In a translated text the words are marked in the language
  shown. The text itself has [marks](../spec/format-v0.md#links-and-styles-in-a-text)
  such as `<terms>` around the words while you edit it. VoiceOver reads each link
  after its text, as a link of its own.
- Token modes, such as light and dark or comfortable and compact: View on the
  Design tab, with nothing selected, picks the ones every screen of the project
  is shown in, or System to follow your Mac's light or dark appearance. The app
  keeps that choice; no file has it, as people using the product choose their
  own. Modes in the inspector sets the one a frame or instance always uses, and
  saves it. Problems that only show up in one
  mode are listed with its name.
- Languages: Language, under View on the Design tab with nothing selected and in
  the View menu, shows every screen in one of the project's
  [languages](../spec/format-v0.md#strings-stringslanguagearb). Text sizes and
  auto layout follow, the window's title says which language it is, and exported
  pictures have it in their name. Like token modes, the app keeps the choice and
  no file has it. Text with no translation stays in the source language, and the
  Accessibility tab and VoiceOver say so. Test Language needs no translations:
  it is your own text, longer and with accents, to show what translation would
  break. Arabic, Hebrew and other right-to-left languages mirror the screen, and
  Right-to-Left Test does that with your own text. Dragging layers and spacing
  follows: in a mirrored frame, `left` padding is on the right.
  Mirror drawing on the Design tab turns an icon, such as a back arrow, around
  in those languages; drawings without it stay as they are.
- Text boxes: Show Text Boxes (Shift-Cmd-T) in the View menu, or Text boxes on
  the Design tab with nothing selected, outlines every text's box in the layout
  being edited. [Text that does not
  fit](../spec/format-v0.md#text-that-does-not-fit) has a thicker outline and a
  warning sign, and follows the language and modes in view as you type. The
  Checks tab lists what doesn't fit in the language shown, and VoiceOver reads it
  with the layer, whether the boxes are shown or not.
- Strings: text that is a string is edited like any other, on the canvas or in
  the inspector, and changes the words in the language shown, everywhere the
  string is used. The inspector says when it has no translation, when the source
  text changed since it was translated (Translation Is Still Right keeps it), and
  when it is used in several places. Emptying a translation removes it. The
  speech bubble beside a text shows the string's id, or Use Plain Text Here; on
  plain text it makes a string of it.
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/app-inspector-dark.webp">
    <img src="images/app-inspector-light.webp" alt="The What’s new card selected on the canvas, with handles for its padding and gap. The inspector’s Design tab shows its size, a fill and corner radius set to design tokens, its modes, and its auto layout.">
  </picture>
- Token pickers: a field's button lists the design tokens meant for it, and
  raw values where the project allows them. Choosing a token changes the design;
  pointing at one or scrolling past it doesn't. A raw value shows on the canvas
  while you type it, and the picker says when it can't be saved.
- Click to select, drag to move, scroll or hold Space and drag to pan, pinch or
  Cmd-scroll to zoom.
  Dropping a layer over an auto layout frame puts it into the frame's flow, where
  the line shows; hold Control while dragging to place it freely instead. A
  selected path drags from anywhere in its box.
- Broken outlines on the canvas show the frames the selected layer is inside,
  and lines in the layers panel show how deep each layer is, thicker for those
  frames.
- Keyboard: Tab / Shift-Tab move through layers in reading order, and past the
  last or first one to the next control; Control-Tab leaves the canvas from any
  layer. A ring shows when Tab has reached the canvas. Arrows
  nudge by 1pt (Shift: 10pt), Escape deselects, Cmd-0 fits the screen,
  Option-Cmd-I shows or hides the inspector, and Option-Cmd-C opens its
  Checks tab, whose label shows how many errors and warnings there are.
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/app-checks-dark.webp">
    <img src="images/app-checks-light.webp" alt="The Checks tab with 5 problems on the Home screen: a warning for a token not meant for text, and errors for a fill that is not a token and for three texts with too little contrast, two of them only in dark mode.">
  </picture>
- VoiceOver reads the canvas layers in the screen's reading order with their
  roles and names, then how deep each is and the frame it is in. Increase
  Contrast thickens the selection outline and the lines that show nesting. The
  selection outline has a white edge and is darker than a light accent color, so it
  shows on light and dark designs, whatever the app's own appearance.
- Connecting an agent: File > Connect an Agent shows how to connect one, such as
  Claude Code, Codex or VS Code, to the open project: the command to run, or the
  JSON and the file it goes in, with the project's own path, and a link to what to
  expect. Copy Command or Copy JSON puts it on the clipboard. Where an agent has
  one, Setup for a team to commit shows that instead. It changes nothing itself.
  It is the same text as [`screens mcp setup`](cli.md#mcp).
- Importing an app's screens: File > Import Screens from App lists the screens
  found in the code the project is linked to, and which the project has already.
  Choose some, then capture them from the running app, if it is a web app, or have
  an agent draw them. Either way they go in a section named Imported. New Project
  can open this once the project is made.
  - **From the running app.** Start the app yourself and give its address. It opens
    in the sheet, as wide as the project's screens, where you can sign in; Screens
    forgets the sign-in when the sheet closes. Capture This Page adds the page that
    is open, and Capture Chosen opens and adds each one that was chosen. Each waits,
    for up to 10 seconds, until what the page asked for has come. If the app goes to
    another page meanwhile, such as to sign in, nothing is added and the list says so.
    Signing in through another site works in the same page. One that opens a window
    of its own opens in the page too; if it ends on an empty page, choose Open to
    go back to the app. Passkeys don't work here. A page such
    as `/orders/[id]` has to be opened by hand. Beside the page is a list of what was
    left out of each screen, values that fit several tokens, and accessibility
    problems the app has. Each screen is one undo step, and none is ever replaced.
    With At every breakpoint, each page is also shown as wide as the project's other
    breakpoints, and becomes one screen that has them. A width that is too different
    gets a screen of its own, which the list names. With In dark appearance, tokens
    that have no dark value get the page's. Both are on at first, and the page is
    seen changing size and color while it is captured.
    What a page shows goes in the project's files, with any real names and numbers,
    so use made-up data where you can. In the page, Option-Tab also stops at links,
    as in Safari. See [what comes across](cli.md#capture-script).
  - **With an agent.** Copy for Agent copies a request to paste to an agent that is
    connected to the project. The agent reads the code and draws them. Each screen
    uses some of its plan or credits. See
    [what to expect](mcp.md#importing-an-apps-screens).
- Edits from agents, the CLI or git show up within half a second. The layers
  they changed, added or removed are outlined for a few seconds, and a note
  lists the screens that changed, with Undo for all of it. Ignore or dismiss
  the note to keep the changes. View > Show Outside Changes (Option-Cmd-O)
  brings it back and moves the keyboard to it.
- Every project has a git history. Inside a repository, such as next to an app's
  code, the project uses that one. Anywhere else, Screens starts a local history
  for the project alone when it opens. You or an agent still make the commits.
  The Changes popover (Option-Cmd-G) says which one is in use, and why when there
  is none, such as when git isn't installed. Until the project's first commit,
  Discard All is off, as it would delete the whole project.
- You can work while git is slow, such as when a synced folder's files have to be
  downloaded first. The Changes button says "Checking…" until its state is up
  to date. Comparisons say so while they load. A commit, a discard, a branch
  switch and the merge of a pull also run in the background. The Changes button
  names the one that is running, and until it is done you can look around, but
  not edit, so no edit is lost or ends up in the wrong commit.
- The same goes for the project's own files. A note says which project is being
  opened, with Cancel, and the last one stays usable meanwhile. When a file was
  changed outside the app and is slow to read, you can edit everything else;
  that file, Undo and Redo wait until it has been read.
- When a project with a local history is moved into a repository, a sheet asks
  once whether to use that one. Your files stay as they are, and the local
  history moves to a backup that the Changes popover can show in Finder or put
  back. Not Now or Escape changes nothing, and Change… in the popover asks again.
- An alert says once when a service such as iCloud Drive or Dropbox syncs a
  project with a local history, as that can damage the history. The Changes
  popover keeps saying it. Move the project, or add a remote and push to it.
