import SwiftUI

struct SearchField: View {
    let prompt: String
    @Binding var text: String

    var body: some View {
        TextField(prompt, text: $text, prompt: Text(prompt))
            .labelsHidden()
            .multilineTextAlignment(.leading)
            .textFieldStyle(.roundedBorder)
            .accessibilityLabel(prompt)
    }
}

/// Picks a design token for a field, or a raw value. With a design system,
/// tokens come first and raw values sit below them (and the checks flag them
/// under strict tokens); without one, the raw value editor leads.
struct TokenPicker: View {
    let title: String
    /// The field being set, such as `radius`: the core says which tokens are
    /// meant for it (their scopes).
    let field: String
    let type: String
    let current: JSONValue?
    let tokens: [TokenInfo]
    /// Saves a raw value: a CSS color string or a number of points.
    var chooseRaw: ((Any) -> Void)?
    /// Shows a raw value on the canvas; `nil` ends the preview.
    var previewRaw: ((Any?) -> Void)?
    /// Reads any CSS color, not just hex, for the swatch and color well.
    var cssColor: ((String) -> Color?)?
    /// The project refuses raw values (`strictTokens`).
    var strict = false
    /// Turns `strictTokens` off so raw values can be saved.
    var allowRaw: (() -> Void)?
    /// Saves the raw value as a new token at a path and uses it here;
    /// returns why it failed, or nil once saved.
    var promote: ((String) -> String?)?
    /// Why the value typed or picked here can't be saved. Shown in the popover
    /// while it is open (`DocumentModel.inspectorRefusal` says why).
    var refusal: Refusal?
    /// Called when the popover opens and closes.
    var picking: ((Bool) -> Void)?
    /// Saves a token, or none. Only choosing one changes the canvas: pointing
    /// at it doesn't, as rows also pass under the pointer while scrolling.
    let choose: (String?) -> Void

    @State private var open = false
    @State private var query = ""
    /// Also list tokens of this type that are scoped to other fields.
    @State private var showOther = false
    @AppStorage("colorFormat") private var format: ColorFormat = .authored
    @StateObject private var draft = RawDraft()

    private var selected: TokenInfo? {
        current?.string.flatMap { ref in tokens.first { $0.reference == ref } }
    }

    private var valueText: String {
        if let selected { return selected.name }
        if let s = current?.string { return s }
        if let n = current?.number { return formatted(n) }
        return current == nil ? "None" : "Mixed"
    }

    private var isRaw: Bool { current != nil && current?.string?.hasPrefix("{") != true }
    /// Whether the design system has tokens for this field at all.
    private var hasTokens: Bool { tokens.contains { $0.type == type } }
    private var outOfScope: Bool { selected.map { !$0.fields.contains(field) } ?? false }
    private var rawColor: Color? {
        guard isRaw, type == "color", let s = current?.string else { return nil }
        return Color(hex: s) ?? cssColor?(s)
    }

    var body: some View {
        LabeledContent(title) {
            Button { open = true } label: {
                HStack(spacing: 6) {
                    if let color = selected?.swatch { Swatch(color: color) }
                    if let rawColor { RawSwatch(color: rawColor) }
                    Text(isRaw && current?.number != nil ? "\(valueText) pt" : valueText)
                        .lineLimit(1).truncationMode(.head)
                        // Raw values read as code; token names as names.
                        .font(isRaw ? .ui().monospaced() : .ui())
                    if selected?.isWideGamut == true { GamutWarning() }
                    if isRaw && hasTokens && type != "file" {
                        Image(systemName: "exclamationmark.triangle").help("Not a design token")
                    }
                    if outOfScope {
                        Image(systemName: "exclamationmark.triangle").help("This token is meant for other fields")
                    }
                    Image(systemName: "chevron.up.chevron.down").font(.ui(.caption2)).foregroundStyle(.secondary)
                }
            }
            .help(valueText)
            .accessibilityLabel(title)
            .accessibilityValue(isRaw && type != "file" ? "\(valueText), raw value"
                : outOfScope ? "\(valueText), meant for other fields"
                : selected?.isWideGamut == true ? "\(valueText), outside sRGB" : valueText)
            .popover(isPresented: $open, arrowEdge: .leading) { list }
            // Not when the list appears and disappears: it disappears late,
            // which can be after the picker has opened again.
            .onChange(of: open) { picking?(open) }
            .onDisappear { if open { picking?(false) } }
        }
    }

