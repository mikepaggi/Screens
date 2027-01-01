import SwiftUI

// What views in `Shared/Views` ask of an app about its text size. iPadOS has
// Dynamic Type, which text and controls follow by themselves. The Mac app has
// its own setting, in its `TextSize.swift`.

enum TextSize {
    /// A length that goes with text. One that should grow is a `ScaledMetric`.
    static func scaled(_ length: CGFloat) -> CGFloat { length }
}

extension Font {
    /// A system text style, by the name both systems have for it.
    static func ui(_ style: UIFont.TextStyle) -> Font {
        switch style {
        case .caption1: .caption
        case .caption2: .caption2
        case .subheadline: .subheadline
        case .callout: .callout
        case .headline: .headline
        default: .body
        }
    }

    /// The font for text the system sizes by itself: nil, to leave it alone.
    static func control() -> Font? { nil }
}

extension View {
    /// Bordered buttons. Their titles follow the text size by themselves.
    func sizedButtons() -> some View { buttonStyle(.bordered) }
}
