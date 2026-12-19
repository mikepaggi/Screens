#!/bin/sh
# Builds the Rust core with Metal support, then the Mac app.
#   ./build.sh            build
#   ./build.sh run [dir]  build and open a project (default: the starter example)
set -e
cd "$(dirname "$0")"
(cd ../.. && cargo build --release -p screens-ffi --features metal)
swift build -c release
if [ "$1" = "run" ]; then
    exec .build/release/Screens "${2:-../../examples/starter.screens}"
fi
