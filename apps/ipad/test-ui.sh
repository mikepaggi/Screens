#!/bin/sh
# Builds the iPad app and runs its UI tests in a simulator of their own, so that
# no other simulator's apps or settings change. Exits 1 when a test fails.
#   ./test-ui.sh                          all of them
#   ./test-ui.sh KeyboardTests            one class
#   ./test-ui.sh KeyboardTests/testZoom   one test
# The report, with a screenshot of each failure, is target/ipad/ui-tests.xcresult.
# SCREENS_UI_TESTS_WORKERS is how many simulators to use at once, 1 if not set.
# SCREENS_UI_TESTS_RUNTIME is another iOS version to use, such as iOS26.5.
set -eu
cd "$(dirname "$0")"
./build.sh

runtime=${SCREENS_UI_TESTS_RUNTIME:-}
name="Screens UI tests${runtime:+ $runtime}"
id() { xcrun simctl list devices available | grep -F "$name (" | grep -Eo '[0-9A-F]{8}(-[0-9A-F]{4}){3}-[0-9A-F]{12}' | head -n 1; }
if [ -z "$(id)" ]; then
    # The newest 11-inch iPad Pro this Xcode has, with its newest iPadOS.
    type=$(xcrun simctl list devicetypes | grep -Eo 'com\.apple\.CoreSimulator\.SimDeviceType\.iPad-Pro-11-inch-M[^)]*' | sort -V | tail -n 1)
    # shellcheck disable=SC2086 # nothing when it isn't set
    xcrun simctl create "$name" "$type" $runtime >/dev/null
fi

only=
[ $# -eq 0 ] || only="-only-testing:ScreensUITests/$1"
results=../../target/ipad/ui-tests.xcresult
rm -rf "$results"
workers=${SCREENS_UI_TESTS_WORKERS:-1}
parallel=NO
[ "$workers" = 1 ] || parallel=YES
# shellcheck disable=SC2086
xcodebuild test -project Screens.xcodeproj -scheme Screens -destination "platform=iOS Simulator,id=$(id)" \
    -derivedDataPath ../../target/ipad -resultBundlePath "$results" \
    -parallel-testing-enabled "$parallel" -parallel-testing-worker-count "$workers" $only
