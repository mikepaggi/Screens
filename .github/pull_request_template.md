## What and why

<!-- What this changes and why. Link the issue: Closes #123 -->

## How it was tested

<!-- Tests added or changed, and anything checked by hand. For visible changes, add a screenshot or recording with a short description. -->

## Checklist

- [ ] `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass
- [ ] Changes to `apps/mac`, `apps/ipad`, `screens-ffi` or `screens-render`: `cargo test --workspace --features screens-ffi/metal`, `apps/mac/build.sh` and `apps/ipad/build.sh` pass on a Mac (CI does not run these on pull requests)
- [ ] Tests cover the change (a bug fix has a test that fails without it)
- [ ] Docs updated if behaviour changed (README, `docs/`, `spec/`)
- [ ] Changes to what an app supports, or how it was tested: `docs/platform-support.md` updated
- [ ] Changes to how an app looks: its screen in `design/screens.screens` updated, or said here that the view isn't drawn yet
- [ ] Format changes: spec and `spec/schema/` updated, new diagnostic codes listed, `examples/starter.screens` still valid and canonical

### Accessibility (Mac app changes)

- [ ] New controls have accessibility labels
- [ ] Followed [a VoiceOver script](https://github.com/mikepaggi/Screens/blob/main/docs/voiceover-testing.md) or ran `apps/mac/test-ui.sh speech` for the affected part. Reported the steps, results and whether a person listened, or explained why no check was needed.
- [ ] Everything works from the keyboard
- [ ] Checked with Reduce Transparency, Increase Contrast and Reduce Motion
- [ ] Checked in light and dark appearance
- [ ] Not applicable
