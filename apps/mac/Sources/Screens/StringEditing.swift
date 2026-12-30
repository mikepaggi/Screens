import SwiftUI

// Editing words that are kept in the project's string files. A layer refers to
// a string by id, so typing changes the string, in the language shown and
// everywhere it is used, and never puts plain text over the reference.

/// A layer's text in the inspector, with a button for the string behind it, or
/// to make one, and what needs knowing about its translation.
struct TextRow: View {
    let title: String
    @ObservedObject var model: DocumentModel
    let target: EditableText
    var prompt: String?
    /// Whether the canvas shows it as it is typed.
    var previews = true

    @State private var open = false

    /// Says which language is being typed, when there is a choice.
    private var label: String {
        guard target.string != nil, model.viewLocale != nil else { return title }
        return "\(title) (\(target.locale.map(languageName) ?? model.sourceLanguage))"
    }

    var body: some View {
        LabeledContent(label) {
            HStack(spacing: 6) {
                CommitField(title: label, value: target.value, prompt: target.value.isEmpty ? target.string?.text ?? prompt : prompt,
                            preview: previews ? { [model, target] in model.preview($0, in: target) } : nil) { [model, target] in
                    model.save($0, to: target)
                }
                .labelsHidden()
                .id(target.id)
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
        if let string = target.string { notes(string) }
    }

    @ViewBuilder private func notes(_ string: StringInfo) -> some View {
        if string.todo == "untranslated" {
            note("Not translated yet, so it shows the \(model.sourceLanguage).")
        } else if string.todo == "stale" {
            note("The \(model.sourceLanguage) changed since this was translated. It is now “\(string.text)”.")
            Button("Translation Is Still Right") { model.save(target.value, to: target) }
                .sizedButtons()
                .help("Keep the translation for the new text")
        } else if let from = string.from {
            note("From \(languageName(from)). Typing makes one for \(languageName(target.locale ?? from)).")
        }
        if string.uses > 1 { note("Used in \(string.uses) places. Changing it changes them all.") }
    }

    private func note(_ text: String) -> some View {
        Text(text).font(.ui(.caption1)).foregroundStyle(.secondary)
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
