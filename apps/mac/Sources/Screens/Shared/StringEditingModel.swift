import Foundation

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
struct EditableText: Identifiable {
    let node: String
    let field: String
    let string: StringInfo?
    /// The language the words are in; nil is the source.
    let locale: String?
    /// The words as stored; empty when there is no translation.
    let value: String
    /// Whether the layer has words of its own, not a component's default.
    let isOwn: Bool
    /// Where the layer is.
    let place: DocumentModel.EditPlace?

    /// Changes when the field edits something else.
    var id: String { [place?.screen ?? "", place?.breakpoint ?? "", place?.state ?? "", node, field, string?.id ?? "", locale ?? ""].joined(separator: "/") }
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
            return EditableText(node: node, field: field, string: string, locale: textLocale, value: value, isOwn: true, place: editPlace)
        }
        // A component's words are shown but not changed from an instance.
        let value = own ?? string(in: inherited)?.text ?? inherited ?? ""
        return EditableText(node: node, field: field, string: nil, locale: nil, value: value, isOwn: own != nil, place: editPlace)
    }

    /// Saves typed words where they belong, as one undo step. An emptied
    /// translation is removed, which shows the source text again.
    @discardableResult
    func save(_ text: String, to target: EditableText) -> Bool {
        guard let string = target.string else {
            let cleared = text.isEmpty && target.field.hasPrefix("a11y.")
            return set(target.field, cleared ? nil : text, on: target.node, at: target.place)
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
    func makeString(_ target: EditableText, id: String, fromSheet: Bool = false) -> String? {
        let string = ["node": target.node, "field": target.field, "id": id]
        guard let core, let request = command("extract_strings", ["strings": [string]]) else { return "No screen is open" }
        do {
            try core.call(request)
            // The first string adds a language to the project.
            refreshProject()
            reload()
            announce("Created string \(id)", afterSheet: fromSheet)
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
