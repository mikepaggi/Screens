import SwiftUI

// Parts of a text layer with a look of their own, and links in it. The core
// keeps the marks in the text and each look in the layer's `spans`.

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

/// The parts of a text that look different, in the inspector.
struct SpansSection: View {
    @ObservedObject var model: DocumentModel
    let node: DocNode
    /// The layer as its file has it, by field.
    let source: JSONValue
    /// The inspector's picker for a field that takes a token.
    let token: (_ title: String, _ field: String, _ type: String) -> AnyView

    @State private var adding = false

    /// In the order of the text, then those that nothing in it is marked with.
    private var names: [String] {
        let all = source["spans"]?.object ?? [:]
        var names: [String] = []
        for name in (node.text?.spans ?? []).map(\.name) + all.keys.sorted() where all[name] != nil && !names.contains(name) {
            names.append(name)
        }
        return names
    }

    var body: some View {
        Section("Links and styles") {
            ForEach(names, id: \.self) { name in
                SpanRow(model: model, node: node, source: source, name: name, token: token)
            }
            Button("Style Some of the Text…") { adding = true }
                .sizedButtons()
                .help("Make words in this text a link, bold, italic or underlined")
                .popover(isPresented: $adding) { AddSpanPanel(model: model, node: node.id, open: $adding) }
        }
    }
}

private struct SpanRow: View {
    @ObservedObject var model: DocumentModel
    let node: DocNode
    let source: JSONValue
    let name: String
    let token: (_ title: String, _ field: String, _ type: String) -> AnyView

    @State private var open = false

    private var path: String { "spans.\(name)" }
    private var shown: SpanInfo? { node.text?.spans?.first { $0.name == name } }
    private var words: String { shown?.text ?? name }

    /// Says what it is without opening it.
    private var summary: String {
        guard let shown else { return "Not in the text" }
        return shown.link == true ? "Link" : "Style"
    }

    @ViewBuilder var body: some View {
        // A disclosure group in a form can't be opened with the keyboard or
        // VoiceOver, so this is a button.
        Button { open.toggle() } label: {
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Image(systemName: "chevron.right")
                    .font(.ui(.caption1).weight(.semibold))
                    .foregroundStyle(.secondary)
                    .rotationEffect(.degrees(open ? 90 : 0))
                Text(words).lineLimit(2)
                Spacer(minLength: 8)
                Text(summary).foregroundStyle(.secondary)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel("\(words), \(summary)")
        .accessibilityValue(open ? "Expanded" : "Collapsed")
        if open {
            toggle("Link", "\(path).link", on: shown?.link ?? source["\(path).link"]?.bool ?? false)
            token("Style", "\(path).style.typography", "typography")
            FontPickers(model: model, node: node, source: source, span: name)
            toggle("Underline", "\(path).style.underline", on: shown?.underline ?? source["\(path).style.underline"]?.bool ?? false)
            token("Color", "\(path).style.color", "color")
            Button("Remove") { model.removeSpan(name, words: words, from: node.id) }
                .sizedButtons()
                .accessibilityLabel("Remove the style of \(words)")
                .help("The words stay, and look like the rest of the text")
        }
    }

    private func toggle(_ title: String, _ field: String, on: Bool) -> some View {
        Toggle(title, isOn: Binding(get: { on }, set: { model.set(field, $0, on: node.id) }))
    }
}

/// Which words to change, and what to make them.
private struct AddSpanPanel: View {
    @ObservedObject var model: DocumentModel
    let node: String
    @Binding var open: Bool

    @State private var words = ""
    @State private var kind = SpanKind.link
    @State private var problem: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Style some of the text").font(.ui(.caption1)).foregroundStyle(.secondary).accessibilityAddTraits(.isHeader)
            TextField("Words", text: $words, prompt: Text("Words in the text"))
                .labelsHidden()
                .textFieldStyle(.roundedBorder)
                .accessibilityLabel("Words to style")
                .accessibilityHint("As they are written in the text")
                .onChange(of: words) { problem = nil }
                .onSubmit(add)
            HStack {
                SizedPicker("Make them", selection: $kind, value: kind.title) {
                    ForEach(SpanKind.allCases) { Text($0.title).tag($0) }
                }
                Button("Add", action: add)
                    .sizedButtons()
                    .disabled(words.trimmingCharacters(in: .whitespaces).isEmpty)
            }
            if let problem {
                Label(problem, systemImage: "exclamationmark.triangle")
                    .font(.ui(.caption1))
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityLabel("Not added: \(problem)")
            }
            Text("You can also select words while typing on the canvas, then press ⌘K, ⌘B, ⌘I or ⌘U.")
                .font(.ui(.caption1)).foregroundStyle(.secondary)
                .accessibilityLabel("You can also select words while typing on the canvas, then press Command K for a link, B for bold, I for italic or U for underline.")
        }
        .multilineTextAlignment(.leading)
        .fixedSize(horizontal: false, vertical: true)
        .padding(12)
        .followsTextSize()
        .frame(width: TextSize.panel(300, growth: 0.6), alignment: .leading)
    }

    private func add() {
        let words = words.trimmingCharacters(in: .whitespaces)
        guard !words.isEmpty else { return }
        if let reason = model.addSpan(words, as: kind, to: node) {
            problem = reason
            postAnnouncement("Not added. \(reason)")
        } else {
            open = false
        }
    }
}
