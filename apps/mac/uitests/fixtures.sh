#!/bin/sh
# Scratch projects for the UI tests: the starter example in a repository with a
# bare folder as its remote, and stand-ins for `gh` and `git`. Sourced by ../test-ui.sh.
# Everything is under $work, and git reads none of the person's settings.

# `edit FILE FROM TO` replaces text in a file, and stops if it isn't there.
edit() {
    grep -qF "$2" "$1" || { echo "fixtures: no \"$2\" in $1" >&2; exit 1; }
    sed "s/$2/$3/" "$1" >"$1.new" && mv "$1.new" "$1"
}

# The examples use Inter, which isn't on every Mac. Without it they have one more
# warning than the tests expect, and text of another width. So the tests' copies
# use a font that comes with macOS.
mkdir "$work/examples"
cp -R ../../examples/starter.screens ../../examples/multi-brand.screens "$work/examples"
starter=$work/examples/starter.screens
for file in starter.screens/tokens/base multi-brand.screens/tokens/brand/harbor; do
    edit "$work/examples/$file.tokens.json" '"Inter"' '"Helvetica Neue"'
done

commit() { git -C "$1" add -A && git -C "$1" commit --quiet -m "$2"; }

# `make_project NAME` makes $work/NAME/mine, a clone whose `main` is pushed.
make_project() {
    mkdir -p "$work/$1"
    git init --quiet --bare --initial-branch=main "$work/$1/remote.git"
    git clone --quiet "$work/$1/remote.git" "$work/$1/mine" 2>/dev/null
    cp -R "$starter/." "$work/$1/mine"
    git -C "$work/$1/mine" checkout --quiet -B main
    commit "$work/$1/mine" "Start"
    git -C "$work/$1/mine" push --quiet -u origin main
}

# The starter to make states in, and the multi-brand example, which has some.
make_states() {
    make_project "$1"
    cp -R "$starter/../multi-brand.screens" "$work/$1/rooms"
    git init --quiet --initial-branch=main "$work/$1/rooms"
    commit "$work/$1/rooms" "Start"
}

# A repository with a web app, an iPhone and iPad app, and tokens, but no project.
make_app() {
    mkdir -p "$work/$1/web/src" "$work/$1/ios/Shop.xcodeproj"
    git init --quiet --initial-branch=main "$work/$1"
    echo '{ "name": "shop", "dependencies": { "next": "16" } }' >"$work/$1/web/package.json"
    printf '@import "tailwindcss";\n@theme {\n  --color-brand: #0a5fd6;\n  --spacing-md: 1rem;\n}\n' >"$work/$1/web/src/theme.css"
    printf '// !$*UTF8*$!\n{\n\tobjects = {\n\t\tA1 = {\n\t\t\tbuildSettings = {\n\t\t\t\tSDKROOT = iphoneos;\n\t\t\t\tTARGETED_DEVICE_FAMILY = "1,2";\n\t\t\t};\n\t\t};\n\t};\n}\n' \
        >"$work/$1/ios/Shop.xcodeproj/project.pbxproj"
    commit "$work/$1" "Start"
}

# A web app of three pages, and a project beside it that has the first.
make_import() {
    mkdir -p "$work/$1/app/cart" "$work/$1/app/orders/[id]"
    git init --quiet --initial-branch=main "$work/$1"
    echo '{ "name": "shop", "dependencies": { "next": "16" } }' >"$work/$1/package.json"
    for page in . cart "orders/[id]"; do echo 'export default () => null' >"$work/$1/app/$page/page.tsx"; done
    cp -R "$starter" "$work/$1/shop.screens"
    edit "$work/$1/shop.screens/screens.json" '"name": "Starter",' '"name": "Shop", "codeRoot": "..",'
    python3 - "$work/$1/shop.screens/screens/home.json" <<'PY'
import json, sys
path = sys.argv[1]
screen = json.load(open(path))
screen["code"] = {"route": "/", "source": "app/page.tsx"}
json.dump(screen, open(path, "w"))
PY
    commit "$work/$1" "Start"
}

