import SwiftUI

/// The Layer menu's Spacing, in both apps: everything the handles on the canvas do,
/// without dragging.
struct SpacingMenu: View {
    static let title = "Spacing"
    static let symbol = "arrow.up.and.line.horizontal.and.arrow.down"
    /// What it has, in groups.
    static let items: [[(field: SpacingField, up: Bool)]] = [[(.gap, true), (.gap, false)], [(.padding, true), (.padding, false)]]
        + [SpacingField.sides.flatMap { [($0, true), ($0, false)] }]

    static func title(_ field: SpacingField, up: Bool) -> String {
        "\(up ? "Increase" : "Decrease") \(SpacingField.sides.contains(field) ? "\(field.key.capitalized) Padding" : field.title)"
    }

    @ObservedObject var model: DocumentModel
    let id: String?
    /// Only the menu bar's has the keys.
    var hasKeys = false
    let step: (_ field: SpacingField, _ up: Bool) -> Void

    var body: some View {
        Menu {
            ForEach(Self.items.indices, id: \.self) { group in
                Section {
                    ForEach(Self.items[group].indices, id: \.self) { i in
                        let item = Self.items[group][i]
                        Button(Self.title(item.field, up: item.up)) { step(item.field, item.up) }
                            .keyboardShortcut(hasKeys ? Self.key(item.field, up: item.up) : nil)
                    }
                }
            }
        } label: {
            // Menu bar items beside it have no symbols.
            if hasKeys { Text(Self.title) } else { Label(Self.title, systemImage: Self.symbol) }
        }
        .disabled(!model.hasLayout(id))
    }

    private static func key(_ field: SpacingField, up: Bool) -> KeyboardShortcut? {
        let arrow: KeyEquivalent = up ? .upArrow : .downArrow
        return switch field {
        case .gap: KeyboardShortcut(arrow, modifiers: [.command, .option])
        case .padding: KeyboardShortcut(arrow, modifiers: [.command, .option, .shift])
        default: nil
        }
    }
}
