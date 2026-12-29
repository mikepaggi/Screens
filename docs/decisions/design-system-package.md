# Systems — a standalone design system toolkit

Status — accepted for [#343](https://github.com/mikepaggi/Screens/issues/343).
Phase 1 is done. Systems now lives in
[its own repository](https://github.com/mikepaggi/Systems), and Screens pins a
commit of it in `Cargo.toml`. Open Systems issues still have to move.
The end goal is two independently maintained projects with separate
repositories and issue trackers. Start in the Screens workspace so the core
and its first consumer can change in one pull request. Neither project
needs to publish releases for this to work.

## Working name

**Systems** is the working name alongside **Screens**. Use `systems-core`
for the Rust library, `systems-cli` for the CLI package, `systems` for the
executable and `systems mcp` to start the MCP server. These names are
provisional until the final naming review.

## Package boundary and issue ownership

| Project | Owns | Where to track work now |
| --- | --- | --- |
| Systems | The reusable Rust package, standalone CLI and MCP server, token formats, resolution, modes, imports and library edits | [#338](https://github.com/mikepaggi/Screens/issues/338) for core extraction and linked issues for the CLI and MCP under #343 |
| Screens | Consuming the package, project integration, screen authoring, rendering, accessibility and app workflows | [#343](https://github.com/mikepaggi/Screens/issues/343) for the overall split and Screens adoption |

Only the dependency from Screens to Systems Core crosses the project
boundary. The standalone CLI and MCP use the same core directly. Screens
does not need either executable installed.

## What users should be able to do

A maintainer installs one executable, imports tokens into a library in
git, previews changes, edits a dark value through an agent and runs
validation in CI. A product designer attaches that folder in Screens,
sees the same resolved values and validates the designs against them.
Neither person needs to copy tokens or run the other person's app.

Start with tokens and modes. Keep existing Screens commands, MCP names
and Mac workflows working. Use a CLI subcommand for the standalone MCP
server.

## Evidence and constraints

Checked the relevant source against local `origin/main` at `9fba8db`.
A smoke test with the existing local debug binary in temporary folders found that

- A minimal `screens.json` with format `screens/0` and a name, plus an empty
  `tokens/` directory, supported `tokens create color.brand=#14532d`
  and validated with zero errors and warnings. MCP `screens_tokens` returned
  the same color with no screens present.
- A second project with a relative library path read that color even after
  copying just `tokens/` into a fresh library folder. Opening that folder
  directly with `screens tokens list` failed because it lacked `screens.json`.

That distinction gives us the first interoperability test. The new tool can
own a plain library folder while Screens continues to open projects.
No new file format is proposed. Keep [DTCG as the stored token format](token-sources.md).

| Code today | Implication |
| --- | --- |
| [Project loading](../../crates/screens-core/src/project.rs) and [libraries](../../crates/screens-core/src/library.rs) | Separate opening a library from opening a project. Preserve read-only attachment and local overrides. |
| [Tokens](https://github.com/mikepaggi/Systems/blob/main/core/src/tokens.rs), color and colorspace | Systems owns token references, resolution and colors. Screens re-exports them for existing callers. |
| [Modes](../../crates/screens-core/src/modes.rs) and [import](../../crates/screens-core/src/import.rs) | Separate resolver file handling, source parsing and change planning from screen overrides, manifest updates and project paths. |
| [Design system reporting](../../crates/screens-core/src/design_system.rs) | Split token values and references from layer usage. The latter needs screens and components. |
| [CLI](../../crates/screens-cli/src/main.rs) and [session](../../crates/screens-ffi/src/commands.rs) | CLI import calls the importer directly. MCP import uses the session guard for writes. Test overwrite protection, path handling and rollback before sharing code. |
| [MCP](../../crates/screens-mcp/src/lib.rs) and [renderer](../../crates/screens-render/Cargo.toml) | MCP uses the FFI session, which pulls in rendering, Skia and ThorVG. Filtering its tool list alone leaves those build dependencies. |

## Phase 1 — separate packages in the Screens repository

Keep the new packages together under `systems/` as members of the
existing Cargo workspace. Give them their own manifests, tests, fixtures
and documentation. Avoid depending on Screens workspace metadata, example
paths or build scripts. Use a local Cargo path dependency in `screens-core`.
Keep the existing module paths as re-exports where practical.

The [standalone tools](https://github.com/mikepaggi/Systems/blob/main/README.md) share the same operations.
CI builds them outside the workspace, checks dependencies and verifies
that Screens sees an alias change after an MCP edit to the sample library.
Names are provisional. Estimates are
engineering days for one developer including tests, excluding review time.

| Step | Work | Exit test | Days |
| --- | --- | --- | --- |
| 1. Capture current behavior | Turn the smoke test into fixtures. Add aliases, a resolver with two modes, a consumer override and an invalid edit. Record JSON, diagnostics and files before and after. | Existing CLI and MCP agree on resolved values. Document any differences before refactoring. | 1–2 |
| 2. Extract token types | Create `systems-core` with token parsing, references, resolution, colors and type checks. Make `screens-core` depend on it. | Build and test it alone. Existing token and rendering tests still pass through re-exports. | 2–4 |
| 3. Open libraries independently | Extract resolver loading, mode selection and token diagnostics behind a library API. Share discovery rules with the Screens library reader. | With no manifest, both readers resolve the same aliases and modes. Bad references, cycles and invalid modes produce actionable diagnostics. | 3–5 |
| 4. Share safe edits and imports | Extract change planning for create, set, set-mode and import. Share validation and rollback primitives with the session guard. Keep project history, whole-project checks and manifest bookkeeping in Screens. | Check mode writes nothing. Failed edits restore every affected file. Re-import protects hand edits. Existing project edits still run through the session guard. | 4–7 |
| 5. Ship the CLI | Add `systems-cli` with library init, token list/create/set/set-mode/import, modes, validate, JSON and documented exit codes. | Install from the package path in a clean environment, create a library, attach it in Screens and read a changed value after reload. | 2–3 |
| 6. Add MCP | Expose the same operations over stdio using the same library API. Reuse protocol code where independent of FFI. Give the server a distinct identity, tool names and setup example. | Test initialize, list, read, dry-run, edit, error and reload. Reject unlisted screen operations at dispatch. CLI and MCP return equivalent results. | 2–4 |
| 7. Verify independence | Add a CI job that copies only the Systems directory into a temporary folder outside the workspace. Document local installation and include a sample library. | Build, test and install from the isolated copy. Check the dependency tree excludes Screens core, FFI, renderer, Skia and ThorVG. Run the consumer fixture in Screens CI. | 1–2 |

**Phase 1 estimate of 15–27 engineering days.** Re-estimate after step 3.
The largest uncertainty is separating multi-file edits from project validation.
Steps 1–3 give a useful read-only milestone. CLI and MCP can proceed
independently once step 4 has a stable interface.

## Configurable token builds

Track [build configuration in #348](https://github.com/mikepaggi/Screens/issues/348).
The [version 1 configuration](https://github.com/mikepaggi/Systems/blob/main/build.md) selects DTCG inputs
and named CSS or JSON targets. The CLI and MCP share validation, previews
and writes in Systems Core. Resolver files still define how modes combine.
Generated outputs stay under `dist/` in the library. Custom plugins and
compatibility with other tools’ configuration formats remain separate decisions.
The build work is separate from the extraction estimate.

## Read-only component prototype

[#355](https://github.com/mikepaggi/Screens/issues/355) tests a narrow shared
[contract](https://github.com/mikepaggi/Systems/blob/main/components.md). Keep one definition for props,
slots, variants, states, code bindings and node overrides. The generic root
lets Systems read a JSON object and Screens use its existing `Node` through
a type alias. Both consumers check supplied props with the same function.
The additional dependency is `schemars`, already used by Screens, so
the existing document schemas can still be generated.

The full node also depends on layout, color and numeric values, text styles,
spans, paths, playback, modes and accessibility metadata. Keep those types
in Screens for now. The [two-consumer test](../../crates/screens-core/tests/library.rs)
checks inherited and local images and colors, the compact variant, hover
state and matching prop diagnostics. A missing image still leaves a
readable standalone contract. Screens reports `image-missing` at use.

[Inspection](https://github.com/mikepaggi/Systems/blob/main/components.md) keeps the private component tree
and originating fields available to maintainers. The versioned consumer
contract includes only public declarations. [Compatibility checks](https://github.com/mikepaggi/Systems/blob/main/compatibility.md) compare declarations
in memory for previews and test usage records independently. Future
component edits should reuse `Contract::compare` before writing.

Allow 5–8 engineering days
for [#357](https://github.com/mikepaggi/Screens/issues/357) and 2–4 for
[#358](https://github.com/mikepaggi/Screens/issues/358). These estimates
assume local files and whole-document edits. Revisit them after checking
how image props flow through nested variants and states. Before allowing
writes, require validation of the entire node tree. A readable contract
alone cannot establish that a proposed component is safe to save.

## Phase 2 — move Systems to its own repository

Move when the isolated build passes, Screens uses the package for the
agreed scope, and the team is ready to manage two backlogs. A published
crate, binary release or stable 1.0 API is unnecessary.

1. Create the Systems repository and issue tracker. Move the package,
   CLI, MCP, fixtures, documentation, license files and standalone CI
   together. Preserve relevant history and verify a clean checkout builds.
2. In a Screens PR, replace the local path with a Cargo Git dependency
   pinned to the tested commit using `rev`. Update `Cargo.lock`, remove
   the moved workspace members and run the consumer fixture and workspace
   checks from a fresh checkout. Verify CI can fetch the dependency before
   merging. Keep the local packages until the switch passes.
   A Git dependency doesn't include sample files, so Screens keeps its own copy
   of the Card sample in `examples/shared-library/`.
3. Move open core, CLI and MCP issues to the new tracker, linking back to
   #338 and #343. Keep Screens integration issues in Screens. For changes
   affecting both, link two issues with separate acceptance tests. Close
   the original tracking issues once their respective work is verified.
4. For future changes, merge and test the core change first, then update
   the pinned revision in a Screens PR. Revert that bump if integration
   fails. Consider registry publishing when distribution needs justify it.

**Additional estimate of 1–3 engineering days** for the repository move,
assuming straightforward repository access and CI setup. This can happen
later without delaying use of the standalone tools.

## Ownership and compatibility

- The standalone writer owns token files and resolvers in its library.
  Initially, refuse writes to roots with `screens.json` and direct the user to
  existing Screens commands. Never silently initialize over existing files.
  Use a dedicated library folder for teams that want both tools.
- Screens keeps screen creation, capture, rendering, accessibility checks,
  layer usage, promote-to-token, library attachment and project overrides.
  A valid library can still break a consumer's contrast or layout. Run
  `screens validate` in each consuming project before adopting an update.
- Component contracts are read-only in the prototype. Track library
  validation, editing and consumer integration in
  [#354](https://github.com/mikepaggi/Screens/issues/354).
- A dedicated GUI, removing existing Screens commands, migrating embedded
  projects and release automation are outside these estimates.

## Open scope decisions

1. Decide how to share node validation before component writes. Keep
   rendering and project-specific checks in Screens.
2. Check discoverability and naming conflicts before finalizing Systems
   and its public package and command names.
3. Confirm whether existing embedded projects need an export workflow
   before widening write access.
