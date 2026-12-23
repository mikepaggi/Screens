#!/bin/sh
# Captures the Mac app's window for the docs, in light and dark, at 2x.
#   docs/images/capture.sh              every shot
#   docs/images/capture.sh app-checks   only the ones named
#
# Needs cwebp (`brew install webp`), a Retina display, and Accessibility and
# Screen Recording permission for the terminal it runs in.
#
# Each shot gets a fresh copy of the starter project, or a sample app to start a
# project for, and a copy of the app with preferences of its own, so your
# projects, settings and any open copy of Screens are left alone. The app comes
# to the front for a few seconds each time: leave the Mac alone meanwhile.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
all="app app-breakpoints app-inspector app-checks app-agent app-welcome app-new-project"
for name in "$@"; do
    case " $all " in
    *" $name "*) ;;
    *) echo "usage: capture.sh [NAME...], from: $all" >&2; exit 2 ;;
    esac
done
only=" ${*:-$all} "
if ! command -v cwebp >/dev/null; then
    echo "capture: install cwebp first, with: brew install webp" >&2
    exit 2
fi

"$root/apps/mac/build.sh"
(cd "$root" && cargo build --release -q -p screens-cli)
screens="$root/target/release/screens"

work="$root/apps/mac/.build/docs-images"
id=io.github.mikepaggi.Screens.docs-images
rm -rf "$work"
mkdir -p "$work"
cp -R "$root/apps/mac/.build/Screens.app" "$work/Screens.app"
/usr/libexec/PlistBuddy -c "Set :CFBundleIdentifier $id" "$work/Screens.app/Contents/Info.plist"
codesign --force --sign - "$work/Screens.app" 2>/dev/null
defaults delete "$id" >/dev/null 2>&1 || true
trap 'defaults delete "$id" >/dev/null 2>&1 || true' EXIT
swiftc -O -o "$work/capture" "$here/capture.swift"

project="$work/starter.screens"
opens=$project

# A fresh starter project in a repository of its own, so the app shows neither
# this repository's branch nor anyone's name.
fresh() {
    rm -rf "$project"
    cp -R "$root/examples/starter.screens" "$project"
    git -C "$project" init -q -b main
    commit "Start from the starter project"
}

commit() {
    git -C "$project" add .
    git -C "$project" -c user.name=Screens -c user.email=screens@example.com \
        -c commit.gpgsign=false -c core.hooksPath=/dev/null commit -q -m "$1"
}

# sRGB, so colors are right wherever the profile is ignored, then lossless WebP,
# which is under half the size of the PNG.
encode() {
    sips --matchTo "/System/Library/ColorSync/Profiles/sRGB Profile.icc" "$work/$1.png" >/dev/null
    cwebp -quiet -lossless "$work/$1.png" -o "$work/$1.webp"
    mv "$work/$1.webp" "$here/$1.webp"
    echo "$1.webp"
}

# shot NAME PREPARE [STEP...]: PREPARE is a function that edits the project
# before the app opens it, or `:` for none. capture.swift lists the steps.
shot() {
    name=$1 prepare=$2
    shift 2
    case "$only" in *" $name "*) ;; *) return ;; esac
    for look in light dark; do
        fresh
        "$prepare"
        "$work/capture" "$work/Screens.app" "$opens" "$look" "$work/$name-$look.png" "$@"
        encode "$name-$look" &
    done
}

# Problems for the Checks tab to find: gray text that is too light, and a color
# that is not a token. They need --force, as the app and the command line tool
# turn them down otherwise.
break_rules() {
    "$screens" -C "$project" set home subtitle style.color '{color.neutral.400}' --force >/dev/null
    "$screens" -C "$project" set home card fill '#eef2ff' --force >/dev/null
    commit "Try other colors"
}

# What an agent's MCP client sends: two calls to `screens mcp`, which checks
# and saves the edits while the app has the project open.
cat >"$work/agent.sh" <<AGENT
#!/bin/sh
set -eu
"$screens" mcp -C "$project" >"$work/agent.jsonl" <<'CALLS'
{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"docs-images","version":"1"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"screens_set","arguments":{"screen":"home","node":"subtitle","field":"text","value":"Sign in to keep designing."}}}
{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"screens_set","arguments":{"screen":"home","node":"card","field":"layout.padding","value":"{space.lg}"}}}
CALLS
# Both calls answered, and neither was turned down.
[ "\$(grep -c '"id":[12][,}]' "$work/agent.jsonl")" -eq 2 ]
! grep -q '"isError":true\|"error":{' "$work/agent.jsonl"
AGENT
chmod +x "$work/agent.sh"

# An app to start a project for: the one the UI tests use. The app starts with no
# project, and its folder panels in that app's folder.
without_project() {
    rm -rf "$work/Shop"
    # In a subshell, as its `commit` isn't the one here.
    (
        cd "$root/apps/mac"
        export GIT_AUTHOR_NAME=Screens GIT_AUTHOR_EMAIL=screens@example.com GIT_CONFIG_GLOBAL=/dev/null
        export GIT_COMMITTER_NAME=$GIT_AUTHOR_NAME GIT_COMMITTER_EMAIL=$GIT_AUTHOR_EMAIL
        . uitests/fixtures.sh
        make_app Shop
    )
    defaults delete "$id" >/dev/null 2>&1 || true
    defaults write "$id" appAppearance "$look"
    defaults write "$id" ApplePersistenceIgnoreState -bool YES
    defaults write "$id" AppleLanguages -array en
    defaults write "$id" AppleShowScrollBars WhenScrolling
    defaults write "$id" NSNavLastRootDirectory "$work/Shop"
}

shot app :
shot app-breakpoints : "menu=Show All Breakpoints" "menu=Zoom to Fit"
# The fourth layer in reading order is the card.
shot app-inspector : "menu=Select Next in Reading Order*3"
shot app-checks break_rules "menu=Show Checks"
# The outlines pulse for 2 seconds and go after 4. This lands between the two.
shot app-agent : "run='$work/agent.sh'" "wait=1.9"
opens=-
shot app-welcome without_project
shot app-new-project without_project "press=New Project…" "press=Choose Folder…" "press=Look Here"

wait
for name in $only; do
    for look in light dark; do
        # `encode` moves the image away once it is written.
        if [ ! -f "$here/$name-$look.webp" ] || [ -f "$work/$name-$look.webp" ] || [ "$here/$name-$look.webp" -ot "$work/capture" ]; then
            echo "capture: could not write $name-$look.webp" >&2
            exit 1
        fi
    done
done
