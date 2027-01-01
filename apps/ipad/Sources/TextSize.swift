import SwiftUI

// What views in `Shared/Views` ask of an app about its text size. iPadOS has
// Dynamic Type, which text and controls follow by themselves. The Mac app has
// its own setting, in its `TextSize.swift`.

extension Font {
    /// The font for text the system sizes by itself: nil, to leave it alone.
    static func control() -> Font? { nil }
}
