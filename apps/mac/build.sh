#!/bin/sh
# Builds the Rust core with Metal support, then the Mac app, and wraps it in
# .build/Screens.app with its Info.plist and app icon.
#   ./build.sh            build
#   ./build.sh run [dir]  build and open a project (default: the starter example)
set -e
cd "$(dirname "$0")"
# The C++ in it is built for this Mac's macOS unless told which one the app needs.
MACOSX_DEPLOYMENT_TARGET=$(/usr/libexec/PlistBuddy -c "Print :LSMinimumSystemVersion" Resources/Info.plist)
export MACOSX_DEPLOYMENT_TARGET
(cd ../.. && cargo build --release -p screens-ffi --features metal)
swift build -c release

# The app bundle. Running the executable inside it (rather than the bare one
# SwiftPM builds) gives the Dock and Finder the app's name and icon.
app=.build/Screens.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp .build/release/Screens "$app/Contents/MacOS/Screens"
cp Resources/Info.plist "$app/Contents/Info.plist"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' ../../Cargo.toml | head -n 1)
/usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString $version" "$app/Contents/Info.plist"

# The icon is authored in Icon Composer (Resources/AppIcon.icon). actool turns
# it into Assets.car for macOS 26's Liquid Glass appearances (default, dark,
# clear, tinted) and AppIcon.icns for anything that reads the classic icon.
icon_log=.build/actool.log
if xcrun actool Resources/AppIcon.icon \
    --compile "$app/Contents/Resources" \
    --app-icon AppIcon --include-all-app-icons \
    --output-partial-info-plist .build/AppIcon-partial.plist \
    --platform macosx --target-device mac --minimum-deployment-target 26.0 \
    --development-region en --enable-on-demand-resources NO \
    --output-format human-readable-text --errors --warnings >"$icon_log" 2>&1 \
    && [ -f "$app/Contents/Resources/Assets.car" ]; then
    :
else
    cat "$icon_log" >&2
    echo "warning: could not compile the app icon; the app will use the generic icon" >&2
fi

codesign --force --sign - "$app" >/dev/null 2>&1 || true

if [ "$1" = "run" ]; then
    exec "$app/Contents/MacOS/Screens" "${2:-../../examples/starter.screens}"
fi