    private var list: some View {
        let choices = TokenChoices(tokens, for: field, title: title, type: type, query: query, showOther: showOther)
        return VStack(spacing: 0) {
            HStack(spacing: 8) {
                SearchField(prompt: "Filter tokens", text: $query)
                if type == "color" {
                    SizedPicker("Color Format", selection: $format, value: format.label) {
                        ForEach(ColorFormat.allCases) { Text($0.label).tag($0) }
                    }
                    .labelsHidden()
                    .fixedSize()
                    .help("Color format")
                    .accessibilityLabel("Color format")
                }
            }
            .padding(12)
            if !hasTokens, chooseRaw != nil, type != "file" {
                rawEditor.padding(.horizontal, 12).padding(.bottom, 8)
                Divider()
            }
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 2) {
                    // An image has to have a file.
                    if current != nil, type != "file" {
                        row(selected: false) { pick(nil) } label: { Text("None") }
                    }
                    ForEach(choices.groups) { group in
                        Text(group.name).font(.ui(.caption1)).foregroundStyle(.secondary)
                            .padding(.horizontal, 8).padding(.top, 8)
                            .accessibilityAddTraits(.isHeader)
                        ForEach(group.tokens) { token in
                            row(selected: token == selected) { pick(token.reference) } label: {
                                TokenLabel(token: token)
                            }
                        }
                    }
                    if let nothing = choices.nothing { Text(nothing).foregroundStyle(.secondary).padding(8) }
                    if let more = choices.showHidden {
                        Button(more) { showOther = true }
                            .buttonStyle(.link)
                            .help("Their scopes in the token file leave out \(title.lowercased())")
                            .padding(8)
                    }
                }
                .padding(.horizontal, 8)
                .padding(.bottom, 12)
            }
            if hasTokens, chooseRaw != nil, type != "file" {
                Divider()
                rawEditor.padding(12)
            }
            if isRaw, let promote, type == "color" || type == "dimension" {
                Divider()
                NewNameField(title: title, kind: "token", prompt: "color.brand.primary",
                             hint: "Dot-separated, such as color.brand.primary",
                             help: "Add this value to the design system and use the token here",
                             suggested: newTokenName(for: field, type: type, among: tokens), create: promote) {
                    open = false
                }
                .padding(12)
            }
        }
        .followsTextSize()
        .frame(width: TextSize.panel(320, growth: 0.6), height: TextSize.panel(isRaw && promote != nil ? 420 : 340, growth: 0.6))
        .onDisappear {
            query = ""
            showOther = false
            draft.close()
        }
    }

    private func row(selected: Bool, action: @escaping () -> Void,
                     @ViewBuilder label: () -> some View) -> some View {
        Button(action: action) {
            HStack(spacing: 6) {
                Image(systemName: "checkmark").font(.ui(.caption1)).opacity(selected ? 1 : 0).accessibilityHidden(true)
                label()
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 4)
            .padding(.vertical, 5)
            .contentShape(.rect)
        }
        .buttonStyle(.borderless)
        .foregroundStyle(.primary)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }

    private var rawEditor: some View {
        RawValueEditor(title: title, type: type, current: current, savedColor: rawColor ?? selected?.hex.flatMap(Color.init(hex:)),
                       isStrict: strict, allowRaw: allowRaw, refusal: refusal,
                       cssColor: { Color(hex: $0) ?? cssColor?($0) }, preview: previewRaw,
                       pick: { chooseRaw?($0) },
                       save: {
                           open = false
                           chooseRaw?($0)
                       }, draft: draft)
    }

    private func pick(_ reference: String?) {
        draft.drop()
        open = false
        choose(reference)
    }
}

/// A raw color in a field's value, drawn like a token swatch but square-cornered.
struct RawSwatch: View {
    let color: Color

    var body: some View {
        Rectangle()
            .fill(color)
            .strokeBorder(.secondary.opacity(0.5), lineWidth: 1)
            .frame(width: TextSize.scaled(16), height: TextSize.scaled(16))
            .accessibilityHidden(true)
    }
}
