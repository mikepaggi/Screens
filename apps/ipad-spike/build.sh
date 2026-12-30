#!/bin/sh
# Builds the Rust library for the Files test, then the app for the simulator.
#   ./build.sh          the simulator: target/ipad-spike/Build/Products/Release-iphonesimulator/ScreensSpike.app
#   ./build.sh device   only the library, for running the app on an iPad from Xcode
# Needs `rustup target add aarch64-apple-ios-sim`, or `aarch64-apple-ios` for an iPad.
set -e
cd "$(dirname "$0")"
export IPHONEOS_DEPLOYMENT_TARGET=26.0
target=aarch64-apple-ios-sim
[ "$1" = device ] && target=aarch64-apple-ios
(cd ../.. && cargo rustc --release -p screens-ffi --features metal --target "$target" --crate-type staticlib)
if [ "$1" = device ]; then
    echo "Now open apps/ipad-spike/ScreensSpike.xcodeproj, choose your team and iPad, and run it."
    exit
fi
unset IPHONEOS_DEPLOYMENT_TARGET
xcodebuild -quiet -project ScreensSpike.xcodeproj -scheme ScreensSpike -configuration Release \
    -destination 'generic/platform=iOS Simulator' -derivedDataPath ../../target/ipad-spike build
