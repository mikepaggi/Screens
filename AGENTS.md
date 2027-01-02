# Screens

Canvas-first design tool over JSON files in git. One Rust core; the Mac app, CLI and MCP server are thin front ends.

This file is only a router. Load the one row that matches the task, and nothing up front. Don't add detail here: put it in the linked doc and, if needed, add a row.

| Task | Read | Code |
| --- | --- | --- |
| Which crate or file owns something | `docs/architecture.md` | |
| What works on Mac, iPad, Windows or Linux, and what is missing (update when it changes) | `docs/platform-support.md`, matching section only | |
| Add a field, node type, edit or check | `docs/architecture.md` § Adding something | `crates/screens-core/src/` |
| File format | `spec/format-v0.md`, matching section only; `CONTRIBUTING.md` § Changing the file format | `crates/screens-core/src/model.rs`, `spec/schema/` |
| JSON commands, undo, outside changes, git | `docs/ffi.md`, matching section only | `crates/screens-ffi/src/` |
| Screens MCP tools | `docs/mcp.md` § Adding a tool | `crates/screens-mcp/src/lib.rs` |
| Component contracts and instance props | https://github.com/mikepaggi/Systems/blob/main/components.md, `spec/format-v0.md` § Components | `crates/screens-core/src/resolve.rs` |
| Standalone Systems library, CLI and MCP | https://github.com/mikepaggi/Systems, a separate repository. Change it there, then update its `rev` | `Cargo.toml` |
| Screens projects that share a Systems library | `examples/shared-library/README.md` | `examples/shared-library/check.test.mjs`, `crates/screens-core/tests/library.rs` |
| Screens CLI | `docs/cli.md`, that command's section | `crates/screens-cli/src/main.rs` |
| Brands, the multi-brand example | `docs/brands.md` | `examples/multi-brand.screens` |
| Screens captured from a running web app | `docs/cli.md` § `capture script`, § `capture import` | `crates/screens-core/src/capture/`, `apps/mac/Sources/Screens/CapturePages.swift` |
| Drawing a native app's controls in a project | `docs/native-controls.md` | `apps/mac/tools/native-look.swift` |
| Designing our own screens, all platforms together | `docs/design/README.md` § Our own project | `design/screens.screens` |
| Rendering, export | `docs/architecture.md` § screens-render | `crates/screens-render/src/` |
| Mac app | `docs/architecture.md` § The Mac app; `CONTRIBUTING.md` § Accessibility | `apps/mac/Sources/Screens/` |
| iPad app | `docs/architecture.md` § The iPad app; `docs/building.md` § iPad | `apps/ipad/Sources/`, `apps/mac/Sources/Screens/Shared/` |
| What the Mac app does for users (update when it changes) | `docs/mac-app.md`, matching bullet only | |
| App colors, icon, screenshots | `docs/design/README.md` | `apps/mac/Sources/Screens/Palette.swift` |
| Build or platform setup | `docs/building.md` | `apps/mac/build.sh` |
| Tests: where they go | `CONTRIBUTING.md` § Tests | |
| Mac app keyboard and accessibility tests | `docs/building.md` § Testing the Mac app | `apps/mac/Sources/Screens/UITests/`, `apps/mac/test-ui.sh` |
| iPad app tests | `docs/building.md` § Testing the iPad app | `apps/ipad/UITests/`, `apps/ipad/test-ui.sh` |
| VoiceOver checks and changes to spoken text | `docs/voiceover-testing.md` § Who checks for now, § Checking the words by machine, that part's script | `apps/mac/test-ui.sh listen`, `apps/mac/test-ui.sh speech` |
| Parallel work or a busy checkout | `CONTRIBUTING.md` § Worktrees | |
| Commit, pull request, merge or issue | `CONTRIBUTING.md` § Workflow, § Checks; `.github/pull_request_template.md` | |

## Reading cheaply

- One section of a doc: `grep -n '^#' FILE`, then read only that line range.
- Many source files run 500 to 2,000 lines: grep for the symbol, then read around it.
- Skip `target/`, `apps/mac/.build/`, nested `.worktrees/` and `.claude/worktrees/` directories (other checkouts), `Cargo.lock`, and `docs/design/*.png` unless the task is about them.
- While iterating, test one crate (`cargo test -q -p screens-core NAME`). Run the full checks once, at the end.

## Always true

- Logic an agent or the CLI could use goes in Rust, not Swift.
- Project file edits go through `Session::guarded`; never add a write that skips validation.
- Behavior changes update the matching doc in the same change.
- When changing how an app looks, use the Screens CLI to update the affected screens in `design/screens.screens` in the same pull request. Promote a design only when the code implements it (`docs/design/README.md` § Keeping it in step with the apps).
- A change to what an app supports, or how far that was tested, updates `docs/platform-support.md` in the same pull request (§ Keeping this page current).
- Whenever you touch a GitHub issue, set its Status field to match: In progress when work starts, In review when its pull request opens, and so on. Never use labels for either. When you start work on an issue, also assign it to the user (`gh issue edit N --add-assignee @me`); never assign one that nobody has picked up (`CONTRIBUTING.md` § Issue state).
- After every push to an issue's branch, tick the tasks in the issue and the pull request that are now done and checked, and leave the rest (`CONTRIBUTING.md` § Ticking off tasks).
- Work on an issue isn't done when its pull request merges: close the issue out, with a comment (`CONTRIBUTING.md` § Closing an issue).
