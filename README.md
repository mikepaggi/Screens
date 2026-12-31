<p align="center">
  <img src="docs/design/app-icon-preview.png" width="160" height="160" alt="Screens app icon">
</p>

<h1 align="center">Screens</h1>

<p align="center">A local, canvas-first design tool for people and agents, with an open, git-friendly file format.</p>

<p align="center">
  <a href="https://github.com/mikepaggi/Screens/actions/workflows/ci.yml?query=branch%3Amain"><img src="https://github.com/mikepaggi/Screens/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI build status"></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/dynamic/toml?url=https%3A%2F%2Fraw.githubusercontent.com%2Fmikepaggi%2FScreens%2Fmain%2FCargo.toml&amp;query=%24.workspace.package.version&amp;prefix=v&amp;label=version&amp;color=blue" alt="Current version"></a>
  <a href="docs/building.md"><img src="https://img.shields.io/badge/macOS-26%2B-blue" alt="Mac app needs macOS 26 or newer"></a>
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/app-dark.webp">
  <img src="docs/images/app-light.webp" alt="The Screens app with the starter project open: screens and layers on the left, a Welcome back sign-in screen on the canvas, and design settings on the right.">
</picture>

Screens is for designers and developers who want designs to live next to the
code. You draw on a Mac canvas, agents work through a command line tool or an
MCP server, and both follow the same design system and accessibility rules.

- **Local.** A project is a folder on your computer. There is no account and no server.
- **Made for git.** Screens, components and tokens are plain JSON files, so you
  can review, branch and merge a design like code.
- **Open to agents.** An agent can read a screen, edit it and render it to check
  its work. Its changes show up on your canvas within half a second.
- **Consistent by default.** Edits that would add design system or
  accessibility errors are turned down, with the reasons.

Screens is early: the file format is at v0.2 and can still change.

## Get started

There is no app to download yet, so you build it from source. You need a Mac
with macOS 26 or newer, Xcode 26 or newer, and [Rust](https://rustup.rs).

1. Get the code, then build and open the app with the starter project:

   ```sh
   git clone https://github.com/mikepaggi/Screens.git
   cd Screens
   apps/mac/build.sh run
   ```

   The first build takes a while, as it downloads the drawing library.
2. Make an edit: click a layer on the canvas, then drag it or change it in the
   inspector. Cmd-Z undoes it.
3. Start a project of your own with File > New Project. Choose the folder your
   app is in, and Screens suggests a project from the platforms and design tokens
   it finds there. Or use the command line tool:

   ```sh
   cargo install --path crates/screens-cli
   screens init ~/my-app.screens --name "My app"  # the starter project
   screens init --from ~/code/my-app              # one suggested for an app
   ```

[Using the Mac app](docs/mac-app.md) covers the tools, keyboard shortcuts and
VoiceOver. The command line tool also builds on Linux: see
[Building and testing](docs/building.md).

## Connect an agent

With the `screens` command installed as above, connect Claude Code or Codex to a
project:

```sh
claude mcp add screens -- screens mcp -C ~/my-app.screens  # Claude Code
codex mcp add screens -- screens mcp -C ~/my-app.screens   # Codex
```

Then ask for a change, such as "add a sign out button to the home screen". The
[MCP reference](docs/mcp.md) has the setup for other clients and the full tool list,
and `screens mcp setup` prints one with your project's path filled in.

Edits made through MCP are outlined on your canvas, with a note to undo them:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/app-agent-dark.webp">
  <img src="docs/images/app-agent-light.webp" alt="The app just after an edit through MCP: the intro text and the card on the Home screen are outlined and marked as changed, on the canvas and in the layers list, and a note says 2 layers changed on Home, with an Undo button.">
</picture>

## What it does

- **Design tokens:** colors, spacing, type and more come from token files in the
  [DTCG](https://www.designtokens.org) format. You can import them from Figma
  variables or CSS, and switch modes such as light and dark, or
  [brand](docs/brands.md). Maintain a shared token library independently
  with the [Systems CLI and MCP server](https://github.com/mikepaggi/Systems).
- **Components:** reusable pieces with typed props, which can point to the
  matching component in your code.
- **Breakpoints:** one screen adapts from narrow to wide. Changes at a
  breakpoint apply from that width up.
- **Accessibility checks:** low contrast, missing image labels and unnamed
  buttons are reported as you work, and you can see what a screen reader would
  announce, in order.
- **Vectors:** a pen, a pencil and shape operations, with SVG import and export.
- **Comments:** leave notes on the canvas, and copy them as a request for an agent.

The starter project's home screen, exported with `screens export --a11y`:

| Phone | Desktop | Accessibility review |
| --- | --- | --- |
| <img src="docs/images/home.png" width="200" alt="Home at phone width: a logo, the heading Welcome back, a card about shared libraries, and Sign in above Create account at the bottom."> | <img src="docs/images/home-lg.png" width="400" alt="The same screen at the lg breakpoint: the content is a centered column, with Sign in and Create account side by side."> | <img src="docs/images/home-a11y.png" width="200" alt="Home at phone width with seven elements outlined and numbered in the order a screen reader announces them, from the heading to Create account."> |

Changes read clearly in git. Here someone shortened the home screen's intro and
gave its card more padding (indentation trimmed):

```diff
@@ -79,3 +79,3 @@
 "width": "fill",
-"text": "Sign in to pick up where you left off.",
+"text": "Sign in to keep designing.",
 "style": {
@@ -95,3 +95,3 @@
   "gap": "{space.sm}",
-  "padding": "{space.md}"
+  "padding": "{space.lg}"
 },
```

## Questions

### How is it different from Figma or Penpot?

Figma and Penpot are built around a shared service that people work in together.
Screens works on files in your own git repository, so sharing and history come
from git. A project outside any repository gets a local history of its own. It does not have live multiplayer editing.

### Can I use it without an agent?

Yes. The Mac app and the command line tool work on their own.

### Does it run on Windows or Linux?

The Mac app is the most complete app so far. The [Windows app](docs/building.md#windows)
can create and edit screens, use design systems, comment and work with git, but
can't draw paths or edit translations yet. The command line tool and MCP server
are tested on Linux and Windows. [What each app supports](docs/platform-support.md)
lists the details, for iPad too.

## Contributing

Contributions are welcome. Start with [CONTRIBUTING.md](CONTRIBUTING.md), then
[Building and testing](docs/building.md), the
[architecture overview](docs/architecture.md) and the [docs index](docs/README.md).
Everyone taking part follows the [Code of Conduct](CODE_OF_CONDUCT.md).

## License

Licensed under either of [Apache License 2.0](LICENSE-APACHE) or
[MIT](LICENSE-MIT), at your option.