# An app with a token file for each theme, for New Project.
make_themed_app() {
    mkdir -p "$work/$1/tokens"
    # Its own repository, as the new project goes to the top of the one around it.
    git init --quiet --initial-branch=main "$work/$1"
    echo '{ "name": "till", "dependencies": { "next": "15" } }' >"$work/$1/package.json"
    for theme in light:#ffffff dark:#000000; do
        echo "{ \"page\": { \"\$type\": \"color\", \"\$value\": \"${theme#*:}\" } }" >"$work/$1/tokens/${theme%%:*}.tokens.json"
    done
}

# An iPhone app whose colors are only in an asset catalog.
make_native_app() {
    make_app "$1"
    rm -r "$work/$1/web"
    for name in Ink Page; do
        mkdir -p "$work/$1/ios/Assets.xcassets/$name.colorset"
        echo '{}' >"$work/$1/ios/Assets.xcassets/$name.colorset/Contents.json"
    done
}

# A project with changes that aren't committed, and one comment.
make_changes() {
    make_project "$1"
    mine=$work/$1/mine
    edit "$mine/screens/home.json" "Welcome back" "Hello again"
    edit "$mine/screens/settings.json" '"name": "Settings"' '"name": "Preferences"'
}

# A pull that has to ask about two layers and a token.
make_conflict() {
    make_project "$1"
    git clone --quiet "$work/$1/remote.git" "$work/$1/theirs"
    for side in theirs mine; do
        edit "$work/$1/$side/screens/home.json" "Welcome back" "Title from $side"
        edit "$work/$1/$side/screens/home.json" "Sign in to pick up where you left off." "Subtitle from $side"
        edit "$work/$1/$side/screens/settings.json" '"name": "Settings"' "\"name\": \"Settings from $side\""
        commit "$work/$1/$side" "Change it in $side"
    done
    git -C "$work/$1/theirs" push --quiet
}

# A title that is a string, in English, German and Arabic.
make_languages() {
    make_project "$1"
    mine=$work/$1/mine
    edit "$mine/screens/home.json" "Welcome back" "{strings.welcome}"
    mkdir "$mine/strings"
    echo '{ "@@locale": "en", "welcome": "Welcome back" }' >"$mine/strings/en.arb"
    echo '{ "@@locale": "de", "welcome": "Willkommen zurück" }' >"$mine/strings/de.arb"
    echo '{ "@@locale": "ar", "welcome": "مرحبا" }' >"$mine/strings/ar.arb"
    commit "$mine" "Languages"
}

# Makes that title too narrow for its German, for `test-ui.sh listen languages`.
narrow_title() {
    mine=$work/$1/mine
    sed '/"id": "title"/,/"width"/s/"width": "fill"/"width": 130/' "$mine/screens/home.json" >"$mine/home.new"
    mv "$mine/home.new" "$mine/screens/home.json"
    grep -q '"width": 130' "$mine/screens/home.json" || { echo "fixtures: the title has no width to change" >&2; exit 1; }
    commit "$mine" "Narrow title"
}

# Gives that title a Japanese text too, for `test-ui.sh listen typing`.
add_japanese() {
    echo '{ "@@locale": "ja", "welcome": "ようこそ" }' >"$work/$1/mine/strings/ja.arb"
    commit "$work/$1/mine" "Japanese"
}

# An exploration of the home screen with one raw value, copied from a design of
# it that has changed since.
make_explorations() {
    make_project "$1"
    mine=$work/$1/mine
    mkdir "$mine/explorations"
    cp "$mine/screens/home.json" "$mine/explorations/home-b.json"
    edit "$mine/explorations/home-b.json" '"id": "home"' '"id": "home-b"'
    edit "$mine/explorations/home-b.json" '"name": "Home"' '"name": "Home B", "explores": "home", "exploresVersion": "0"'
    edit "$mine/explorations/home-b.json" "{color.surface.subtle}" "#f5f6f8"
    edit "$mine/explorations/home-b.json" "Welcome back" "Good to see you"
    commit "$mine" "Explore home"
}

