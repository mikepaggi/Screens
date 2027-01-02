import Foundation

/// Part of a text as the canvas shows it.
struct SpanInfo: Decodable {
    let name: String
    /// Its words.
    let text: String
    let fontFamily: String?
    let fontWeight: Double?
    let fontStyle: String?
    let underline: Bool?
    let link: Bool?
}

/// What some words of a text can be made.
enum SpanKind: String, CaseIterable, Identifiable {
    case link, bold, italic, underlined
    var id: String { rawValue }

    var title: String { rawValue.capitalized }

    /// For a menu item about the words that are selected.
    var action: String {
        switch self {
        case .link: "Make Link"
        case .bold: "Bold"
        case .italic: "Italic"
        case .underlined: "Underline"
        }
    }

    var symbol: String {
        switch self {
        case .link: "link"
        case .bold: "bold"
        case .italic: "italic"
        case .underlined: "underline"
        }
    }

    /// With Command, while typing on the canvas.
    var key: String {
        switch self {
        case .link: "k"
        case .bold: "b"
        case .italic: "i"
        case .underlined: "u"
        }
    }

    /// The core's `span`. A link has a line, as color alone doesn't show one
    /// to everybody.
    var span: [String: Any] {
        switch self {
        case .link: ["link": true, "style": ["underline": true]]
        case .bold: ["style": ["fontWeight": 700]]
        case .italic: ["style": ["fontStyle": "italic"]]
        case .underlined: ["style": ["underline": true]]
        }
    }
}

/// Some words selected in a text's editor.
struct SelectedWords {
    let words: String
    /// Which of the places in the text that have them.
    let nth: Int

    /// Without the spaces around them. Nil when nothing is left.
    init?(_ range: NSRange, in text: String) {
        guard let range = Range(range, in: text) else { return nil }
        let words = text[range].trimmingCharacters(in: .whitespacesAndNewlines)
        guard !words.isEmpty, let start = text.range(of: words, range: range)?.lowerBound else { return nil }
        self.words = words
        var before = 0
        var from = text.startIndex
        // As the core counts them, which never overlap.
        while let found = text.range(of: words, options: .literal, range: from..<text.endIndex), found.lowerBound < start {
            before += 1
            from = found.upperBound
        }
        nth = before
    }
}

extension DocumentModel {
    private struct SpanReply: Decodable { let span: String }

    /// Gives words of a text a look, or makes them a link, in the language
    /// shown. Returns why it failed, or nil once it is saved.
    func addSpan(_ words: String, nth: Int = 0, as kind: SpanKind, to node: String) -> String? {
        let fields: [String: Any] = ["node": node, "words": words, "nth": nth, "span": kind.span, "stringsLocale": textLocale ?? NSNull()]
        guard let core, let request = command("add_span", fields) else { return "No screen is open" }
        do {
            _ = try core.call(request, as: SpanReply.self)
            reload()
            announce(kind == .link ? "“\(words)” is a link" : "“\(words)” is \(kind.rawValue)")
            return nil
        } catch {
            reload()
            return error.localizedDescription
        }
    }

    /// Takes a look away. Its words stay, like the rest of the text.
    func removeSpan(_ name: String, words: String, from node: String) {
        guard let request = command("remove_span", ["node": node, "name": name]) else { return }
        if apply(request, "spans.\(name)", on: node) { announce("“\(words)” is like the rest of the text") }
    }
}
