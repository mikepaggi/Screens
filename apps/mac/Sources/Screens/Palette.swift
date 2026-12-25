import AppKit
import SwiftUI

/// The app's few deliberate colors.
///
/// The system accent color is kept to a short list of places so that a person's
/// accent choice never makes the interface look like it is all one kind of thing:
///
/// - the selection outline on the canvas
/// - the active tool in the tool bar over the canvas
/// - the active breakpoint's title when all breakpoints are shown
/// - focus rings and default buttons, which AppKit draws
///
/// Everything else, such as layer icons and tabs, uses neutral label colors.
/// Components use a fixed purple, as in other design tools.
enum Palette {
    /// Purple for components and their instances. Each variant keeps at least
    /// 4:1 contrast against the sidebar and canvas backgrounds of its appearance
    /// (3:1 is the WCAG minimum for icons), and the Increase Contrast variants
    /// keep 5.8:1 or more.
    static let component = NSColor(name: "componentPurple") { appearance in
        switch appearance.bestMatch(from: [.aqua, .darkAqua, .accessibilityHighContrastAqua, .accessibilityHighContrastDarkAqua]) {
        case .darkAqua?: return NSColor(srgbRed: 0xA8 / 255, green: 0x79 / 255, blue: 0xFF / 255, alpha: 1)
        case .accessibilityHighContrastAqua?: return NSColor(srgbRed: 0x6A / 255, green: 0x1F / 255, blue: 0xD0 / 255, alpha: 1)
        case .accessibilityHighContrastDarkAqua?: return NSColor(srgbRed: 0xC4 / 255, green: 0xA3 / 255, blue: 0xFF / 255, alpha: 1)
        default: return NSColor(srgbRed: 0x8A / 255, green: 0x38 / 255, blue: 0xF5 / 255, alpha: 1)
        }
    }
}

extension Palette {
    /// Lines added and removed in git changes. Always beside a `+` or `−`
    /// sign, so color is never the only cue. Each keeps at least 4.5:1
    /// against the window background of its appearance.
    static let added = Color(nsColor: dynamic("gitAdded", light: (0x11, 0x6F, 0x2C), dark: (0x3F, 0xB9, 0x50)))
    static let removed = Color(nsColor: dynamic("gitRemoved", light: (0xB8, 0x1E, 0x29), dark: (0xFF, 0x7B, 0x72)))

    /// A layer that is different from the last commit, beside a pencil.
    static let changed = Color(nsColor: dynamic("gitChanged", light: (0x0B, 0x57, 0xD0), dark: (0x7C, 0xB0, 0xFF)))

    /// A section's note on the canvas, so that it isn't taken for a screen.
    /// Its text is the label color, at 8:1 or more.
    static let note = dynamic("note", light: (0xFF, 0xF3, 0xC4), dark: (0x45, 0x3C, 0x1C))

    /// The selected tab. Opaque, as AppKit picks black or white for its title
    /// from this color and leaves out what shows through a clear one. The
    /// title gets at least 7:1.
    static let tab = dynamic("tab", light: (0xCC, 0xCC, 0xCE), dark: (0x50, 0x50, 0x54))

    private static func dynamic(_ name: String, light: (Int, Int, Int), dark: (Int, Int, Int)) -> NSColor {
        func color(_ c: (Int, Int, Int)) -> NSColor {
            NSColor(srgbRed: CGFloat(c.0) / 255, green: CGFloat(c.1) / 255, blue: CGFloat(c.2) / 255, alpha: 1)
        }
        return NSColor(name: NSColor.Name(name)) { appearance in
            appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? color(dark) : color(light)
        }
    }
}

extension Color {
    static var component: Color { Color(nsColor: Palette.component) }
}

/// A row label whose icon keeps a fixed color instead of following the
/// system accent, as sidebar lists otherwise tint their icons.
struct NeutralLabel: View {
    let title: String
    let symbol: String
    /// The title with its styles, when it has any.
    var styled: AttributedString?
    /// A second, smaller line.
    var caption: String?
    var isComponent = false
    /// A darker icon, for the frames around the selected layer.
    var isStrong = false