# A section of two screens that aren't next to each other in the order, with an
# exploration and two notes, and a section that is empty.
make_sections() {
    make_explorations "$1"
    mine=$work/$1/mine
    mkdir "$mine/sections"
    cat >"$mine/sections/flow.json" <<'JSON'
{"format": "screens/0", "id": "flow", "name": "Main flow", "screens": ["home", "home-b", "whats-new"],
 "notes": {"goal": {"text": "**Three steps** at most"}, "why": {"text": "People skip this one", "after": "home"}}}
JSON
    echo '{"format": "screens/0", "id": "later", "name": "Later", "screens": []}' >"$mine/sections/later.json"
    commit "$mine" "Sections"
}

# The home screen on three platforms, the iPhone one with a breakpoint, with
# another screen between them in their section and a note after the last.
make_platforms() {
    make_project "$1"
    mine=$work/$1/mine
    python3 - "$mine" <<'PY'
import json, os, sys
root = sys.argv[1]
def read(path): return json.load(open(os.path.join(root, path)))
def write(path, doc):
    os.makedirs(os.path.dirname(os.path.join(root, path)), exist_ok=True)
    json.dump(doc, open(os.path.join(root, path), "w"), indent=2)
home = read("screens/home.json")
for id, name, platform, width, height in [
    ("home", "Home, iPhone", "ios", home["width"], home["height"]),
    ("home-ipad", "Home, iPad", "ipados", 1194, 834),
    ("home-mac", "Home, Mac", "macos", 1280, 800),
]:
    doc = {**home, "id": id, "name": name, "view": "home", "platform": platform, "width": width, "height": height}
    # The page fills whichever it is on.
    page = {**home["children"][0], "width": width, "height": height}
    doc["children"] = [page] + home["children"][1:]
    if id == "home": doc["breakpoints"] = {"md": {"width": 768, "height": 1024}}
    write(f"screens/{id}.json", doc)
write("sections/flow.json", {"format": "screens/0", "id": "flow", "name": "Main flow",
      "screens": ["home", "home-ipad", "whats-new", "home-mac"],
      "notes": {"mac": {"text": "Only on a Mac", "after": "home-mac"}}})
manifest = read("screens.json")
manifest["screens"] = ["home", "whats-new", "home-ipad", "home-mac", "settings"]
write("screens.json", manifest)
PY
    commit "$mine" "Home on three platforms"
}

# A project on a branch with no pull request, and two open ones: #7 from
# someone else, and #8, the person's own draft.
make_pulls() {
    make_project "$1"
    mine=$work/$1/mine
    git -C "$mine" checkout --quiet -b agent/title
    edit "$mine/screens/home.json" "Welcome back" "Hello again"
    commit "$mine" "New title"
    seven=$(git -C "$mine" rev-parse HEAD)
    git -C "$mine" push --quiet origin HEAD:refs/pull/7/head HEAD:agent/title
    git -C "$mine" checkout --quiet -b draft/settings main
    edit "$mine/screens/settings.json" '"name": "Settings"' '"name": "Preferences"'
    commit "$mine" "Rename settings"
    eight=$(git -C "$mine" rev-parse HEAD)
    git -C "$mine" push --quiet origin HEAD:refs/pull/8/head HEAD:draft/settings
    git -C "$mine" checkout --quiet -b my-work main
    edit "$mine/screens/home.json" "Create account" "Sign up"
    commit "$mine" "Shorter button"

    gh=$work/gh-replies
    mkdir -p "$gh"
    long=$(printf 'Friendlier than before.%s' "$(printf '\\nline%.0s' $(seq 40))")
    pull 7 "Say hello again" "$long" agent agent/title "$seven" false APPROVED >"$gh/7.json"
    pull 8 "Rename settings" "" me draft/settings "$eight" true REVIEW_REQUIRED >"$gh/8.json"
    pull 9 "New" "" me my-work "$(git -C "$mine" rev-parse HEAD)" false REVIEW_REQUIRED >"$gh/9.json"
    printf '[%s,%s]' "$(cat "$gh/8.json")" "$(cat "$gh/7.json")" >"$gh/list.json"
    printf '[%s,%s,%s]' "$(cat "$gh/9.json")" "$(cat "$gh/8.json")" "$(cat "$gh/7.json")" >"$gh/list-created.json"
    printf '[%s,%s]' "$(cat "$gh/9.json")" "$(cat "$gh/8.json")" >"$gh/list-merged.json"
    make_gh
}

