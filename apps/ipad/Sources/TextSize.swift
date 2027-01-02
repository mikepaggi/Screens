import SwiftUI

// What views in `Shared/Views` ask of an app about its text size. iPadOS has
// Dynamic Type, which text and controls follow by themselves. The Mac app has
// its own setting, in its `TextSize.swift`.

enum TextSize {
    /// A length that goes with text. One that should grow is a `ScaledMetric`.
    static func scaled(_ length: CGFloat) -> CGFloat { length }
    static func panel(_ width: CGFloat) -> CGFloat { width }
}

/// Whether a label and its value no longer fit beside each other.
@propertyWrapper
struct TextStacks: DynamicProperty {
    @Environment(\.dynamicTypeSize) private var size
    var wrappedValue: Bool { size.isAccessibilitySize }
}

/// What a page says when it has nothing to show.
struct SizedUnavailableView<Actions: View>: View {
    let title: String
    let symbol: String
    let text: String?
    @ViewBuilder let actions: Actions

    init(_ title: String, systemImage: String, text: String? = nil, @ViewBuilder actions: () -> Actions = { EmptyView() }) {
        self.title = title
        symbol = systemImage
        self.text = text
        self.actions = actions()
    }

    var body: some View {
        ContentUnavailableView { Label(title, systemImage: symbol) } description: { if let text { Text(text) } } actions: { actions }
    }
}

extension Font {
    /// A system text style, by the name both systems have for it.
    /// `upTo` is for the Mac, whose lists don't keep symbols in step with the text.
    static func ui(_ style: UIFont.TextStyle = .body, upTo most: CGFloat = .infinity) -> Font {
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
    static func control(_ style: UIFont.TextStyle = .body) -> Font? { nil }
}

extension View {
    /// Bordered buttons. Their titles follow the text size by themselves.
    func sizedButtons() -> some View { buttonStyle(.bordered) }
}

extension Color {
    /// Purple for components, as in the Mac app's `Palette.swift`, which says how much contrast each has.
    static let component = Color(UIColor { traits in
        let hex: Int = switch (traits.userInterfaceStyle == .dark, traits.accessibilityContrast == .high) {
        case (false, false): 0x8A38F5
        case (true, false): 0xA879FF
        case (false, true): 0x6A1FD0
        case (true, true): 0xC4A3FF
        }
        return UIColor(red: CGFloat(hex >> 16) / 255, green: CGFloat(hex >> 8 & 0xFF) / 255, blue: CGFloat(hex & 0xFF) / 255, alpha: 1)
    })
}
