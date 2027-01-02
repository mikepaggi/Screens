#!/bin/sh
# Tests the Mac app's keyboard use and accessibility, and takes screenshots to
# look over. Prints pass or fail for each check; exits 1 when one fails.
#   ./build.sh && ./test-ui.sh
#   ./test-ui.sh conflicts    one part: main, languages, states, explorations, sections, platforms, conflicts, pulls, component, slots, images, repository, setup, import or slow
#   ./test-ui.sh listen sections    no tests: opens a practice project to try by hand with
#                             VoiceOver (docs/voiceover-testing.md); the script there says which
#   ./test-ui.sh session      all of those one after another, with their steps, and saves how each went
#   ./test-ui.sh speech       checks what VoiceOver really says; turn it on first (docs/voiceover-testing.md)
#   ./test-ui.sh speech pulls    one part of that: sections, platforms, languages, conflicts, pulls, setup, import, capture, history, synced, component, images, slow, sheets, comments or inspector
# Takes about two minutes. The app comes to the front and needs the keyboard, so
# leave the Mac alone meanwhile.
#
# Everything happens in .build/ui-tests: a copy of the app with preferences of
# its own, scratch projects with a local remote, and stand-ins for `gh` and `git`.
set -eu
cd "$(dirname "$0")"
scripts="sections languages conflicts pulls setup history synced component shared images slow typing"
if [ "${1:-}" = session ]; then
    shift
    # shellcheck disable=SC2086 # one word for each
    [ $# -gt 0 ] || set -- $scripts
    exec uitests/session.sh "$@"
fi
listen=
if [ "${1:-}" = listen ]; then
    case " $scripts " in
    *" ${2:-none} "*) listen=$2 ;;
    *) echo "usage: test-ui.sh listen $(echo "$scripts" | tr ' ' '|')" >&2; exit 2 ;;
    esac
    shift 2
fi
case "${1:-}" in
"" | main | languages | states | explorations | sections | platforms | conflicts | pulls | component | slots | images | repository | setup | import | slow | speech) ;;
*) echo "usage: test-ui.sh [main|languages|states|explorations|sections|platforms|conflicts|pulls|component|slots|images|repository|setup|import|slow|speech]" >&2; exit 2 ;;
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

if [ "${1:-}" = speech ]; then
    # VoiceOver is the person's to turn on and off, and so is this setting.
    if [ ! -e /private/var/db/Accessibility/.VoiceOverAppleScriptEnabled ]; then
        echo "test-ui: in VoiceOver Utility > General, turn on \"Allow VoiceOver to be controlled with AppleScript\"." >&2
        echo "While it is on, any script on this Mac can control VoiceOver, so turn it off again afterwards." >&2
        exit 2
    fi
    if ! pgrep -x VoiceOver >/dev/null; then
        echo "test-ui: turn VoiceOver on first, with Command-F5" >&2
        exit 2
    fi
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
make_shared shared
make_slots slots
make_images images
make_moved moved
make_synced synced
make_languages languages
make_explorations explorations
make_sections sections
make_platforms platforms
make_slow slow
make_app app
make_native_app native
make_themed_app themed
make_import import
make_import capture
# A token with no dark value, which the running app has one for.
python3 - "$work/capture/shop.screens/tokens/base.tokens.json" <<'PY'
import json, sys
path = sys.argv[1]
tokens = json.load(open(path))
tokens["color"]["line"] = {
    "$type": "color", "$value": "#d0d0d5", "$extensions": {"io.github.mikepaggi.screens.scopes": ["fill", "stroke"]}}
json.dump(tokens, open(path, "w"), indent=2)
PY
commit "$work/capture" "Add a token"
make_import late
for page in stock account; do
    mkdir -p "$work/late/app/$page"
    echo 'export default () => null' >"$work/late/app/$page/page.tsx"
done
commit "$work/late" "Add pages"
make_project files
make_project platform
make_states states

cp -R "$built" "$app"
/usr/libexec/PlistBuddy -c "Set :CFBundleIdentifier $id" "$app/Contents/Info.plist"
codesign --force --sign - "$app" 2>/dev/null
defaults delete "$id" >/dev/null 2>&1 || true

if [ -n "$listen" ]; then
    project=$work/$listen/mine
    case "$listen" in
    languages) narrow_title languages ;;
    typing) add_japanese languages; project=$work/languages/mine ;;
    conflicts) project=$work/conflict/mine ;;
    history) project=$work/moved/code/design ;;
    synced) project=$work/synced/design ;;
    shared) printf 'The folder to choose in the script:\n\n%s\n\n' "$work/shared/system" ;;
    # None, so it welcomes the person.
    setup) project=; printf 'The folder to choose in the script:\n\n%s\n\n' "$work/app" ;;
    slow)
        echo " commit " >"$work/slow/wait"
        hold slow screens/settings.json
        arrive slow screens/settings.json 40 &
        late=$!
        trap 'kill "$late" 2>/dev/null || true' EXIT
        ;;
    esac
    # Not as arguments: without a project, the app would take the 2 for one.
    defaults write "$id" AppleKeyboardUIMode -int 2
    defaults write "$id" ApplePersistenceIgnoreState -bool YES
    echo "Opening a practice project. Nothing in it reaches GitHub, and quitting the app ends this."
    open -n -W --stdout "$work/output.txt" --stderr "$work/output.txt" \
        --env "SCREENS_STATE_DIR=$work/state" \
        --env "PATH=$work/bin:/usr/bin:/bin" --env "GH_CONFIG_DIR=$work/gh-config" --env GH_TOKEN= \
        --env "GIT_CONFIG_GLOBAL=$GIT_CONFIG_GLOBAL" --env GIT_CONFIG_NOSYSTEM=1 \
        "$app" --args ${project:+"$project"}
    defaults delete "$id" >/dev/null 2>&1 || true
    exit 0
