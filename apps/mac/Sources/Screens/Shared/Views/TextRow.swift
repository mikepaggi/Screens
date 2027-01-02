import SwiftUI

// Editing words that are kept in the project's string files. A layer refers to
// a string by id, so typing changes the string, in the language shown and
// everywhere it is used, and never puts plain text over the reference.

/// A layer's text in the inspector, and what needs knowing about its translation.
/// A button beside it has the string behind it, or makes one.
struct TextRow: View {
    let title: String
    @ObservedObject var model: DocumentModel
    let target: EditableText
    var prompt: String?
    /// Whether the canvas shows it as it is typed.
    var previews = true

    /// Says which language is being typed, when there is a choice.
    private var label: String {
        guard target.string != nil, model.viewLocale != nil else { return title }
        return "\(title) (\(target.locale.map(languageName) ?? model.sourceLanguage))"
    }

    var body: some View {
        #if os(macOS)
        LabeledContent(label) {
            HStack(spacing: 6) {
                field.labelsHidden()
                StringButton(title: title, model: model, target: target)
            }
        }
        notes
        #else
        VStack(alignment: .leading, spacing: 4) {
            note(label).accessibilityHidden(true)
            HStack(spacing: 4) {
                field.frame(minHeight: 32)
                StringButton(title: title, model: model, target: target)
            }
            notes
        }
        #endif
    }

    private var field: some View {
        #if os(macOS)
        let wraps = false
        #else
        let wraps = true
        #endif
        return CommitField(title: label, value: target.value, prompt: target.value.isEmpty ? target.string?.text ?? prompt : prompt,
                           preview: previews ? { [model, target] in model.preview($0, in: target) } : nil, wraps: wraps) { [model, target] in
            model.save($0, to: target)
        }
        .id(target.id)
    }

    @ViewBuilder private var notes: some View {
        if let string = target.string {
            if string.todo == "untranslated" {
                note("Not translated yet, so it shows the \(model.sourceLanguage).")
            } else if string.todo == "stale" {
                note("The \(model.sourceLanguage) changed since this was translated. It is now “\(string.text)”.")
                Button("Translation Is Still Right") { model.save(target.value, to: target) }
                    .sizedButtons()
                    .help("Keeps the translation for the new text")
            } else if let from = string.from {
                note("From \(languageName(from)). Typing makes one for \(languageName(target.locale ?? from)).")
            }
            if string.uses > 1 { note("Used in \(string.uses) places. Changing it changes them all.") }
        }
    }

    private func note(_ text: String) -> some View {
        Text(text).font(.ui(.caption1)).foregroundStyle(.secondary)
    }
}
