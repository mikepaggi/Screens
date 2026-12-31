<p align="center">
  <img src="design/app-icon-preview.png" width="128" height="128" alt="Screens app icon">
</p>

<h1 align="center">Screens docs</h1>

- [Using the Mac app](mac-app.md): tools, shortcuts, breakpoints and VoiceOver.
- [What each app supports](platform-support.md): what works on Mac, iPad, Windows and
  Linux, what is missing, and where the code is.
- [Building and testing](building.md): setup on macOS, Linux and Windows.
- [Testing with VoiceOver](voiceover-testing.md): scripts for people who don't use
  a screen reader, and what they can and can't show.
- [Architecture](architecture.md): how the core, renderer, C interface, MCP
  server, CLI and Mac app fit together.
- [C interface and commands](ffi.md): every JSON command, the write guard, undo,
  outside changes and git.
- [File format](../spec/format-v0.md): the specification for every file in a
  project, with [JSON Schemas](../spec/schema/).
- [Several brands in one project](brands.md): an example, how to add a brand, and
  what brands can't change yet.
- [Updating a library that projects share](../examples/shared-library/README.md): a
  walkthrough for maintainers and designers, from the preview to checking each project.
- [Bringing in a design system's tokens](importing-tokens.md): what to do when it
  has no token JSON.
- [Drawing native controls](native-controls.md): how to measure a Mac app and draw
  its controls as the system does.
- [CLI reference](cli.md): every `screens` command.
- [MCP reference](mcp.md): connecting agents and each tool.
- [Decision: canvas areas](decisions/canvas-areas.md): how sections and exploration
  will be stored, what exploration relaxes, and the plan for building them.
- [Decision: agent format](decisions/agent-format.md): why files and replies stay
  JSON, with token counts for the alternatives.
- [Decision: translations](decisions/translations.md): how strings, locales and
  right-to-left preview work, and what is still to build.
- [Decision: design systems without token JSON](decisions/token-sources.md): what
  design systems publish, how well it imports, and the plan.
- [Decision: screen states and behavior](decisions/screen-states.md): how a screen's
  loading, empty and error states, and what its controls do, will be stored. Proposed.
- [Decision: agent skills](decisions/agent-skills.md): why Screens teaches agents through
  its MCP server and ships no skill, with the trial behind it.
- [Decision: Screens on iPad](decisions/ipad.md): what a first iPad app does, how
  changes get back to git, and what the spike showed. [Build it](building.md#ipad).
- [Images for the docs](images/README.md): where the README's pictures come from and how to regenerate them.
- [Design references](design/): screenshots of the Mac app kept next to the code.

To contribute, start with [CONTRIBUTING.md](../CONTRIBUTING.md).
