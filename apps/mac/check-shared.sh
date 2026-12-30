#!/bin/sh
# Builds the code both apps share (Sources/Screens/Shared) for iPad, without the
# rest of the Mac app, to check that it needs nothing from there but `Host`.
#   ./check-shared.sh
# Needs Xcode with the iOS SDK. Builds no Rust and runs nothing.
set -eu
cd "$(dirname "$0")"
# These build for iPad too, or say less clearly what is wrong.
if grep -nE '^(@[a-zA-Z]+ )*import (AppKit|UIKit|SwiftUI)\b' Sources/Screens/Shared/*.swift; then
    echo "check-shared: code in Shared can't use an interface framework; see docs/architecture.md, The Mac app" >&2
    exit 1
fi
xcrun --sdk iphonesimulator swiftc -typecheck -swift-version 5 \
    -target arm64-apple-ios26.0-simulator -I Sources/CScreens \
    Sources/Screens/Shared/*.swift shared-check/Host.swift
echo "The shared code builds for iPad."
