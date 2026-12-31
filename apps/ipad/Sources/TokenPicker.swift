import SwiftUI

/// A color, seen on a background of the same color too.
struct ColorDot: View {
    let color: Color
    @Environment(\.colorSchemeContrast) private var contrast

    var body: some View {
        Image(systemName: "circle.fill")
            .foregroundStyle(color)
            .overlay { Circle().strokeBorder(contrast == .increased ? Color.primary : .secondary, lineWidth: 1) }
            .accessibilityHidden(true)
    }
}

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
    @State private var raw = ""
    @State private var rawProblem: String?
    /// A raw value that isn't saved is showing on the canvas.
    @State private var isPreviewing = false
    /// The color being picked or typed, shown in the color well before it is saved.
    @State private var liveColor: Color?
    @State private var pendingColor: Task<Void, Never>?
    @State private var name = ""
    @State private var nameProblem: String?
    @Environment(\.self) private var environment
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
    private var rawText: String { isRaw ? current?.string ?? current?.number.map(formatted) ?? "" : "" }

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
        .onAppear {
            raw = rawText
            name = newTokenName(for: field, type: type, among: model.tokens(for: field, on: kind))
            isTitleFocused = true
        }
        .onChange(of: rawText) { raw = rawText }
        .onDisappear(perform: endPreview)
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
            HStack(spacing: 8) {
                Image(systemName: "magnifyingglass").foregroundStyle(.secondary).accessibilityHidden(true)
                TextField("Filter tokens", text: $query)
                    .accessibilityLabel("Filter tokens")
                    .submitLabel(.done)
                if !query.isEmpty {
                    Button("Clear", systemImage: "xmark.circle.fill") { query = "" }.labelStyle(.iconOnly).tint(.secondary)
                }
            }
            .padding(.horizontal, 12)
            .frame(minHeight: 44)
            .background(Color(.tertiarySystemFill), in: .capsule)
        }
        .autocorrectionDisabled()
        .textInputAutocapitalization(.never)
        .padding(.horizontal, 16).padding(.bottom, 8)
    }

    // MARK: Tokens

    @ViewBuilder private func choices(_ tokens: [TokenInfo]) -> some View {
        let found = tokens.filter { query.isEmpty || $0.name.localizedCaseInsensitiveContains(query) }
        let matching = found.filter { showOther || $0.fields.contains(field) }
        let hidden = found.count - matching.count
        // An image has to have a file.
        if current != nil, type != "file" { Section { Button("None") { pick(nil) }.tint(.primary) } }
        ForEach(TokenGroup.make(matching, scopedFirst: true)) { group in
            Section(group.name) { ForEach(group.tokens) { row($0) } }
        }
        if matching.isEmpty || hidden > 0 {
            Section {
                if matching.isEmpty {
                    Text(tokens.isEmpty ? "No \(type) tokens in this project"
                         : query.isEmpty ? "No tokens are meant for \(title.lowercased())" : "No matching tokens")
                        .foregroundStyle(.secondary)
                }
                if hidden > 0 {
                    Button(hidden == 1 ? "Show 1 Token Meant for Other Fields" : "Show \(hidden) Tokens Meant for Other Fields") { showOther = true }
                }
            }
        }
    }

    private func row(_ token: TokenInfo) -> some View {
        let isChosen = current?.string == token.reference
        let detail = [token.detail(in: format), token.isWideGamut ? "outside sRGB" : nil, token.inferred == nil ? nil : "inferred"]
            .compactMap { $0 }.joined(separator: ", ")
        return Button { pick(token.reference) } label: {
            HStack(spacing: 12) {
                if let c = token.color?.displayP3, c.count == 4 {
                    ColorDot(color: Color(.displayP3, red: c[0], green: c[1], blue: c[2], opacity: c[3]))
                }
                VStack(alignment: .leading, spacing: 2) {
                    Text(token.name.split(separator: ".").last.map(String.init) ?? token.name)
                    if !detail.isEmpty { Text(detail).font(.caption).foregroundStyle(.secondary) }
                }
                Spacer(minLength: 0)
                if isChosen { Image(systemName: "checkmark").foregroundStyle(.tint) }
            }
            .contentShape(.rect)
        }
        .foregroundStyle(.primary)
        .accessibilityLabel(token.name)
        .accessibilityValue(detail)
        .accessibilityAddTraits(isChosen ? .isSelected : [])
    }

    private func pick(_ reference: String?) {
        pendingColor?.cancel()
        endPreview()
        close()
        model.setToken(field, reference, on: node, at: place)
    }

    // MARK: Raw values

    @ViewBuilder private func rawEditor(_ tokens: [TokenInfo]) -> some View {
        if model.needsToken(field, on: kind) {
            // Say why up front instead of refusing after the person types.
            Text("This project only allows design tokens.").foregroundStyle(.secondary)
            Button("Allow Raw Values in This Project") { model.setStrictTokens(false) }
                .accessibilityHint("Turns off strictTokens in screens.json")
        } else {
            HStack(spacing: 12) {
                if type == "color" {
                    ColorPicker(title == "Color" ? title : "\(title) color", selection: Binding(get: { liveColor ?? savedColor(tokens) }, set: picked)).labelsHidden()
                }
                let label = type == "color" ? "\(title) CSS color" : "\(title) in points"
                TextField(label, text: $raw, prompt: Text(type == "color" ? "#3366ff or oklch(…)" : "Points"))
                    .font(.body.monospaced())
                    .autocorrectionDisabled()
                    .textInputAutocapitalization(.never)
                    .keyboardType(type == "color" ? .asciiCapable : .numbersAndPunctuation)
                    .submitLabel(.done)
                    .accessibilityLabel(label)
                    .frame(minHeight: 32)
                    .onChange(of: raw) { typed() }
                    .onSubmit(saveRaw)
            }
            if let rawProblem { Text(rawProblem).font(.subheadline).foregroundStyle(.secondary) }
        }
        if isRaw { newToken }
        if let refusal = model.refusal, refusal.node == node, refusal.field == field { RefusalLabel(refusal: refusal) }
    }

    private func savedColor(_ tokens: [TokenInfo]) -> Color {
        guard let value = current?.string else { return .gray }
        if let c = tokens.first(where: { $0.reference == value })?.color?.displayP3, c.count == 4 {
            return Color(.displayP3, red: c[0], green: c[1], blue: c[2], opacity: c[3])
        }
        return color(value) ?? .gray
    }

    /// Any CSS color, not just hex.
    private func color(_ css: String) -> Color? {
        guard let v = model.cssHex(css).flatMap(AppSettings.rgba) else { return nil }
        func part(_ shift: UInt32) -> Double { Double(v >> shift & 0xFF) / 255 }
        return Color(.sRGB, red: part(24), green: part(16), blue: part(8), opacity: part(0))
    }

    private func preview(_ value: Any) {
        // Typing goes on in this list only while the same design is shown.
        guard place == model.editPlace else { return }
        isPreviewing = true
        model.preview(field, value, on: node)
    }

    private func endPreview() {
        guard isPreviewing else { return }
        isPreviewing = false
        model.endPreview()
    }

    /// Shows what is typed on the canvas. An empty or unfinished value shows
    /// the saved design again.
    private func typed() {
        rawProblem = nil
        guard raw != rawText else { return }
        let text = raw.trimmingCharacters(in: .whitespaces)
        if type == "color", isWholeColor(text) {
            liveColor = color(text)
            preview(text)
        } else if type == "dimension", let number = parseNumber(text) {
            preview(number)
        } else {
            liveColor = nil
            endPreview()
        }
    }

    private func saveRaw() {
        let text = raw.trimmingCharacters(in: .whitespaces)
        guard !text.isEmpty, text != rawText else { return }
        let value: Any? = type == "color" ? text : parseNumber(text)
        guard let value else {
            rawProblem = "\(text) is not a number"
            model.announce("\(text) is not a number")
            return
        }
        pendingColor?.cancel()
        // The write replaces the preview.
        isPreviewing = false
        liveColor = nil
        if model.set(field, value, on: node, at: place) { close() }
    }

    /// The color well changes continuously: show each color, and save once it
    /// has rested, so a drag is one undo step.
    private func picked(_ color: Color) {
        let c = color.resolve(in: environment)
        let parts = [c.red, c.green, c.blue] + (c.opacity < 1 ? [c.opacity] : [])
        let hex = "#" + parts.map { String(format: "%02x", Int((min(max($0, 0), 1) * 255).rounded())) }.joined()
        liveColor = color
        preview(hex)
        pendingColor?.cancel()
        pendingColor = Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(400))
            guard !Task.isCancelled else { return }
            isPreviewing = false
            model.set(field, hex, on: node, at: place)
            liveColor = nil
        }
    }

    // MARK: A new token

    @ViewBuilder private var newToken: some View {
        Text("Save as token").font(.subheadline).foregroundStyle(.secondary).accessibilityAddTraits(.isHeader)
        TextField("New token name for \(title)", text: $name, prompt: Text("color.brand.primary"))
            .font(.body.monospaced())
            .autocorrectionDisabled()
            .textInputAutocapitalization(.never)
            .keyboardType(.asciiCapable)
            .submitLabel(.done)
            .accessibilityLabel("New token name for \(title)")
            .accessibilityHint("Dot-separated, such as color.brand.primary")
            .frame(minHeight: 32)
            .onChange(of: name) { nameProblem = nil }
            .onSubmit(create)
        Button("Create Token", action: create)
            .disabled(name.trimmingCharacters(in: .whitespaces).isEmpty)
            .accessibilityHint("Adds this value to the design system and uses the token here")
        if let nameProblem { Text(nameProblem).font(.subheadline).foregroundStyle(.secondary) }
    }

    private func create() {
        let path = name.trimmingCharacters(in: .whitespaces)
        guard !path.isEmpty else { return }
        if let reason = model.promoteToToken(field, on: node, token: path) {
            nameProblem = reason
            model.announce("Token not created. \(reason)")
        } else {
            close()
        }
    }
}
