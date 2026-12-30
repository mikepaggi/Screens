#!/bin/sh
# Builds the Rust library for iPad, then the app for the simulator.
#   ./build.sh          the simulator: target/ipad/Build/Products/Release-iphonesimulator/Screens.app
#   ./build.sh device   only the library, for running the app on an iPad from Xcode
# Needs Xcode 26, and `rustup target add aarch64-apple-ios-sim`, or
# `aarch64-apple-ios` for an iPad.
set -e
cd "$(dirname "$0")"
export IPHONEOS_DEPLOYMENT_TARGET=26.0
target=aarch64-apple-ios-sim
[ "$1" = device ] && target=aarch64-apple-ios
(cd ../.. && cargo rustc --release -p screens-ffi --features metal --target "$target" --crate-type staticlib)
if [ "$1" = device ]; then
    echo "Now open apps/ipad/Screens.xcodeproj, choose your team and iPad, and run it."
    exit
fi
unset IPHONEOS_DEPLOYMENT_TARGET
xcodebuild -quiet -project Screens.xcodeproj -scheme Screens -configuration Release \
    -destination 'generic/platform=iOS Simulator' -derivedDataPath ../../target/ipad build
