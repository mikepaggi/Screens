import SwiftUI

/// The field that a token is being chosen for.
struct TokenChoice: Equatable {
    let title: String
    let field: String
    let type: String
    let node: String
    /// Where the choice goes, whatever is shown by the time it is saved.
    let place: DocumentModel.EditPlace?
}

/// Picks a design token for a field, or a raw value, as the Mac app's does. It is
/// a page of the inspector. A popover beside the keyboard is resized without end,
/// and it closes when the row it is from scrolls off.
struct TokenPicker: View {
    @ObservedObject var model: DocumentModel
    let choice: TokenChoice
    let close: () -> Void

    @State private var query = ""
    /// Also list tokens of this type that are scoped to other fields.
    @State private var showOther = false
    @AppStorage("colorFormat") private var format: ColorFormat = .authored
    @StateObject private var draft = RawDraft()
    @Environment(\.dynamicTypeSize) private var textSize
    @AccessibilityFocusState private var isTitleFocused: Bool

    private var title: String { choice.title }
    private var field: String { choice.field }
    private var type: String { choice.type }
    private var node: String { choice.node }
    private var place: DocumentModel.EditPlace? { choice.place }

    private var kind: String { model.sources[node]?["type"]?.string ?? "" }
    private var current: JSONValue? { model.sources[node]?[field] }
    private var tokens: [TokenInfo] { model.tokens(for: field, on: kind).filter { $0.type == type } }
    private var takesRaw: Bool { type == "color" || type == "dimension" }
    private var isRaw: Bool { current?.number != nil || current?.string?.hasPrefix("{") == false }

    var body: some View {
        let tokens = tokens
        // Below the tokens, as on the Mac. The largest text leaves no room for both.
        let isPinned = takesRaw && !textSize.isAccessibilitySize
        VStack(spacing: 0) {
            header
            List {
                if takesRaw, !isPinned, tokens.isEmpty { Section { rawEditor(tokens) } header: { Text("Raw value") } }
                choices(tokens)
                if takesRaw, !isPinned, !tokens.isEmpty { Section { rawEditor(tokens) } header: { Text("Raw value") } }
            }
            if isPinned {
                Divider()
                VStack(alignment: .leading, spacing: 12) {
                    Text("Raw value").font(.headline).foregroundStyle(.secondary).accessibilityAddTraits(.isHeader)
                    rawEditor(tokens)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 32).padding(.vertical, 12)
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("\(title) tokens")
        .accessibilityAction(.escape, close)
        .onAppear { isTitleFocused = true }
        .onDisappear(perform: draft.close)
    }

    private var header: some View {
        VStack(spacing: 8) {
            HStack(spacing: 8) {
                Button("Back", systemImage: "chevron.left", action: close)
                    .labelStyle(.iconOnly)
                    .frame(minWidth: 44, minHeight: 44)
                    .contentShape(.rect)
                    .keyboardShortcut(.cancelAction)
                Text(title).font(.headline).frame(maxWidth: .infinity, alignment: .leading)
                    .accessibilityAddTraits(.isHeader)
                    .accessibilityFocused($isTitleFocused)
                if type == "color" {
                    Menu("Color format", systemImage: "textformat") {
                        Picker("Color format", selection: $format) { ForEach(ColorFormat.allCases) { Text($0.label).tag($0) } }
                    }
                    .labelStyle(.iconOnly)
                    .frame(minWidth: 44, minHeight: 44)
                }
            }
            FilterField(prompt: "Filter tokens", text: $query)
        }
        .padding(.horizontal, 16).padding(.bottom, 8)
    }

    // MARK: Tokens

    @ViewBuilder private func choices(_ tokens: [TokenInfo]) -> some View {
        let choices = TokenChoices(tokens, for: field, title: title, type: type, query: query, showOther: showOther)
        // An image has to have a file.
        if current != nil, type != "file" { Section { Button("None") { pick(nil) }.tint(.primary) } }
        ForEach(choices.groups) { group in
            Section(group.name) { ForEach(group.tokens) { row($0) } }
        }
        if choices.nothing != nil || choices.hidden > 0 {
            Section {
                if let nothing = choices.nothing { Text(nothing).foregroundStyle(.secondary) }
                if let more = choices.showHidden { Button(more) { showOther = true } }
            }
        }
    }

    private func row(_ token: TokenInfo) -> some View {
        let isChosen = current?.string == token.reference
        return Button { pick(token.reference) } label: {
            HStack(spacing: 12) {
                TokenLabel(token: token)
                if isChosen { Image(systemName: "checkmark").foregroundStyle(.tint) }
            }
            .contentShape(.rect)
        }
        .foregroundStyle(.primary)
        .accessibilityLabel(token.name)
        .accessibilityValue(token.spokenDetails(in: format).joined(separator: ", "))
        .accessibilityAddTraits(isChosen ? .isSelected : [])
    }

    private func pick(_ reference: String?) {
        draft.drop()
        close()
        model.setToken(field, reference, on: node, at: place)
    }

    // MARK: Raw values

    @ViewBuilder private func rawEditor(_ tokens: [TokenInfo]) -> some View {
        RawValueEditor(title: title, type: type, current: current, savedColor: savedColor(tokens),
                       isStrict: model.needsToken(field, on: kind), allowRaw: { model.setStrictTokens(false) },
                       cssColor: color, preview: preview,
                       pick: { model.set(field, $0, on: node, at: place) },
                       save: { if model.set(field, $0, on: node, at: place) { close() } }, draft: draft)
        if isRaw {
            NewNameField(title: title, kind: "token", prompt: "color.brand.primary",
                         hint: "Dot-separated, such as color.brand.primary",
                         help: "Adds this value to the design system and uses the token here",
                         suggested: newTokenName(for: field, type: type, among: model.tokens(for: field, on: kind)),
                         create: { model.promoteToToken(field, on: node, token: $0) }, done: close)
        }
        if let refusal = model.refusal, refusal.node == node, refusal.field == field { RefusalLabel(refusal: refusal) }
    }

    private func savedColor(_ tokens: [TokenInfo]) -> Color? {
        guard let value = current?.string else { return nil }
        return tokens.first { $0.reference == value }?.swatch ?? color(value)
    }

    /// Any CSS color, not just hex.
    private func color(_ css: String) -> Color? { model.cssHex(css).flatMap(Color.init(hex:)) }

    private func preview(_ value: Any?) {
        guard let value else { return model.endPreview() }
        // Typing goes on in this list only while the same design is shown.
        if place == model.editPlace { model.preview(field, value, on: node) }
    }
}

/// Narrows the list under it to what has these words in its name.
struct FilterField: View {
    let prompt: String
    @Binding var text: String

    var body: some View {
        HStack(spacing: 8) {
            Image(systemName: "magnifyingglass").foregroundStyle(.secondary).accessibilityHidden(true)
            TextField(prompt, text: $text)
                .accessibilityLabel(prompt)
                .submitLabel(.done)
            if !text.isEmpty {
                Button("Clear", systemImage: "xmark.circle.fill") { text = "" }.labelStyle(.iconOnly).tint(.secondary)
            }
        }
        .padding(.horizontal, 12)
        .frame(minHeight: 44)
        .background(Color(.tertiarySystemFill), in: .capsule)
        .autocorrectionDisabled()
        .textInputAutocapitalization(.never)
    }
}
