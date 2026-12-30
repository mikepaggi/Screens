#!/bin/sh
# Builds the iPad spike for the simulator, in target/ipad-spike/ScreensSpike.app.
#   ./build.sh [project]   the project to put in it (default: the starter example)
# Needs: rustup target add aarch64-apple-ios-sim
set -e
cd "$(dirname "$0")/../.."
project=${1:-examples/starter.screens}
IPHONEOS_DEPLOYMENT_TARGET=$(/usr/libexec/PlistBuddy -c "Print :MinimumOSVersion" apps/ipad-spike/Info.plist)
export IPHONEOS_DEPLOYMENT_TARGET
cargo rustc --release -p screens-ffi --features metal --target aarch64-apple-ios-sim --crate-type staticlib

app=target/ipad-spike/ScreensSpike.app
rm -rf "$app"
mkdir -p "$app"
xcrun --sdk iphonesimulator swiftc -O -swift-version 5 \
    -target "arm64-apple-ios$IPHONEOS_DEPLOYMENT_TARGET-simulator" \
    -I apps/mac/Sources/CScreens -L target/aarch64-apple-ios-sim/release \
    -lscreens_ffi -lc++ -framework Metal -framework QuartzCore -framework CoreText \
    -framework CoreGraphics -framework ImageIO -framework UIKit \
    apps/ipad-spike/main.swift -o "$app/ScreensSpike"
cp apps/ipad-spike/Info.plist "$app/"
cp -R "$project" "$app/project.screens"
codesign --force --sign - "$app"
echo "$PWD/$app"
