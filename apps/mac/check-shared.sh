#!/bin/sh
# Builds the code both apps share (Sources/Screens/Shared) for iPad, without the
# rest of the Mac app, to check that it needs nothing from there but `Host`
# and, for views, what the iPad app's TextSize.swift has.
#   ./check-shared.sh
# Needs Xcode with the iOS SDK. Builds no Rust and runs nothing.
set -eu
cd "$(dirname "$0")"
# These build for iPad too, or say less clearly what is wrong.
if grep -nE '^(@[a-zA-Z]+ )*import (AppKit|UIKit|SwiftUI)\b' Sources/Screens/Shared/*.swift; then
    echo "check-shared: code in Shared can't use an interface framework, except SwiftUI in Shared/Views; see docs/architecture.md, The Mac app" >&2
    exit 1
fi
if grep -nE '^(@[a-zA-Z]+ )*import (AppKit|UIKit)\b' Sources/Screens/Shared/Views/*.swift; then
    echo "check-shared: views in Shared/Views can use SwiftUI, but not AppKit or UIKit; see docs/architecture.md, The Mac app" >&2
    exit 1
fi
xcrun --sdk iphonesimulator swiftc -typecheck -swift-version 5 \
    -target arm64-apple-ios26.0-simulator -I Sources/CScreens \
    Sources/Screens/Shared/*.swift Sources/Screens/Shared/Views/*.swift \
    shared-check/Host.swift ../ipad/Sources/TextSize.swift
echo "The shared code builds for iPad."
