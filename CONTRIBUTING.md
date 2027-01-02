# Contributing to Screens

Thanks for helping. Screens is a local, canvas-first design tool built around
an open file format, with a Rust core shared by a native Mac app, a CLI and an
MCP server. Everything in this repository is open source under
[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).

By taking part you agree to follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## Where things are

Start with the [architecture overview](docs/architecture.md). The
[agent guide](AGENTS.md) maps tasks to the relevant docs and code. Keep
shared agent instructions there. `CLAUDE.md` imports it.

Other references:

| Doc | What it covers |
| --- | --- |
| [docs/building.md](docs/building.md) | Building and testing on macOS, Linux and Windows |
| [docs/architecture.md](docs/architecture.md) | How the crates and the Mac app fit together |
| [docs/platform-support.md](docs/platform-support.md) | What works on Mac, iPad, Windows and Linux, and what is missing |
| [docs/ffi.md](docs/ffi.md) | The JSON commands behind every editor, undo, outside changes and git |
| [spec/format-v0.md](spec/format-v0.md) | The file format, the source of truth for every file kind |
| [docs/cli.md](docs/cli.md) | Every `screens` command, its flags and exit codes |
| [docs/mcp.md](docs/mcp.md) | The MCP server and each tool's parameters |
| [docs/design/](docs/design/) | Design references for the Mac app |

## Ways to help

