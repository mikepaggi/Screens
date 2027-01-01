import SwiftUI

/// The font family, weight and italic of a text layer. `Shared/FontsModel.swift`
/// says what there is to choose.
struct FontPickers: View {
    @ObservedObject var model: DocumentModel
    let node: DocNode
    /// The layer as its file has it, by field.
    let source: JSONValue
    /// The part of the text they are for, which has no family of its own.
    var span: String?

    var body: some View {
        if span == nil {
            picker(model.familyChoice(of: node, source))
                .help("Fonts installed on this Mac may be missing on other computers. Fonts in the project’s assets folder go with it.")
        }
        picker(model.weightChoice(of: node, source, span: span))
        Toggle("Italic", isOn: Binding(
            get: { model.isItalic(node, source, span: span) },
            set: { model.setItalic($0, node, span: span) }))
        if let note = model.fontNote(node, span: span) {
            Text(note).font(.ui(.caption1)).foregroundStyle(.secondary)
        }
    }

    private func picker(_ choice: FontChoice) -> some View {
        SizedPicker(choice.title, selection: Binding(get: { choice.chosen }, set: { new in
            guard new != choice.chosen else { return }
            model.set(choice.field, choice.saves(new), on: node.id)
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
        .accessibilityLabel(choice.title)
    }

    private func options(_ group: FontChoice.Group) -> some View {
        ForEach(group.options, id: \.value) { Text($0.name).tag($0.value) }
    }
}
