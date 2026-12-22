import SwiftUI

/// The font family, weight and italic of a text layer. Each starts out as
/// its typography token has it, and choosing something here overrides that
/// part alone.
struct FontPickers: View {
    @ObservedObject var model: DocumentModel
    let node: DocNode
    /// The layer as its file has it, by field.
    let source: JSONValue

    private var family: String { node.text?.fontFamily ?? "" }
    private var styles: FontStylesReply.Styles? { model.fontStyles(of: family) }

    var body: some View {
        familyPicker
        weightPicker
        italicSwitch
        if styles == nil, !family.isEmpty, !Self.generic.contains(family) {
            note("\(family) is not in the project’s assets folder or installed on this Mac, so another font is shown.")
        } else if node.text?.fontStyle == "italic", styles?.italic == false {
            note("\(family) has no italic, so its letters are slanted instead.")
        }
    }

    private var familyPicker: some View {
        let raw = source["style.fontFamily"]?.string ?? ""
        let own = model.fonts.fonts.map(\.family)
        let tokens = model.tokens.filter { $0.type == "fontFamily" }
        let known = raw.isEmpty || own.contains(raw) || model.fonts.installed.contains(raw)
            || tokens.contains { $0.reference == raw }
        return Picker("Font", selection: binding("style.fontFamily", raw) { $0 }) {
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
        let raw = source["style.fontWeight"].map { $0.string ?? formatted($0.number ?? 400) } ?? ""
        let tokens = model.tokens.filter { $0.type == "fontWeight" }
        // A missing font may have any of them.
        let weights = (styles?.weights ?? Array(stride(from: 100, through: 900, by: 100))).map(String.init)
        let known = raw.isEmpty || weights.contains(raw) || tokens.contains { $0.reference == raw }
        return Picker("Weight", selection: binding("style.fontWeight", raw) { Double($0) ?? $0 as Any }) {
            unset("style.fontWeight", raw, shown: node.text?.fontWeight.map { Self.weightName(formatted($0)) })
            if !known { Text(Self.weightName(raw)).tag(raw) }
            tokenSection(tokens)
            Section { ForEach(weights, id: \.self) { Text(Self.weightName($0)).tag($0) } }
        }
        .accessibilityLabel("Weight")
    }

    private var italicSwitch: some View {
        let on = source["style.fontStyle"]?.string == "italic"
        return Toggle("Italic", isOn: Binding(
            get: { on },
            // Upright is the default. At a breakpoint, leaving it out would
            // mean what narrower layouts have.
            set: { model.set("style.fontStyle", $0 ? "italic" : model.breakpoint == nil ? nil : "normal", on: node.id) }
        ))
    }

    @ViewBuilder private func tokenSection(_ tokens: [TokenInfo]) -> some View {
        if !tokens.isEmpty {
            Section("Tokens") { ForEach(tokens) { Text($0.path).tag($0.reference) } }
        }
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
        let from = source["style.typography"] == nil ? "Default" : "From style"
        if raw.isEmpty {
            Text(shown.map { "\(from) (\($0))" } ?? from).tag("")
        } else if model.breakpoint == nil {
            Text(from).tag("")
        } else if model.reply?.overrides[node.id]?[field] != nil {
            Text("Same as narrower layout").tag("")
        }
    }

    private func note(_ text: String) -> some View {
        Text(text).font(.caption).foregroundStyle(.secondary)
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
