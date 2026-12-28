import SwiftUI

/// The font family, weight and italic of a text layer. Each starts out as
/// its typography token has it, and choosing something here overrides that
/// part alone.
struct FontPickers: View {
    @ObservedObject var model: DocumentModel
    let node: DocNode
    /// The layer as its file has it, by field.
    let source: JSONValue
    /// The part of the text they are for, which has no family of its own.
    var span: String?

    private var part: SpanInfo? { span.flatMap { name in node.text?.spans?.first { $0.name == name } } }
    private var style: String { span.map { "spans.\($0).style" } ?? "style" }
    private var family: String { part?.fontFamily ?? node.text?.fontFamily ?? "" }
    private var styles: FontStylesReply.Styles? { model.fontStyles(of: family) }

    var body: some View {
        if span == nil { familyPicker }
        weightPicker
        italicSwitch
        if styles == nil, !family.isEmpty, !Self.generic.contains(family) {
            note("\(family) is not in the project’s assets folder or installed on this Mac, so another font is shown.")
        } else if (part?.fontStyle ?? node.text?.fontStyle) == "italic", styles?.italic == false {
            note("\(family) has no italic, so its letters are slanted instead.")
        }
    }

    private var familyPicker: some View {
        let raw = source["style.fontFamily"]?.string ?? ""
        let own = model.fonts.fonts.map(\.family)
        let tokens = model.tokens.filter { $0.type == "fontFamily" }
        let known = raw.isEmpty || own.contains(raw) || model.fonts.installed.contains(raw)
            || tokens.contains { $0.reference == raw }
        return SizedPicker("Font", selection: binding("style.fontFamily", raw) { $0 },
                           value: chosen(raw, tokens) ?? unsetTitle("style.fontFamily", raw, shown: family) ?? raw) {
            unset("style.fontFamily", raw, shown: family)
            if !known { Text(raw).tag(raw) }
            tokenSection(tokens)
            if !own.isEmpty {
                Section("In this project") { ForEach(own, id: \.self) { Text($0).tag($0) } }
            }
            Section("Installed on this Mac") {
                ForEach(model.fonts.installed, id: \.self) { Text($0).tag($0) }
            }
        }
        .accessibilityLabel("Font")
        .help("Fonts installed on this Mac may be missing on other computers. Fonts in the project’s assets folder go with it.")
    }

    private var weightPicker: some View {
        let raw = source["\(style).fontWeight"].map { $0.string ?? formatted($0.number ?? 400) } ?? ""
        let tokens = model.tokens.filter { $0.type == "fontWeight" }
        // A missing font may have any of them.
        let weights = (styles?.weights ?? Array(stride(from: 100, through: 900, by: 100))).map(String.init)
        let known = raw.isEmpty || weights.contains(raw) || tokens.contains { $0.reference == raw }
        let shown = (part?.fontWeight ?? node.text?.fontWeight).map { Self.weightName(formatted($0)) }
        return SizedPicker("Weight", selection: binding("\(style).fontWeight", raw) { Double($0) ?? $0 as Any },
                           value: chosen(raw, tokens).map(Self.weightName) ?? unsetTitle("\(style).fontWeight", raw, shown: shown) ?? raw) {
            unset("\(style).fontWeight", raw, shown: shown)
            if !known { Text(Self.weightName(raw)).tag(raw) }
            tokenSection(tokens)
            Section { ForEach(weights, id: \.self) { Text(Self.weightName($0)).tag($0) } }
        }
        .accessibilityLabel("Weight")
    }

    private var italicSwitch: some View {
        // A part is as slanted as the text around it, unless it says so.
        let on = (part?.fontStyle ?? source["\(style).fontStyle"]?.string) == "italic"
        return Toggle("Italic", isOn: Binding(
            get: { on },
            // Upright is the default. At a breakpoint, leaving it out would
            // mean what narrower layouts have.
            set: { model.set("\(style).fontStyle", $0 ? "italic" : !model.overriding && (span == nil || node.text?.fontStyle != "italic") ? nil : "normal", on: node.id) }
        ))
    }

    @ViewBuilder private func tokenSection(_ tokens: [TokenInfo]) -> some View {
        if !tokens.isEmpty {
            Section("Tokens") { ForEach(tokens) { Text($0.name).tag($0.reference) } }
        }
    }

    /// What is chosen, by its name in the list. Nil with no override.
    private func chosen(_ raw: String, _ tokens: [TokenInfo]) -> String? {
        raw.isEmpty ? nil : tokens.first { $0.reference == raw }?.name ?? raw
    }

    /// Empty stands for no override, so the typography token decides.
    private func binding(_ field: String, _ raw: String, _ value: @escaping (String) -> Any) -> Binding<String> {
        Binding(get: { raw }, set: { new in
            guard new != raw else { return }
            model.set(field, new.isEmpty ? nil : value(new), on: node.id)
        })
    }

    /// The option that takes the value away, named for what the layer gets
    /// then. At a breakpoint that is what narrower layouts have, so a value
    /// that comes from one of them can't be taken away there.
    @ViewBuilder private func unset(_ field: String, _ raw: String, shown: String?) -> some View {
        if let title = unsetTitle(field, raw, shown: shown) { Text(title).tag("") }
    }

    private func unsetTitle(_ field: String, _ raw: String, shown: String?) -> String? {
        let from = source["\(style).typography"] != nil ? "From style" : span == nil ? "Default" : "Like the rest"
        if raw.isEmpty {
            return shown.map { "\(from) (\($0))" } ?? from
        } else if !model.overriding {
            return from
        } else if model.reply?.overrides[node.id]?[field] != nil {
            return model.state == nil ? "Same as narrower layout" : "Same as normal design"
        }
        return nil
    }

    private func note(_ text: String) -> some View {
        Text(text).font(.ui(.caption1)).foregroundStyle(.secondary)
    }

    /// CSS names for whatever font of a kind a computer has.
    private static let generic: Set = [
        "serif", "sans-serif", "monospace", "cursive", "fantasy", "system-ui",
        "ui-serif", "ui-sans-serif", "ui-monospace", "ui-rounded",
    ]

    private static func weightName(_ weight: String) -> String {
        let names = [
            "100": "Thin", "200": "Extra light", "300": "Light", "400": "Regular", "500": "Medium",
            "600": "Semibold", "700": "Bold", "800": "Extra bold", "900": "Black",
        ]
        return names[weight].map { "\($0) \(weight)" } ?? weight
    }
}
