import SwiftUI

// The rows of the sidebar's lists. Each app adds what its rows do: its menu,
// and what can be done with VoiceOver. The arrow that closes a row is before its
// name, and rows without one keep its room, so names line up.

extension View {
    /// Makes a list row one text to VoiceOver: its name, then details such as
    /// "level 2" or "expanded". They are one label because VoiceOver reads only
    /// the value of a text that has both, and would leave out the name.
    func spokenRow(_ name: String, _ details: String?...) -> some View {
        accessibilityElement(children: .ignore)
            .accessibilityLabel(([name] + details.compactMap { $0 }.filter { !$0.isEmpty }).joined(separator: ", "))
            #if os(macOS)
            // Without a role of its own, VoiceOver can't say what the row is.
            .accessibilityAddTraits(.isStaticText)
            // Without a value, the label is given as one.
            .accessibilityValue("")
            #endif
    }
}

extension View {
    /// The quieter words of a row.
    func rowDetail() -> some View { modifier(RowDetail()) }
}

private struct RowDetail: ViewModifier {
    #if os(macOS)
    func body(content: Content) -> some View { content.foregroundStyle(.secondary) }
    #else
    @Environment(\.backgroundProminence) private var prominence

    /// White on the row that has the keyboard, where iPadOS's own is hard to see on the accent color.
    func body(content: Content) -> some View {
        content.foregroundStyle(prominence == .increased ? AnyShapeStyle(.white) : AnyShapeStyle(.secondary))
    }
    #endif
}

/// A row's symbol and name.
struct RowLabel: View {
    let title: String
    let symbol: String
    /// The title with its styles, when it has any.
    var styled: AttributedString?
    /// A second, smaller line.
    var caption: String?
    var isComponent = false
    /// A darker icon, for the frames around the selected layer.
    var isStrong = false

    #if os(macOS)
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

    /// Keeps a fixed color instead of following the system accent, as sidebar
    /// lists otherwise tint their icons.
    private var icon: some View {
        Image(systemName: symbol)
            // Not `.primary`, which is the accent color for a sidebar icon.
            .foregroundStyle(isComponent ? AnyShapeStyle(Color.component)
                : isStrong ? AnyShapeStyle(Color(nsColor: .labelColor)) : AnyShapeStyle(.secondary))
    }
    #else
    var body: some View {
        Label {
            VStack(alignment: .leading) {
                Text(title)
                if let caption { Text(caption).font(.ui(.caption1)).rowDetail() }
            }
        } icon: {
            if isComponent { ComponentIcon() } else { Image(systemName: symbol) }
        }
    }
    #endif
}

/// The arrow that closes and opens a section, or a layer with layers in it.
struct FoldButton: View {
    let isOpen: Bool
    let toggle: () -> Void

    #if os(macOS)
    static var width: CGFloat { TextSize.panel(14, growth: 0.5) }
    #else
    static let width: CGFloat = 20
    #endif

    var body: some View {
        #if os(macOS)
        Button(action: toggle) {
            Image(systemName: "chevron.right")
                .font(.ui(.caption2).bold())
                .rotationEffect(.degrees(isOpen ? 90 : 0))
                .frame(width: Self.width, height: TextSize.scaled(20))
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        #else
        Button(isOpen ? "Collapse" : "Expand", systemImage: isOpen ? "chevron.down" : "chevron.right", action: toggle)
            .labelStyle(.iconOnly)
            .buttonStyle(.borderless)
            .foregroundStyle(.secondary)
            // Room for a finger, which reaches past what it takes up in the row.
            .frame(width: 44)
            .padding(.horizontal, (Self.width - 44) / 2)
        #endif
    }
}

/// Marks a row for something changed outside the app, at its trailing edge.
struct OutsideBadge: View {
    let state: LayerState?

    var body: some View {
        if let state {
            Spacer(minLength: 4)
            Image(systemName: "\(state.symbol).circle.fill")
                #if os(macOS)
                .foregroundStyle(state.color)
                .help(Self.spoken(state)?.capitalized ?? "")
                #endif
        }
    }

    static func spoken(_ state: LayerState?) -> String? { state.map { "\($0.rawValue) outside the app" } }
}

/// A section: its name, and an arrow that closes it.
struct SectionLabel: View {
    let section: ProjectInfo.SectionInfo
    let isOpen: Bool
    let toggle: () -> Void

    var body: some View {
        row
            .spokenRow(section.name, "section", counted(section.screens.count, "screen"), isOpen ? "expanded" : "collapsed")
            .accessibilityActions { Button(isOpen ? "Collapse" : "Expand", action: toggle) }
    }

    @ViewBuilder private var row: some View {
        let label = RowLabel(title: section.name, symbol: "rectangle.3.group")
        #if os(macOS)
        HStack(alignment: TextSize.scale > 1 ? .firstTextBaseline : .center, spacing: 4) {
            FoldButton(isOpen: isOpen, toggle: toggle).foregroundStyle(.secondary)
            label
        }
        #else
        HStack(spacing: 4) {
            FoldButton(isOpen: isOpen, toggle: toggle)
            label
        }
        #endif
    }
}

/// A section's note.
struct NoteLabel: View {
    let note: ProjectInfo.SectionInfo.Note
    let section: String

    var body: some View {
        let text = NoteText.of(note.text)
        #if os(macOS)
        let label = RowLabel(title: text.spoken, symbol: "note.text", styled: text.styled).help(text.spoken)
        #else
        let label = RowLabel(title: text.spoken, symbol: "note.text")
        #endif
        label
            .lineLimit(3)
            .spokenRow(text.spoken, "note")
            .accessibilityHint("In \(section)")
    }
}

extension View {
    /// What VoiceOver reads for a layer. `inside` is the name of the frame it is in.
    func spokenLayer(_ node: DocNode, level: Int, isOpen: Bool, inside: String?, changed: LayerState?) -> some View {
        spokenRow(node.displayName, "level \(level)", node.listedChildren.isEmpty ? nil : isOpen ? "expanded" : "collapsed",
                  node.unfilled?.lowercased(), OutsideBadge.spoken(changed))
            // A hint, so it comes last and people can turn it off.
            .accessibilityHint(inside.map { "In \($0)" } ?? "")
    }
}