# The button, used on the starter's screens, inside a card that hides it in one
# variant, and on a screen that shows it only from md up.
make_component() {
    make_project "$1"
    mine=$work/$1/mine
    cat >"$mine/components/card.json" <<'JSON'
{"format": "screens/0", "id": "card", "name": "Card",
 "props": {"kind": {"type": "enum", "default": "full", "options": ["full", "plain"]}},
 "variants": {"kind": {"plain": {"action": {"visible": false}}}},
 "root": {"id": "card", "type": "frame", "width": "fill", "fill": "{color.surface.subtle}", "radius": "{radius.md}",
  "layout": {"direction": "column", "padding": "{space.md}"},
  "children": [{"id": "action", "type": "instance", "name": "Action", "component": "button", "width": "fill"}]}}
JSON
    cat >"$mine/screens/offers.json" <<'JSON'
{"format": "screens/0", "id": "offers", "name": "Offers", "width": 390, "height": 400, "fill": "{color.surface.default}",
 "children": [{"id": "stack", "type": "frame", "x": 16, "y": 16, "width": 358,
  "layout": {"direction": "column", "gap": "{space.md}"}, "children": [
   {"id": "offer", "type": "instance", "name": "Offer", "component": "card", "width": "fill"},
   {"id": "sign-in", "type": "instance", "component": "button"},
   {"id": "wide", "type": "instance", "name": "Wide", "component": "button", "visible": false}]}],
 "breakpoints": {"md": {"overrides": {"wide": {"visible": true}}}}}
JSON
    # A group with a value of its own, which the app shows by the group's name.
    edit "$mine/tokens/base.tokens.json" '"primary": {' '"$root": {"$value": "{color.neutral.900}"}, "soft": {"$value": "{color.text.$root}", "$extensions": {"io.github.mikepaggi.screens.source": {"inferred": "measured in a screenshot"}}}, "primary": {'
    # Motion, which no layer uses.
    edit "$mine/tokens/base.tokens.json" '"breakpoint": {' '"motion": {"fast": {"$type": "duration", "$value": {"value": 150, "unit": "ms"}}, "bounce": {"$type": "cubicBezier", "$value": [0.3, -0.4, 0.4, 1.5]}, "enter": {"$type": "transition", "$value": {"duration": "{motion.fast}", "timingFunction": "{motion.bounce}"}}}, "breakpoint": {'
    commit "$mine" "Add a card"
}

# The starter without its tokens and components, which are in a folder beside it
# that it doesn't use yet, and one token of its own that the folder has too.
make_shared() {
    make_project "$1"
    mine=$work/$1/mine
    mkdir "$work/$1/system"
    mv "$mine/tokens" "$mine/components" "$work/$1/system"
    mkdir "$mine/tokens"
    echo '{"space": {"$type": "dimension", "md": {"$value": {"value": 18, "unit": "px"}}}}' >"$mine/tokens/own.tokens.json"
    commit "$mine" "Share the design system"
}

