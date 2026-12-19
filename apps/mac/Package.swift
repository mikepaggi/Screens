// swift-tools-version:5.9
// The Screens Mac app: a SwiftUI/AppKit shell around the Rust core, drawing the
// canvas with Skia on Metal. Build with ./build.sh (it builds the Rust library first).
import PackageDescription

let package = Package(
    name: "ScreensMac",
    platforms: [.macOS(.v14)],
    targets: [
        .systemLibrary(name: "CScreens", path: "Sources/CScreens"),
        .executableTarget(
            name: "Screens",
            dependencies: ["CScreens"],
            path: "Sources/Screens",
            linkerSettings: [
                .unsafeFlags(["-L../../target/release"]),
                .linkedLibrary("screens_ffi"),
                .linkedLibrary("c++"),
                .linkedFramework("Metal"),
                .linkedFramework("QuartzCore"),
                .linkedFramework("CoreText"),
                .linkedFramework("CoreGraphics"),
                .linkedFramework("ApplicationServices"),
                .linkedFramework("AppKit"),
            ]
        ),
    ]
)
