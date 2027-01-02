import SwiftUI

// Parts of a text layer with a look of their own, and links in it. The core
// keeps the marks in the text and each look in the layer's `spans`.

/// The parts of a text that look different, in the inspectors of both apps.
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
                #if os(macOS)
                .sizedButtons()
                .help("Make words in this text a link, bold, italic or underlined")
                .popover(isPresented: $adding) { AddSpanPanel(model: model, node: node.id, open: $adding) }
                #else
                .accessibilityHint("Makes words in this text a link, bold, italic or underlined")
                // The keyboard would leave a popover too little room.
                .sheet(isPresented: $adding) { AddSpanPanel(model: model, node: node.id, open: $adding) }
                #endif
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
            #if !os(macOS)
            // The rows of tokens say it themselves.
            if let refusal = model.inspectorRefusal, refusal.node == node.id, refusal.field.hasPrefix("\(path)."),
               !["typography", "color"].contains(where: { refusal.field == "\(path).style.\($0)" }) { RefusalLabel(refusal: refusal) }
            #endif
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

    private var isBlank: Bool { words.trimmingCharacters(in: .whitespaces).isEmpty }

    var body: some View {
        #if os(macOS)
        VStack(alignment: .leading, spacing: 8) {
            Text("Style some of the text").font(.ui(.caption1)).foregroundStyle(.secondary).accessibilityAddTraits(.isHeader)
            field
                .labelsHidden()
                .textFieldStyle(.roundedBorder)
                .accessibilityLabel("Words to style")
            HStack {
                kinds
                Button("Add", action: add)
                    .sizedButtons()
                    .disabled(isBlank)
            }
            if let problem {
                Label(problem, systemImage: "exclamationmark.triangle")
                    .font(.ui(.caption1))
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityLabel("Not added: \(problem)")
            }
            tip.font(.ui(.caption1)).foregroundStyle(.secondary)
        }
        .multilineTextAlignment(.leading)
        .fixedSize(horizontal: false, vertical: true)
        .padding(12)
        .followsTextSize()
        .frame(width: TextSize.panel(300, growth: 0.6), alignment: .leading)
        #else
        FormSheet(title: "Style Some of the Text", action: "Add", isReady: !isBlank, width: 300, save: add) {
            Section {
                NamedField("Words to style") {
                    field.autocorrectionDisabled().textInputAutocapitalization(.never).submitLabel(.done)
                }
                kinds
                if let problem { SheetProblem(problem).accessibilityLabel("Not added: \(problem)") }
            } footer: {
                tip
            }
        }
        #endif
    }

    private var field: some View {
        TextField("Words", text: $words, prompt: Text("Words in the text"))
            .accessibilityHint("As they are written in the text")
            .onChange(of: words) { problem = nil }
            .onSubmit(add)
    }

    private var kinds: some View {
        SizedPicker("Make them", selection: $kind, value: kind.title) {
            ForEach(SpanKind.allCases) { Text($0.title).tag($0) }
        }
    }

    private var tip: some View {
        #if os(macOS)
        let keys = "press"
        #else
        let keys = "choose a style over the canvas, or press"
        #endif
        return Text("You can also select words while typing on the canvas, then \(keys) ⌘K, ⌘B, ⌘I or ⌘U.")
            .accessibilityLabel("You can also select words while typing on the canvas, then \(keys) Command K for a link, B for bold, I for italic or U for underline.")
    }

    private func add() {
        let words = words.trimmingCharacters(in: .whitespaces)
        guard !words.isEmpty else { return }
        if let reason = model.addSpan(words, as: kind, to: node) {
            problem = reason
            model.announce("Not added. \(reason)")
        } else {
            open = false
        }
    }
}