# A screen with a panel that has a slot for anything, which is empty, and one
# for buttons, which shows the component's own.
make_slots() {
    make_project "$1"
    mine=$work/$1/mine
    cat >"$mine/components/panel.json" <<'JSON'
{"format": "screens/0", "id": "panel", "name": "Panel",
 "slots": {"body": {"node": "body", "description": "What the panel is about"},
  "actions": {"node": "actions", "allow": ["button"], "max": 2}},
 "root": {"id": "panel", "type": "frame", "width": "fill", "fill": "{color.surface.subtle}", "radius": "{radius.md}",
  "layout": {"direction": "column", "padding": "{space.md}", "gap": "{space.md}"},
  "children": [
   {"id": "title", "type": "text", "text": "Panel", "style": {"typography": "{typography.body}", "color": "{color.text.primary}"}},
   {"id": "body", "type": "frame", "width": "fill", "layout": {"direction": "column", "gap": "{space.sm}"}},
   {"id": "actions", "type": "frame", "width": "fill", "layout": {"direction": "column", "gap": "{space.sm}"},
    "children": [{"id": "ok", "type": "instance", "component": "button", "width": "fill", "props": {"label": "Close"}}]}]}}
JSON
    cat >"$mine/screens/panels.json" <<'JSON'
{"format": "screens/0", "id": "panels", "name": "Panels", "width": 390, "height": 500, "fill": "{color.surface.default}",
 "children": [{"id": "stack", "type": "frame", "x": 16, "y": 16, "width": 358,
  "layout": {"direction": "column", "gap": "{space.md}"}, "children": [
   {"id": "heading", "type": "text", "text": "Panels", "a11y": {"role": "heading", "level": 1},
    "style": {"typography": "{typography.body}", "color": "{color.text.primary}"}},
   {"id": "panel", "type": "instance", "name": "Offer", "component": "panel", "width": "fill"},
   {"id": "note", "type": "text", "text": "A note", "style": {"typography": "{typography.body}", "color": "{color.text.primary}"}},
   {"id": "save", "type": "instance", "name": "Save", "component": "button", "width": "fill", "props": {"label": "Save"}}]}]}
JSON
    commit "$mine" "Add a panel"
}

# The multi-brand example, where the logo is an image token, with a screen that
# has a Lottie animation of two seconds: a square on the left, then on the right.
make_images() {
    mkdir -p "$work/$1"
    cp -R "$(dirname "$starter")/multi-brand.screens" "$work/$1/mine"
    cat >"$work/$1/mine/assets/moving.json" <<'JSON'
{"v": "5.5.7", "fr": 30, "ip": 0, "op": 60, "w": 40, "h": 40, "assets": [], "layers": [{"ty": 4, "nm": "left", "ip": 0, "op": 30, "st": 0, "sr": 1, "ks": {}, "shapes": [{"ty": "gr", "it": [{"ty": "rc", "p": {"a": 0, "k": [10, 20]}, "s": {"a": 0, "k": [20, 40]}, "r": {"a": 0, "k": 0}}, {"ty": "fl", "c": {"a": 0, "k": [0.1, 0.3, 0.9, 1]}, "o": {"a": 0, "k": 100}}, {"ty": "tr", "p": {"a": 0, "k": [0, 0]}, "a": {"a": 0, "k": [0, 0]}, "s": {"a": 0, "k": [100, 100]}, "r": {"a": 0, "k": 0}, "o": {"a": 0, "k": 100}}]}]}, {"ty": 4, "nm": "right", "ip": 30, "op": 60, "st": 0, "sr": 1, "ks": {}, "shapes": [{"ty": "gr", "it": [{"ty": "rc", "p": {"a": 0, "k": [30, 20]}, "s": {"a": 0, "k": [20, 40]}, "r": {"a": 0, "k": 0}}, {"ty": "fl", "c": {"a": 0, "k": [0.1, 0.3, 0.9, 1]}, "o": {"a": 0, "k": 100}}, {"ty": "tr", "p": {"a": 0, "k": [0, 0]}, "a": {"a": 0, "k": [0, 0]}, "s": {"a": 0, "k": [100, 100]}, "r": {"a": 0, "k": 0}, "o": {"a": 0, "k": 100}}]}]}]}
JSON
    cat >"$work/$1/mine/screens/loading.json" <<'JSON'
{"format": "screens/0", "id": "loading", "name": "Loading", "width": 390, "height": 844, "fill": "{color.surface.default}", "children": [{"id": "moving", "type": "image", "name": "Moving", "x": 95, "y": 300, "width": 200, "height": 200, "src": "assets/moving.json", "a11y": {"label": "Finding rooms"}}]}
JSON
    git init --quiet --initial-branch=main "$work/$1/mine"
    commit "$work/$1/mine" "Start"
}

# A project with a local history, as Screens makes it, moved into a repository
# with code.
make_moved() {
    mkdir -p "$work/$1/code"
    git init --quiet --initial-branch=main "$work/$1/code"
    echo "1" >"$work/$1/code/app.ts"
    commit "$work/$1/code" "Code"
    cp -R "$starter" "$work/$1/code/design"
    git init --quiet --initial-branch=main "$work/$1/code/design"
    git -C "$work/$1/code/design" config screens.local true
    commit "$work/$1/code/design" "Start"
}

