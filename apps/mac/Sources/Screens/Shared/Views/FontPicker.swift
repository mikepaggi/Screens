import SwiftUI

/// Chooses a text layer's font, or its weight.
struct FontPicker: View {
    let model: DocumentModel
    let choice: FontChoice
    let node: String

    var body: some View {
        SizedPicker(choice.title, selection: Binding(get: { choice.chosen }, set: { new in
            guard new != choice.chosen else { return }
            model.set(choice.field, choice.saves(new), on: node)
        }), value: choice.shown) {
            ForEach(Array(choice.groups.enumerated()), id: \.offset) { i, group in
                if let title = group.title {
                    Section(title) { options(group) }
                } else if i == 0 {
                    options(group)
                } else {
                    Section { options(group) }
                }
            }
        }
        #if os(macOS)
        // On iPadOS it would take the place of what is chosen too.
        .accessibilityLabel(choice.title)
        #endif
    }

    private func options(_ group: FontChoice.Group) -> some View {
        ForEach(group.options, id: \.value) { Text($0.name).tag($0.value) }
    }
}

/// The font family, weight and italic of a text layer. `Shared/FontsModel.swift`
/// says what there is to choose, and `Shared/Views/FontPicker.swift` shows it.
struct FontPickers: View {
    @ObservedObject var model: DocumentModel
    let node: DocNode
    /// The layer as its file has it, by field.
    let source: JSONValue
    /// The part of the text they are for, which has no family of its own.
    var span: String?

    var body: some View {
        if span == nil {
            FontPicker(model: model, choice: model.familyChoice(of: node, source), node: node.id)
                .help("Fonts installed on this Mac may be missing on other computers. Fonts in the project’s assets folder go with it.")
        }
        FontPicker(model: model, choice: model.weightChoice(of: node, source, span: span), node: node.id)
        Toggle("Italic", isOn: Binding(
            get: { model.isItalic(node, source, span: span) },
            set: { model.setItalic($0, node, span: span) }))
        if let note = model.fontNote(node, span: span) {
            Text(note).font(.ui(.caption1)).foregroundStyle(.secondary)
        }
    }
}
