import SwiftUI

// The string behind a text. `Shared/Views/TextRow.swift` has the field that
// changes its words.

/// A button for the string behind a text, or to make one of plain text.
struct StringButton: View {
    let title: String
    @ObservedObject var model: DocumentModel
    let target: EditableText
    @State private var open = false

    var body: some View {
        if target.string != nil || (target.isOwn && !target.value.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty) {
            Button { open = true } label: {
                Image(systemName: target.string == nil ? "character.bubble" : "character.bubble.fill")
            }
            .buttonStyle(.borderless)
            .help(target.string.map { "String \($0.id)" } ?? "Make this a string, so it can be translated")
            .accessibilityLabel(target.string == nil ? "Make string from \(title)" : "String of \(title)")
            .popover(isPresented: $open) { StringPanel(title: title, model: model, target: target, open: $open) }
        }
    }
}

/// The string behind a text, or a name for a new one.
private struct StringPanel: View {
    let title: String
    @ObservedObject var model: DocumentModel
    let target: EditableText
    @Binding var open: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if let string = target.string {
                VStack(alignment: .leading, spacing: 4) {
                    Text("String").font(.ui(.caption1)).foregroundStyle(.secondary).accessibilityAddTraits(.isHeader)
                    Text(string.id).font(.ui(.body).monospaced()).textSelection(.enabled)
                }
                if target.locale != nil {
                    VStack(alignment: .leading, spacing: 4) {
                        Text(model.sourceLanguage).font(.ui(.caption1)).foregroundStyle(.secondary)
                        Text(string.text).textSelection(.enabled)
                    }
                }
                if let about = string.description { Text(about).foregroundStyle(.secondary) }
                Button("Use Plain Text Here") {
                    open = false
                    if model.set(target.field, string.text, on: target.node) { model.announce("Now plain text") }
                }
                .sizedButtons()
                Text("Plain text can’t be translated. The string stays in the project.")
                    .font(.ui(.caption1)).foregroundStyle(.secondary)
            } else {
                NewNameField(title: title, kind: "string", prompt: "settings_title",
                             hint: "Letters, digits and underscores, such as settings_title",
                             help: "Keep these words in the language file and refer to them here",
                             suggested: model.suggestedStringID(for: target.value),
                             create: { model.makeString(target, id: $0) }) { open = false }
                Text("Strings can be translated, and used in more than one place.")
                    .font(.ui(.caption1)).foregroundStyle(.secondary)
            }
        }
        // The inspector's form aligns its values to the right.
        .multilineTextAlignment(.leading)
        .fixedSize(horizontal: false, vertical: true)
        .padding(12)
        .followsTextSize()
        .frame(width: TextSize.panel(300, growth: 0.6), alignment: .leading)
    }
}
