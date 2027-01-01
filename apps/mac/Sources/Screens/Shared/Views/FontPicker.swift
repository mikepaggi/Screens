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
