import SwiftUI

/// A sheet with a few fields, a button to cancel and one that saves. Each app
/// says what it is in its own way: the Mac over the first fields (`SheetHeading`),
/// and the iPad in the bar with the buttons.
struct FormSheet<Fields: View>: View {
    let title: String
    /// What the button that saves says.
    let action: String
    let isReady: Bool
    /// Its width on the Mac. The iPad's sheets have one size.
    let width: CGFloat
    let save: () -> Void
    @ViewBuilder let fields: Fields
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        #if os(macOS)
        Form { fields }
            .formStyle(.grouped)
            .followsTextSize()
            .frame(width: TextSize.panel(width, growth: 0.6))
            .sheetName(title)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() }.sizedButtons() }
                ToolbarItem(placement: .confirmationAction) {
                    Button(action, action: save).sizedButtons(prominent: true).disabled(!isReady)
                }
            }
        #else
        NavigationStack {
            Form { fields }
                .navigationTitle(title)
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                    ToolbarItem(placement: .confirmationAction) { Button(action, action: save).disabled(!isReady) }
                }
        }
        // As on the Mac, a tap outside doesn’t throw away what was typed.
        .interactiveDismissDisabled()
        #endif
    }
}

/// The sheet's title over its first fields. The iPad has it in the bar.
struct SheetHeading: View {
    let title: String

    init(_ title: String) { self.title = title }

    var body: some View {
        #if os(macOS)
        Text(title)
        #endif
    }
}

/// A text field with its name. A form on the Mac puts that beside the field. On
/// iPad it would be only the placeholder, gone once there is text, so it goes above.
struct NamedField<Field: View>: View {
    let title: String
    @ViewBuilder let field: Field

    init(_ title: String, @ViewBuilder field: () -> Field) {
        self.title = title
        self.field = field()
    }

    var body: some View {
        #if os(macOS)
        field
        #else
        VStack(alignment: .leading, spacing: 4) {
            Text(title).font(.ui(.caption1)).foregroundStyle(.secondary).accessibilityHidden(true)
            field.accessibilityLabel(title).frame(minHeight: 32)
        }
        #endif
    }
}

/// Why what was typed can't be saved.
struct SheetProblem: View {
    let text: String

    init(_ text: String) { self.text = text }

    var body: some View {
        #if os(macOS)
        Text(text).font(.ui(.caption1)).foregroundStyle(.red).fixedSize(horizontal: false, vertical: true)
        #else
        // Small red text has too little contrast in light appearance.
        Label(text, systemImage: "exclamationmark.triangle").font(.ui(.subheadline))
        #endif
    }
}