    var body: some View {
        if TextSize.scale == 1 {
            Label { text } icon: { icon }
        } else {
            // A sidebar list keeps the space for an icon the same at any text
            // size, so a large one would run into the title.
            HStack(alignment: .firstTextBaseline, spacing: TextSize.panel(6)) {
                icon.font(.ui(upTo: 1.5)).frame(minWidth: TextSize.scaled(20, upTo: 1.5))
                text
            }
        }
    }

    private var text: some View {
        VStack(alignment: .leading, spacing: 0) {
            // A sidebar list makes the selected row bold, which is wider, so a
            // long name would wrap onto another line when it is picked.
            (styled.map { Text($0) } ?? Text(title)).fontWeight(.regular)
            if let caption { Text(caption).font(.ui(.caption1)).fontWeight(.regular).foregroundStyle(.secondary) }
        }
    }

    private var icon: some View {
        Image(systemName: symbol)
            // Not `.primary`, which is the accent color for a sidebar icon.
            .foregroundStyle(isComponent ? AnyShapeStyle(Color.component)
                : isStrong ? AnyShapeStyle(Color(nsColor: .labelColor)) : AnyShapeStyle(.secondary))
    }
}

/// Tabs at the top of the sidebar and inspector. A native segmented control,
/// so it keeps its keyboard and VoiceOver behavior, but the selected segment is
/// a neutral fill instead of the accent color, and titles follow the text size.
struct NeutralTabs<Tab: Hashable & Identifiable>: NSViewRepresentable {
    let label: String
    let tabs: [Tab]
    let title: (Tab) -> String
    /// A tooltip per tab, which VoiceOver also reads, such as a full summary.
    var help: (Tab) -> String? = { _ in nil }
    @Binding var selection: Tab
    /// Keeps the accent color, for a choice that isn't between panels.
    var accented = false

    func makeNSView(context: Context) -> NSSegmentedControl {
        let control = NSSegmentedControl(
            labels: tabs.map(title), trackingMode: .selectOne,
            target: context.coordinator, action: #selector(SegmentTarget.changed(_:)))
        control.segmentDistribution = .fillEqually
        // A neutral fill; Increase Contrast still adds AppKit's segment borders.
        if !accented { control.selectedSegmentBezelColor = Palette.tab }
        control.setAccessibilityLabel(label)
        size(control)
        control.setContentHuggingPriority(.defaultLow, for: .horizontal)
        return control
    }

    func updateNSView(_ control: NSSegmentedControl, context: Context) {
        context.coordinator.onSelect = { i in
            if tabs.indices.contains(i) { selection = tabs[i] }
        }
        size(control)
        // Titles can change, such as a count on a tab.
        for (i, tab) in tabs.enumerated() {
            let label = title(tab)
            if control.label(forSegment: i) != label { control.setLabel(label, forSegment: i) }
            control.setToolTip(help(tab), forSegment: i)
        }
        if let i = tabs.firstIndex(of: selection), control.selectedSegment != i {
            control.selectedSegment = i
        }
    }

    /// The control doesn't tell SwiftUI when its height changes.
    func sizeThatFits(_ proposal: ProposedViewSize, nsView control: NSSegmentedControl, context: Context) -> CGSize? {
        _ = TextSize.scale
        size(control)
        let own = control.intrinsicContentSize
        return CGSize(width: proposal.width ?? own.width, height: own.height)
    }

    /// Large text gets as much room for each title as it needs.
    private func size(_ control: NSSegmentedControl) {
        let scale = TextSize.scale
        control.controlSize = scale >= 1.5 ? .extraLarge : scale >= 1.3 ? .large : .regular
        control.font = .systemFont(ofSize: (NSFont.systemFontSize * min(scale, 1.5)).rounded())
        control.segmentDistribution = scale > 1 ? .fillProportionally : .fillEqually
    }

    func makeCoordinator() -> SegmentTarget { SegmentTarget() }
}

/// Receives a segmented control's action and passes on the chosen index.
final class SegmentTarget: NSObject {
    var onSelect: (Int) -> Void = { _ in }
    @objc func changed(_ sender: NSSegmentedControl) { onSelect(sender.selectedSegment) }
}
