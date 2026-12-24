#!/bin/sh
# Goes through the scripts in docs/voiceover-testing.md in one sitting, for
# `test-ui.sh session [PART...]`: shows a script's steps, opens its practice
# project, and asks how it went once the app is quit. Each result is saved as
# it is given, so stopping halfway loses nothing.
set -eu
cd "$(dirname "$0")/.."
guide=../../docs/voiceover-testing.md
# Outside .build/ui-tests, which every run empties.
results=$PWD/.build/voiceover-session.md

# The part of the guide with a script: from its heading to the next one.
script() {
    awk -v command="\`apps/mac/test-ui.sh listen $1\`" '
        /^##/ { if (found) exit; text = "" }
        { text = text $0 "\n" }
        $0 == command { found = 1 }
        END { if (found) printf "%s", text }
    ' "$guide"
}

# Its table as plain steps, which are easier to follow in a terminal.
steps() {
    script "$1" | awk -F ' *[|] *' '
        /^[|] *[|]/ || /^[|] *---/ { next }
        /^[|]/ { printf "%3s. %s\n     Listen for: %s\n", $2, $3, $4; next }
        !/^`apps/ && !/^##/ { print }
    '
}

ask() {
    printf '%s ' "$1" >&2
    IFS= read -r answer || { echo >&2; echo "Stopped. What you gave so far is in $results" >&2; exit 1; }
    printf '%s' "$answer"
}

# Lines until an empty one, as a list; "none" without any.
ask_list() {
    echo "$1" >&2
    lines=
    while answer=$(ask "  >") && [ -n "$answer" ]; do lines="$lines
- $answer"; done
    printf '%s' "${lines:- none}"
}

for part in "$@"; do
    [ -n "$(script "$part")" ] || { echo "test-ui: no script for $part in docs/voiceover-testing.md" >&2; exit 2; }
done

echo "The scripts, one after another: $*"
echo "Results go to $results"
echo "Do one again, or go on after a break, with: apps/mac/test-ui.sh session PART..."
echo
tester=$(ask "How well do you know VoiceOver? (new to it / used it a few times / use it daily)")
settings=$(ask "Have you changed VoiceOver's own settings? (Return for no, or which)")
{
    echo
    echo "# Session on $(date '+%Y-%m-%d %H:%M')"
    echo
    echo "**Tester:** ${tester:-not given}"
    echo "**Commit:** $(git rev-parse --short HEAD)$([ -z "$(git status --porcelain)" ] || echo ', with changes')"
    echo "**macOS:** $(sw_vers -productVersion)"
    echo "**VoiceOver settings:** ${settings:-as they come}"
} >>"$results"

for part in "$@"; do
    title=$(script "$part" | sed -n '1s/^#* *//p')
    printf '\n\n================ %s ================\n' "$title"
    steps "$part"
    echo
    go=$(ask "Return opens the practice project; s skips this script.")
    if [ "$go" = s ]; then
        printf '\n## %s\n\nSkipped.\n' "$title" >>"$results"
        continue
    fi
    ./test-ui.sh listen "$part"
    echo
    echo "How did it go? Turn VoiceOver off while you type, with Command-F5."
    same=$(ask "Did everything match the script? Return for yes, n for no.")
    case "$same" in
    [nN]*)
        different=$(ask_list "Different: the step and what you heard, such as \"7: nothing\". One per line; Return on an empty line goes on.")
        stuck=$(ask_list "Stuck: the step and what happened, in the same way. Only Return for none.")
        ;;
    *) different=" none" stuck=" none" ;;
    esac
    notes=$(ask_list "Anything else, such as steps you left out or the voices you heard? Only Return for nothing.")
    printf '\n## %s\n\n**Different:**%s\n\n**Stuck:**%s\n\n**Notes:**%s\n' "$title" "$different" "$stuck" "$notes" >>"$results"
    echo "Saved."
done

echo
echo "Done. The results are in $results"