# A project with a local history in a folder Dropbox syncs, by the look of it.
make_synced() {
    mkdir -p "$work/$1/.dropbox.cache"
    cp -R "$starter" "$work/$1/design"
    git init --quiet --initial-branch=main "$work/$1/design"
    git -C "$work/$1/design" config screens.local true
    commit "$work/$1/design" "Start"
}

# `pull NUMBER TITLE BODY AUTHOR BRANCH COMMIT DRAFT DECISION`, as gh has it.
pull() {
    cat <<JSON
{"number": $1, "title": "$2", "body": "$3", "author": {"login": "$4"}, "url": "https://github.com/example/starter/pull/$1",
 "headRefName": "$5", "baseRefName": "main", "headRefOid": "$6", "isCrossRepository": false, "isDraft": $7,
 "reviewDecision": "$8", "mergeable": "MERGEABLE", "statusCheckRollup": [{"status": "COMPLETED", "conclusion": "SUCCESS"}]}
JSON
}

# Stands in for GitHub's `gh`. Writes down what it was asked, one command to a
# line (the app runs several at once), and answers from the files above. What it doesn't know fails.
make_gh() {
    mkdir -p "$work/bin"
    cat >"$work/bin/gh" <<SH
#!/bin/sh
cd "$work/gh-replies" || exit 1
echo "\$*" >>log
[ -f signed-out ] && exit 4
case "\$1 \$2" in
"pr list") cat list.json ;;
"pr view") case "\$*" in *"--json state") echo '{"state": "MERGED"}' ;; *) cat "\$3.json" ;; esac ;;
"pr create") cp list-created.json list.json; echo https://github.com/example/starter/pull/9 ;;
"pr review") ;;
"pr merge") cp list-merged.json list.json ;;
"api user") echo me ;;
"repo view") echo '{"defaultBranchRef": {"name": "main"}, "viewerDefaultMergeMethod": "SQUASH", "viewerPermission": "WRITE",
  "mergeCommitAllowed": true, "squashMergeAllowed": true, "rebaseMergeAllowed": false}' ;;
*) echo "the stand-in gh doesn't know: \$*" >&2; exit 1 ;;
esac
SH
    chmod +x "$work/bin/gh"
}

# A project with a local history and no commit, and a git that takes 10 seconds
# for each command in it that contains the text in $work/NAME/wait, while that
# file is there. It writes down when each starts and ends. Other projects get
# the real git.
make_slow() {
    mkdir -p "$work/$1" "$work/bin"
    cp -R "$starter" "$work/$1/mine"
    git init --quiet --initial-branch=main "$work/$1/mine"
    git -C "$work/$1/mine" config screens.local true
    cat >"$work/bin/git" <<SH
#!/bin/sh
case "\$*" in *"/$1/mine "*) ;; *) exec /usr/bin/git "\$@" ;; esac
echo start >>"$work/$1/log"
tries=0
while what=\$(cat "$work/$1/wait" 2>/dev/null) && [ "\$tries" -lt 100 ]; do
    case "\$*" in *"\$what"*) ;; *) break ;; esac
    sleep 0.1
    tries=\$((tries + 1))
done
/usr/bin/git "\$@"
code=\$?
echo end >>"$work/$1/log"
exit \$code
SH
    chmod +x "$work/bin/git"
}

# `hold NAME FILE` puts a pipe where a project's file is, so that reading it
# waits, as when a synced folder has to download it. `arrive NAME FILE SECONDS`
# puts the file back after that time.
hold() {
    mv "$work/$1/mine/$2" "$work/$1/late"
    mkfifo "$work/$1/mine/$2"
}

arrive() {
    sleep "$3"
    mv "$work/$1/mine/$2" "$work/$1/pipe"
    cp "$work/$1/late" "$work/$1/mine/$2"
    # Open for reading too, so it never waits for a reader.
    cat "$work/$1/late" 1<>"$work/$1/pipe"
}