fi

# The app to capture screens from. It answers only this Mac.
webapp=
case "${1:-}" in
"" | import | speech)
    python3 uitests/web-app.py "$work/capture/port" &
    webapp=$!
    trap 'kill "$webapp" 2>/dev/null || true' EXIT
    ;;
esac

if [ "${1:-}" = speech ]; then
    osascript -l JavaScript uitests/speech.js "$work/spoken.tsv" 2>"$work/speech-error.txt" &
    recorder=$!
    trap 'kill "$recorder" "$webapp" 2>/dev/null || true' EXIT
    trap 'exit 1' INT TERM
    # The first time, macOS asks whether the terminal may control VoiceOver.
    tries=0
    while [ ! -s "$work/spoken.tsv" ] && kill -0 "$recorder" 2>/dev/null && [ "$tries" -lt 30 ]; do sleep 1; tries=$((tries + 1)); done
    if [ ! -s "$work/spoken.tsv" ]; then
        echo "test-ui: can't read what VoiceOver says. Allow it if macOS asks, or turn VoiceOver off and on." >&2
        cat "$work/speech-error.txt" >&2
        exit 2
    fi
    echo "VoiceOver will talk for a few minutes. Leave the Mac alone until it is done."
fi

# An app that hangs would say nothing until the job is out of time. Once the
# report hasn't grown for a while, this saves what the app is doing and stops it.
# No step takes nearly as long: a wait gives up after 20 seconds.
watch_for_hang() {
    still=0 size=
    while sleep 5; do
        now=$(wc -c <"$work/report.txt" 2>/dev/null || true)
        if [ "$now" != "$size" ]; then size=$now still=0; continue; fi
        still=$((still + 5))
        [ "$still" -ge "${SCREENS_UI_TESTS_HANG:-120}" ] || continue
        # By its name alone, as `open` has the same path among its arguments.
        pid=$(ps -axo pid=,comm= | awk -v app="$app/Contents/MacOS/Screens" '{ id = $1; sub(/^ *[0-9]+ +/, "") } $0 == app { print id; exit }')
        [ -n "$pid" ] || return 0
        hang=$work/results/hang.txt
        {
            echo "The report hasn't grown for $still seconds. Its last line:"
            grep . "$work/report.txt" 2>/dev/null | tail -n 1 || true
            ps -o pid,%cpu,rss,etime,time -p "$pid" || true
        } >"$hang"
        # GitHub's Macs can need the second.
        sample "$pid" 5 -mayDie -file "$work/sample.txt" >/dev/null 2>&1 ||
            sudo -n sample "$pid" 5 -mayDie -file "$work/sample.txt" >/dev/null 2>&1 || true
        cat "$work/sample.txt" >>"$hang" 2>/dev/null || echo "It couldn't be sampled." >>"$hang"
        ps -o pid,%cpu,rss,etime,time -p "$pid" >>"$hang" || true
        kill -9 "$pid" 2>/dev/null || true
        return 0
    done
}
watch_for_hang &
watcher=$!

# `open` starts it as its own app, so macOS doesn't give it permissions the
# terminal has. Tab stops at every control, as with Keyboard Navigation on.
open -n -W --stdout "$work/output.txt" --stderr "$work/output.txt" \
    --env "SCREENS_UI_TESTS=$work" --env "SCREENS_UI_TESTS_ONLY=${1:-}" --env "SCREENS_UI_TESTS_PART=${2:-}" --env "SCREENS_STATE_DIR=$work/state" \
    --env "PATH=$work/bin:/usr/bin:/bin" --env "GH_CONFIG_DIR=$work/gh-config" --env GH_TOKEN= \
    --env "GIT_CONFIG_GLOBAL=$GIT_CONFIG_GLOBAL" --env GIT_CONFIG_NOSYSTEM=1 \
    "$app" --args "$work/main/mine" -AppleKeyboardUIMode 2 -ApplePersistenceIgnoreState YES || true
kill "$watcher" 2>/dev/null || true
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

if [ "${1:-}" = speech ] && ! kill -0 "$recorder" 2>/dev/null; then
    echo "test-ui: VoiceOver stopped answering before the end, so what follows can't be trusted" >&2
    cat "$work/speech-error.txt" >&2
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
if [ -f "$work/results/hang.txt" ]; then
    echo "test-ui: the app hung, and was stopped; what it was doing is in $work/results/hang.txt" >&2
    sed -n '1,/^Total number in stack/p' "$work/results/hang.txt" | head -n 150 >&2
    exit 1
fi
if ! grep -q '^done$' "$report"; then
    echo "test-ui: the app stopped before the end; see $work/output.txt" >&2
    exit 1
fi
if [ -n "$left" ]; then
    printf 'test-ui: the app left these running:\n%s\n' "$left" >&2
    exit 1
fi
[ "$failed" -eq 0 ]
