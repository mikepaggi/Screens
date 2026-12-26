import AppKit
import Observation
import SwiftUI

// How large the app's own text and controls are. macOS has no Dynamic Type:
// the Text Size setting in System Settings reaches only the apps listed there,
// and SwiftUI's `dynamicTypeSize` changes nothing on a Mac. So the app has a
// setting of its own, in Settings > Appearance. Designs on the canvas are never
// drawn with it.

/// The text size chosen in Settings. A view that reads it, or a font or
/// length from it, while drawing is drawn again when it changes.
@MainActor @Observable
final class TextSize {
    static let shared = TextSize()
    static let key = "textSize"

    enum Step: String, CaseIterable, Identifiable {
        case standard, large, larger, extraLarge, largest
        var id: String { rawValue }

        var scale: CGFloat {
            switch self {
            case .standard: 1
            case .large: 1.15
            case .larger: 1.3
            case .extraLarge: 1.5
            case .largest: 2
            }
        }

        var label: String {
            switch self {
            case .standard: "Default"
            case .large: "Large"
            case .larger: "Larger"
            case .extraLarge: "Extra Large"
            case .largest: "Largest"
            }
        }
    }

    var step: Step {
        didSet { UserDefaults.standard.set(step.rawValue, forKey: Self.key) }
    }

    private init() {
        step = UserDefaults.standard.string(forKey: Self.key).flatMap(Step.init) ?? .standard
    }

    static var scale: CGFloat { shared.step.scale }

    /// A length that goes with text, such as a button's height. `upTo` keeps
    /// it from outgrowing a place that can't grow with it.
    static func scaled(_ length: CGFloat, upTo most: CGFloat = .infinity) -> CGFloat {
        (length * min(scale, most)).rounded()
    }

    /// A width that holds text, for panels: they get wider, but not by as
    /// much as the text, or the canvas would have no room left.
    static func panel(_ width: CGFloat, growth: CGFloat = 0.35) -> CGFloat {
        (width * (1 + (scale - 1) * growth)).rounded()
    }

    /// A font size or length for the names and notes the app draws on the
    /// canvas. They grow as much as the bars over it, so that they don't cover
    /// the designs.
    static func canvas(_ length: CGFloat) -> CGFloat { scaled(length, upTo: barScale) }

    /// Whether a label and its value no longer fit beside each other.
    static var stacks: Bool { scale >= 1.5 }

    /// The size of switches, menus and buttons that goes with the text.
    static func control(_ size: ControlSize = .regular) -> ControlSize {
        let sizes: [ControlSize] = [.small, .regular, .large, .extraLarge]
        let steps = scale >= 1.5 ? 2 : scale >= 1.3 ? 1 : 0
        guard let i = sizes.firstIndex(of: size) else { return size }
        return sizes[min(i + steps, sizes.count - 1)]
    }
}

extension Font {
    /// A system text style at the size chosen in Settings. The style itself at
    /// the default size.
    @MainActor static func ui(_ style: NSFont.TextStyle = .body, upTo most: CGFloat = .infinity) -> Font {
        let font = NSFont.preferredFont(forTextStyle: style)
        let scale = min(TextSize.scale, most)
        // Rounded, as text at a whole size is sharper.
        return Font(NSFont(descriptor: font.fontDescriptor, size: (font.pointSize * scale).rounded()) ?? font)
    }

    /// The font for text macOS sizes by itself: nil, to leave it alone, at
    /// the default size.
    @MainActor static func control(_ style: NSFont.TextStyle = .body, upTo most: CGFloat = .infinity) -> Font? {
        TextSize.scale == 1 ? nil : .ui(style, upTo: most)
    }
}

extension CATextLayer {
    /// Where its words are, which can be less than the room it has.
    var textFrame: CGRect {
        let words = (string as? String ?? "") as NSString
        let width = words.size(withAttributes: [.font: font as? NSFont ?? .systemFont(ofSize: fontSize)]).width.rounded(.up)
        return CGRect(x: frame.minX, y: frame.minY, width: min(width, frame.width), height: frame.height)
    }
}

extension View {
    /// Draws a panel, popover or sheet at the text size chosen in Settings.
    /// Text without a font of its own follows, and so do switches and fields.
    /// Buttons need `sizedButtons`, menus a `currentValueLabel` or a label with
    /// a font: AppKit sets those itself.
    func followsTextSize() -> some View { modifier(FollowsTextSize()) }

    /// Bordered buttons with a title that follows the text size.
    func sizedButtons(prominent: Bool = false) -> some View {
        buttonStyle(SizedButtonStyle(prominent: prominent))
    }
}

private struct FollowsTextSize: ViewModifier {
    func body(content: Content) -> some View {
        content
            .environment(\.font, .control())
            .controlSize(TextSize.control())
            .labeledContentStyle(SizedRowStyle())
    }
}

/// The system's bordered button, with a title that follows the text size.
private struct SizedButtonStyle: PrimitiveButtonStyle {
    let prominent: Bool

    func makeBody(configuration: Configuration) -> some View {
        let button = Button(role: configuration.role, action: configuration.trigger) {
            configuration.label.font(.control())
        }
        if prominent {
            button.buttonStyle(.borderedProminent)
        } else {
            button.buttonStyle(.bordered)
        }
    }
}

/// A section of a list, with a heading that follows the text size.
struct SizedSection<Rows: View>: View {
    let title: String
    @ViewBuilder let rows: Rows

    init(_ title: String, @ViewBuilder rows: () -> Rows) {
        self.title = title
        self.rows = rows()
    }

    var body: some View {
        Section {
            rows
        } header: {
            if TextSize.scale == 1 { Text(title) } else { Text(title).font(.ui(.subheadline).weight(.semibold)) }
        }
    }
}

/// What a panel or sheet says when it has nothing to show. The system's own
/// view, whose text has fonts that don't follow the text size by themselves.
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
        let large = TextSize.scale > 1
        ContentUnavailableView {
            Label {
                if large { Text(title).font(.ui(.title2).weight(.bold)) } else { Text(title) }
            } icon: {
                Image(systemName: symbol)
            }
        } description: {
            if let text {
                if large { Text(text).font(.ui()).textSelection(.enabled) } else { Text(text).textSelection(.enabled) }
            }
        } actions: {
            actions
        }
    }
}

/// A row of a form. In large text the value goes below its label, where it has
/// the whole width.
private struct SizedRowStyle: LabeledContentStyle {
    func makeBody(configuration: Configuration) -> some View {
        if TextSize.stacks {
            VStack(alignment: .leading, spacing: 6) {
                configuration.label
                configuration.content
                    .foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
        } else {
            LabeledContent(configuration).labeledContentStyle(.automatic)
        }
    }
}

/// A pop-up menu whose value follows the text size, which AppKit's own
/// doesn't. `value` is the title of what is chosen.
struct SizedPicker<Value: Hashable, Options: View>: View {
    let title: String
    @Binding var selection: Value
    let value: String
    @ViewBuilder let options: Options

    init(_ title: String, selection: Binding<Value>, value: String, @ViewBuilder options: () -> Options) {
        self.title = title
        _selection = selection
        self.value = value
        self.options = options()
    }

    var body: some View {
        Picker(selection: $selection) {
            options
        } label: {
            Text(title)
        } currentValueLabel: {
            Text(value).font(.control()).lineLimit(1)
        }
    }
}
