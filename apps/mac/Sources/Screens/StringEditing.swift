import SwiftUI

// Editing words that are kept in the project's string files. A layer refers to
// a string by id, so typing changes the string, in the language shown and
// everywhere it is used, and never puts plain text over the reference.

/// A string and its translation into the language shown, from `strings`.
struct StringInfo: Decodable, Equatable {
    let id: String
    /// The source text as stored, with placeholders such as `{name}`.
    let text: String
    let description: String?
    let translation: String?
    /// The wider language the translation is from, such as `pt` for `pt-BR`.
    let from: String?
    /// "untranslated", or "stale" when the source text changed since.
    let todo: String?
    /// How many places in the design refer to it.
    let uses: Int
}

struct StringsReply: Decodable { let strings: [StringInfo] }

/// What a text field of a layer edits: its own plain text, or a string in one
/// language. Kept from when the editing starts, so that a change saved late
/// goes where it was meant, whatever is shown by then.
struct EditableText {
    let node: String
    let field: String
    let string: StringInfo?
    /// The language the words are in; nil is the source.
    let locale: String?
    /// The words as stored; empty when there is no translation.
    let value: String
    /// Whether the layer has words of its own, not a component's default.
    let isOwn: Bool

    /// Changes when the field edits something else.
    var id: String { [node, field, string?.id ?? "", locale ?? ""].joined(separator: "/") }
    /// The words shown: the source's where there is no translation.
    var shown: String { value.isEmpty ? string?.text ?? "" : value }
    /// Whether this language itself has the translation.
    var hasTranslation: Bool { string?.translation != nil && string?.from == nil }
}

extension DocumentModel {
    /// The language typing changes. The test languages are made from the
    /// source, so there it is the source; nil.
    var textLocale: String? {
        [testLocale, rightToLeftTestLocale].contains(viewLocale) ? nil : viewLocale
    }

    func loadStrings() {
        let list = (try? core?.call(["cmd": "strings", "locale": textLocale ?? NSNull()], as: StringsReply.self))?.strings ?? []
        strings = Dictionary(list.map { ($0.id, $0) }) { first, _ in first }
    }

    /// The string a stored text refers to, when it is one that exists.
    private func string(in text: String?) -> StringInfo? {
        guard let text, text.hasPrefix("{strings."), text.hasSuffix("}") else { return nil }
        return strings[String(text.dropFirst("{strings.".count).dropLast())]
    }

    /// What `field` of a layer edits. `inherited` is what it shows without a
    /// value of its own, such as a prop's default.
    func editableText(_ field: String, of node: String, inherited: String? = nil) -> EditableText {
        let own = sources[node]?[field]?.string
        if let string = string(in: own) {
            let value = textLocale == nil ? string.text : string.translation ?? ""
            return EditableText(node: node, field: field, string: string, locale: textLocale, value: value, isOwn: true)
        }
        // A component's words are shown but not changed from an instance.
        let value = own ?? string(in: inherited)?.text ?? inherited ?? ""
        return EditableText(node: node, field: field, string: nil, locale: nil, value: value, isOwn: own != nil)
    }

    /// Saves typed words where they belong, as one undo step. An emptied
    /// translation is removed, which shows the source text again.
    @discardableResult
    func save(_ text: String, to target: EditableText) -> Bool {
        guard let string = target.string else {
            let cleared = text.isEmpty && target.field.hasPrefix("a11y.")
            return set(target.field, cleared ? nil : text, on: target.node)
        }
        guard let words = words(text, for: target) else {
            endPreview()
            return false
        }
        return apply(["cmd": "set_strings", "strings": [string.id: words], "locale": target.locale ?? NSNull()],
                     target.field, on: target.node)
    }

    /// Shows typed words before they are saved; nil goes back to the saved ones.
    func preview(_ text: String?, in target: EditableText) {
        guard let text else { return endPreview() }
        guard let string = target.string else { return preview(target.field, text, on: target.node) }
        guard let words = words(text, for: target) else { return endPreview() }
        preview(["strings": [string.id: words], "stringsLocale": target.locale ?? NSNull()], target.field, on: target.node)
    }

    /// What to store: null to remove a translation, nil for nothing to do.
    private func words(_ text: String, for target: EditableText) -> Any? {
        guard target.locale != nil, text.isEmpty else { return text }
        return target.hasTranslation ? NSNull() : nil
    }

    /// Moves a layer's plain text into the string file and refers to it, as
    /// one undo step. Returns why it failed, or nil once it is saved.
    func makeString(_ target: EditableText, id: String) -> String? {
        let string = ["node": target.node, "field": target.field, "id": id]
        guard let core, let request = command("extract_strings", ["strings": [string]]) else { return "No screen is open" }
        do {
            try core.call(request)
            // The first string adds a language to the project.
            refreshProject()
            reload()
            announce("Created string \(id)")
            return nil
        } catch {
            reload()
            return error.localizedDescription
        }
    }

    /// An id for a text: the string's that has the same words, or else one made
    /// from its first words that no other string has.
    func suggestedStringID(for text: String) -> String {
        if let same = strings.values.filter({ $0.text == text }).map(\.id).min() { return same }
        let latin = text.applyingTransform(.toLatin, reverse: false)?.applyingTransform(.stripDiacritics, reverse: false) ?? text
        let words = latin.lowercased().split { !($0.isASCII && ($0.isLetter || $0.isNumber)) }.prefix(4)
        let base = words.isEmpty ? "text" : words.joined(separator: "_")
        return ([base] + (2...99).map { "\(base)_\($0)" }).first { strings[$0] == nil } ?? base
    }
}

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