- **Report a bug or ask for a feature** with the
  [issue forms](https://github.com/mikepaggi/Screens/issues/new/choose).
  Search the open issues first.
- **Pick up an issue.** Comment on it to say you are taking it, so two people
  don't do the same work. Issues labelled
  [good first issue](https://github.com/mikepaggi/Screens/labels/good%20first%20issue)
  are the best start.
- **Improve the docs.** Fixes to the spec, the references and these guides are
  always welcome.
- **Bigger changes** (a new file kind, a format change, a new crate, a new
  platform shell) start with an issue, so the design can be agreed before the
  code is written.

## Workflow

1. Fork the repository and make a branch from `main`, named for the change,
   such as `fix/contrast-rounding` or `feature/oklch-colors`.
2. Make the change, with tests (see below).
3. Run the same checks CI runs (see [Checks](#checks)).
4. Open a pull request against `main` and fill in the template. Link the issue
   it closes (`Closes #12`).
5. CI must pass, and the maintainer reviews and merges. `main` only changes
   through pull requests.

If the change adds, removes or finishes something in an app, update
[what each app supports](docs/platform-support.md#keeping-this-page-current) in the same
pull request. A feature new to one app gets a row that says how the others stand.

Keep pull requests to one change. Several small ones are easier to review than
one large one.

### Worktrees

When another task is using your checkout, leave its branch and changes in
place. Run these commands from the main checkout, replacing `token-modes`
and the branch name with names for your task.

```sh
git worktree list
git fetch origin main
git worktree add -b feature/token-modes .worktrees/token-modes origin/main
cd .worktrees/token-modes
```

Use one branch and directory per task. Run edits, checks and commits from
the new worktree. If a tool already created an isolated checkout, use it.
Git ignores both `.worktrees/` and Claude Code’s `.claude/worktrees/` at the
repository root. Keep searches and formatting scoped to your own checkout.

When you are finished, check for uncommitted files with `git status` and
make sure your work is saved. From the main checkout, run
`git worktree remove .worktrees/token-modes` for your own clean worktree.

### Commits

- Write the subject in the imperative, under about 72 characters: "Add OKLCH
  colors to tokens", not "Added OKLCH" or "oklch stuff".
- Explain why in the body when it isn't obvious from the diff.
- Pull requests are squash-merged, so the PR title becomes the commit on
  `main`. Give it the same care.

### Issue state

An issue's state should always match what is happening to it. It lives in the
issue's own **Status** field on GitHub. Don't use labels to say that an issue is
in progress or in review. Whenever you update an issue, such as with a comment,
an edit or a linked pull request, set its status in the same step:

| State | Status |
| --- | --- |
| Not started | Backlog, or Todo if it is up next |
| Being worked on | In progress |
| Pull request open, waiting for review or merge | In review |
| Done | Done (closes the issue) |
| Won't be done | Not planned (closes the issue), with a comment saying why |

Assign an issue only when someone picks it up, to the person doing the work,
in the same step as setting it to In progress. That includes work an agent does
for them: the agent assigns the issue to the person it works for. Don't assign
an issue when it is opened or planned, so an assignee always means that someone
has taken it:

```bash
gh issue edit 12 --add-assignee @me
```

If work stops and you don't plan to come back to it, set the issue back to Todo
or Backlog and take yourself off it, so someone else can pick it up.

GitHub has no status for an issue that can't move until something else happens:
add the `blocked` label, with a comment saying what it waits for, and take the
label off when it can move again.

Set the status in the issue's sidebar, or from a terminal. `gh issue edit` has
no option for it, so use the API:

```bash
gh api graphql -f query='{ user(login: "mikepaggi") { planningStatuses(first: 20) { nodes { id name } } } }'
gh api graphql -f issue="$(gh issue view 12 --json id --jq .id)" -f status=STATUS_ID \
  -f query='mutation($issue: ID!, $status: ID!) { updateIssue(input: {id: $issue, statusId: $status}) { issue { status { name } } } }'
```

The first command lists each status with its ID. If you don't have permission to
set the status or the assignee, say so in a comment and the maintainer will.

### Ticking off tasks

After each push to a branch for an issue, update the issue's task list in the
same step. Tick a task only when the pushed work does all of it and it has been
checked. Leave the rest unticked, and untick a task if a later push undoes it.
A ticked task means done on the branch; the issue's status says whether it has
merged. Do the same for the checklist in the pull request.

### Closing an issue

`Closes #12` closes the issue when the pull request merges, but says nothing
about how it went. After the merge, whoever finished the work:

1. Checks that the issue is closed with the status Done, and sets that if not.
2. Checks that the ticked tasks match what was merged. Work that is left goes in
   a new issue.
3. Comments with the pull request, what changed for people who use it, how it
   was tested, and anything that differs from what the issue asked for or is
   left to do.

If the pull request finishes only part of an issue, write `Part of #12` instead,
and comment on what is done and what is left. The issue stays open, with the
status that fits the work that is left.

## Checks

On pull requests and pushes to `main`, CI skips the Rust and Windows builds
when only documentation changes. This covers root Markdown files, READMEs,
the pull request template, and Markdown and screenshots under `docs/`.
Test inputs such as `docs/mcp.md`, `docs/voiceover-testing.md` and
`spec/format-v0.md` still trigger the full suite, as do scripts, design
projects and changes that mix documentation with code.

CI ([.github/workflows/ci.yml](.github/workflows/ci.yml)) runs these on Linux:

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
cargo run -q -p screens-cli -- -C examples/shared-library/orders.screens validate
cargo run -q -p screens-cli -- -C examples/shared-library/orders.screens fmt --check
cargo run -q -p screens-cli -- -C examples/shared-library/shop.screens validate
cargo run -q -p screens-cli -- -C examples/shared-library/shop.screens fmt --check
```

It also starts the MCP server and checks it lists its tools. On Linux it
[updates a library that two projects
share](examples/shared-library/README.md#check-all-of-this-at-once). On Windows
it skips that, formatting, Clippy and the performance budgets.

The Windows app job builds WinUI, runs the shell tests and compares the
extracted unsigned MSI and portable ZIP. For changes to `apps/windows`, also
run the [interactive package checks](docs/building.md#windows-packages) on
a Windows desktop.

CI does not build the Mac or iPad app on pull requests, because GitHub is short of
Mac runners. If you change `apps/mac`, `apps/ipad`,
`crates/screens-ffi` or `crates/screens-render`, run these on a Mac before you
open the pull request:

```sh
cargo test --workspace --features screens-ffi/metal
apps/mac/build.sh
apps/mac/check-shared.sh   # the code the iPad app shares
rustup target add aarch64-apple-ios-sim   # once, for the next line
apps/ipad/test-ui.sh       # builds the iPad app and tests it in a simulator
```

[mac.yml](.github/workflows/mac.yml) runs these every night on `main`, and
`apps/mac/test-ui.sh`, and keeps the reports and screenshots for 14 days. A
maintainer can also run it on a branch: `gh workflow run mac.yml --ref BRANCH`.
If GitHub never finds a Mac for a run,
[mac-retry.yml](.github/workflows/mac-retry.yml) tries again 15 minutes later,
at most twice. It never retries a run that started and then failed.

No Mac? Say so in the pull request, so the maintainer knows to check it.

Clippy warnings fail the build. Fix them rather than adding `#[allow]`,
unless there is a good reason, which then goes in a comment next to it.

## Tests

- **Core behaviour** (format, tokens, layout, validation, breakpoints) gets
  tests in `crates/screens-core/tests/`. Build small projects in a temporary
  folder, or use `examples/starter.screens`.
- **CLI** changes get a test in `crates/screens-cli/tests/cli.rs`, which runs
  the real binary.
- **MCP** changes get a test in `crates/screens-mcp/tests/protocol.rs`.
- **Mac app** changes to the main window, or to the conflict or pull requests
  sheet, get a check in
  `apps/mac/Sources/Screens/UITests/`. Run them with `apps/mac/build.sh`, then
  `apps/mac/test-ui.sh` ([how it works](docs/building.md#testing-the-mac-app)).
  When you change another sheet, add it there. For the rest of the app,
  describe in the pull request what you checked by hand. Include a screenshot
  or a short recording of anything visible.
- **iPad app** changes get a test in `apps/ipad/UITests/`. Run them with
  `apps/ipad/test-ui.sh` ([how it works](docs/building.md#testing-the-ipad-app)).

`test-ui.sh` covers keyboard use, focus, names, roles, reading order, controls
cut off at the edges, and in some parts the announcements the app sends. These still need a person:

- Looking over the screenshots it saves, in light and dark, each plain, with
  Increase Contrast and with Reduce Transparency, and at the largest text size.
- Listening to VoiceOver. The tests read what VoiceOver is given, not whether
  it makes sense when spoken, or whether one message cuts off another. You don't
  need to know VoiceOver: follow [a script](docs/voiceover-testing.md). To have
  its words checked automatically, turn it on and run `apps/mac/test-ui.sh speech`.
  Until the first stable release, [the automated check is enough](docs/voiceover-testing.md#who-checks-for-now).
  Report the steps covered, results and whether a person listened.
- Watching anything that moves with Reduce Motion on.
- Opening, reviewing and merging a real pull request on GitHub.

A bug fix should come with a test that fails without the fix.

## Code style

- **Rust**: `rustfmt` defaults, edition 2024, the toolchain pinned in
  `rust-toolchain.toml`. Public items get a doc comment that says what they
  are for. Return errors with context instead of panicking; `unwrap` is fine in
  tests.
- **Swift**: follow the existing files in `apps/mac`. The app is a thin shell:
  it sends JSON commands to the core and draws what comes back. Logic that
  agents or the CLI could also use belongs in Rust, not Swift.
- **One code path for every editor.** The canvas, the CLI and the MCP server go
  through the same commands in `screens-ffi` and the same validation in
  `screens-core`. Don't add a write that skips validation.
- **Small diffs in project files.** Anything that writes project files writes
  them in canonical form (`screens fmt`). Saving twice must not change bytes.

## Changing the file format

The format is the project's main contract, with people's design files and
with agents, so changes to it need extra care.

- Discuss the change in an issue first.
- Update [spec/format-v0.md](spec/format-v0.md) in the same pull request as
  the code.
- Regenerate the JSON Schemas in `spec/schema/` with `screens schema <kind>`
  and commit them.
- New diagnostics get a stable `code`, listed in the spec's
  [Diagnostics](spec/format-v0.md#diagnostics) section. Never rename or reuse a
  code; agents match on them.
- Keep existing files loading. If a change can't be backward compatible, say
  so in the pull request.
- Update `examples/starter.screens` if it should show the new feature, and keep
  it valid, canonical and free of warnings. Examples use auto layout only (no
  `x`, `y` or `absolute`); a test in `crates/screens-core/tests/project.rs`
  checks this.

## Accessibility

Accessibility is a requirement, both in the designs Screens checks and in
Screens itself.

- **In the format and validator:** new node kinds and fields need to say how
  they appear to assistive technology (role, name, reading order). New checks
  cite the WCAG success criterion or platform guideline they enforce, as the
  existing `a11y-*` codes do.
- **In the Mac app:** every control needs an accessibility label, must work
  from the keyboard, and must work with VoiceOver. Check Reduce Transparency,
  Increase Contrast, Reduce Motion, and light and dark appearance. Don't rely
  on color alone to show state. Text follows the text size in Settings: use
  `Font.ui(.caption1)` and not `.caption`, and see `TextSize.swift` for buttons
  and pop-up menus, which need help. The pull request template has a checklist.
- **In docs:** give images alt text and write link text that makes sense on
  its own.

## Design files

Design references live next to the code they describe, in
[docs/design/](docs/design/). When a pull request changes how the app looks,
add or update a screenshot there and list it in that folder's README with a
one-line description.

Update the app's screen in [`design/screens.screens`](design/screens.screens) in
the same pull request too, so the design and the code stay in step. See
[Keeping it in step with the apps](docs/design/README.md#keeping-it-in-step-with-the-apps).

## Security

Please don't report security problems in public issues. Report them
privately to the maintainer, [mikepaggi on GitHub](https://github.com/mikepaggi),
using the contact details on that profile.

## License

Unless you say otherwise, any contribution you submit for inclusion is
licensed as MIT OR Apache-2.0, as the rest of the project, without any
additional terms or conditions.
