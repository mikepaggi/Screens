#!/bin/sh
# Tests the Mac app's keyboard use and accessibility, and takes screenshots to
# look over. Prints pass or fail for each check; exits 1 when one fails.
#   ./build.sh && ./test-ui.sh
#   ./test-ui.sh conflicts    one part: main, languages, explorations, sections, conflicts, pulls, component, images, repository, setup or slow
#   ./test-ui.sh listen sections    no tests: opens a practice project to try by hand with
#                             VoiceOver (docs/voiceover-testing.md): sections, languages, conflicts or pulls
# Takes about two minutes. The app comes to the front and needs the keyboard, so
# leave the Mac alone meanwhile.
#
# Everything happens in .build/ui-tests: a copy of the app with preferences of
# its own, scratch projects with a local remote, and stand-ins for `gh` and `git`.
set -eu
cd "$(dirname "$0")"
listen=
if [ "${1:-}" = listen ]; then
    case "${2:-}" in
    sections | languages | pulls) listen=$2 ;;
    conflicts) listen=conflict ;;
    *) echo "usage: test-ui.sh listen sections|languages|conflicts|pulls" >&2; exit 2 ;;
    esac
    shift 2
fi
case "${1:-}" in
"" | main | languages | explorations | sections | conflicts | pulls | component | images | repository | setup | slow) ;;
*) echo "usage: test-ui.sh [main|languages|explorations|sections|conflicts|pulls|component|images|repository|setup|slow]" >&2; exit 2 ;;
esac

built=.build/Screens.app
if [ ! -x "$built/Contents/MacOS/Screens" ]; then
    echo "test-ui: build the app first, with apps/mac/build.sh" >&2
    exit 2
fi
if [ -n "$(find Sources Package.swift ../../crates -type f -newer "$built/Contents/MacOS/Screens" | head -n 1)" ]; then
    echo "test-ui: the app is older than its code; run apps/mac/build.sh again" >&2
    exit 2
fi

work=$PWD/.build/ui-tests
id=io.github.mikepaggi.Screens.uitests
app="$work/Screens UI Tests.app"
rm -rf "$work"
mkdir -p "$work/results" "$work/state" "$work/gh-config"

export GIT_CONFIG_GLOBAL="$work/gitconfig" GIT_CONFIG_NOSYSTEM=1
cat >"$work/gitconfig" <<'CONFIG'
[user]
    name = Test
    email = test@example.com
CONFIG
. uitests/fixtures.sh
make_changes main
make_conflict conflict
make_pulls pulls
make_component component
make_images images
make_moved moved
make_synced synced
make_languages languages
make_explorations explorations
make_sections sections
make_slow slow
make_app app
make_project files

cp -R "$built" "$app"
/usr/libexec/PlistBuddy -c "Set :CFBundleIdentifier $id" "$app/Contents/Info.plist"
codesign --force --sign - "$app" 2>/dev/null
defaults delete "$id" >/dev/null 2>&1 || true

if [ -n "$listen" ]; then
    if [ "$listen" = languages ]; then narrow_title languages; fi
    echo "Opening a practice project. Nothing in it reaches GitHub, and quitting the app ends this."
    open -n -W --stdout "$work/output.txt" --stderr "$work/output.txt" \
        --env "SCREENS_STATE_DIR=$work/state" \
        --env "PATH=$work/bin:/usr/bin:/bin" --env "GH_CONFIG_DIR=$work/gh-config" --env GH_TOKEN= \
        --env "GIT_CONFIG_GLOBAL=$GIT_CONFIG_GLOBAL" --env GIT_CONFIG_NOSYSTEM=1 \
        "$app" --args "$work/$listen/mine" -AppleKeyboardUIMode 2 -ApplePersistenceIgnoreState YES
    defaults delete "$id" >/dev/null 2>&1 || true
    exit 0
fi

# `open` starts it as its own app, so macOS doesn't give it permissions the
# terminal has. Tab stops at every control, as with Keyboard Navigation on.
open -n -W --stdout "$work/output.txt" --stderr "$work/output.txt" \
    --env "SCREENS_UI_TESTS=$work" --env "SCREENS_UI_TESTS_ONLY=${1:-}" --env "SCREENS_STATE_DIR=$work/state" \
    --env "PATH=$work/bin:/usr/bin:/bin" --env "GH_CONFIG_DIR=$work/gh-config" --env GH_TOKEN= \
    --env "GIT_CONFIG_GLOBAL=$GIT_CONFIG_GLOBAL" --env GIT_CONFIG_NOSYSTEM=1 \
    "$app" --args "$work/main/mine" -AppleKeyboardUIMode 2 -ApplePersistenceIgnoreState YES || true
defaults delete "$id" >/dev/null 2>&1 || true

# Git commands end by themselves or when the app quits. Lists and stops those
# that didn't: only ones working in these scratch projects.
leftover() { ps -axo pid=,command= | grep -F "$work/" | grep -E '^ *[0-9]+ ([^ ]*/)?(git|gh)[- ]' || true; }
tries=0
while [ -n "$(leftover)" ] && [ "$tries" -lt 5 ]; do sleep 1; tries=$((tries + 1)); done
left=$(leftover)
if [ -n "$left" ]; then
    echo "$left" | awk '{ print $1 }' | xargs kill -9 2>/dev/null || true
fi

report=$work/report.txt
if [ ! -f "$report" ]; then
    echo "test-ui: the app didn't start; see $work/output.txt" >&2
    exit 1
fi
sed '/^done$/d' "$report"
passed=$(grep -c '^pass' "$report" || true)
failed=$(grep -c '^FAIL' "$report" || true)
echo
echo "$passed passed, $failed failed. Screenshots and what VoiceOver finds: $work/results"
if ! grep -q '^done$' "$report"; then
    echo "test-ui: the app stopped before the end; see $work/output.txt" >&2
    exit 1
fi
if [ -n "$left" ]; then
    printf 'test-ui: the app left these running:\n%s\n' "$left" >&2
    exit 1
fi
[ "$failed" -eq 0 ]
