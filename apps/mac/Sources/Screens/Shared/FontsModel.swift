import Foundation

/// What a text layer's font, or its weight, can be.
struct FontChoice {
    struct Option: Hashable { let value, name: String }
    struct Group {
        /// Nil for one that says what it is by itself.
        let title: String?
        let options: [Option]
    }
    let title: String
    let field: String
    /// What the layer sets itself. Empty when its typography token decides.
    let chosen: String
    /// The same in words.
    let shown: String
    let groups: [Group]
    fileprivate let isNumber: Bool

    /// What a choice is saved as; nil takes the layer's own away.
    func saves(_ choice: String) -> Any? {
        choice.isEmpty ? nil : isNumber ? Double(choice) ?? choice : choice
    }
}

/// The font family, weight and italic of a text layer. Each starts out as its
/// typography token has it, and choosing something overrides that part alone.
/// `span` is the part of the text they are for, which has no family of its own.
extension DocumentModel {
    func familyChoice(of node: DocNode, _ source: JSONValue) -> FontChoice {
        let field = "style.fontFamily", raw = source[field]?.string ?? ""
        let own = fonts.fonts.map(\.family), tokens = tokens.filter { $0.type == "fontFamily" }
        let isKnown = raw.isEmpty || own.contains(raw) || fonts.installed.contains(raw) || tokens.contains { $0.reference == raw }
        let unset = unsetFont(field, raw, shown: node.text?.fontFamily ?? "", on: node, source, span: nil)
        var groups = [first(unset, isKnown ? nil : .init(value: raw, name: raw))]
        if !tokens.isEmpty { groups.append(group(tokens)) }
        if !own.isEmpty { groups.append(.init(title: "In this project", options: own.map { .init(value: $0, name: $0) })) }
        groups.append(.init(title: "Installed on \(Host.device)", options: fonts.installed.map { .init(value: $0, name: $0) }))
        return FontChoice(title: "Font", field: field, chosen: raw, shown: chosenFont(raw, tokens) ?? unset ?? raw, groups: groups, isNumber: false)
    }

    func weightChoice(of node: DocNode, _ source: JSONValue, span: String? = nil) -> FontChoice {
        let field = "\(fontStyleField(span)).fontWeight", part = fontPart(span, of: node)
        let raw = source[field].map { $0.string ?? formatted($0.number ?? 400) } ?? ""
        let tokens = tokens.filter { $0.type == "fontWeight" }
        // A missing font may have any of them.
        let weights = (fontStyles(of: fontFamily(of: node, part))?.weights ?? Array(stride(from: 100, through: 900, by: 100))).map(String.init)
        let isKnown = raw.isEmpty || weights.contains(raw) || tokens.contains { $0.reference == raw }
        let shown = (part?.fontWeight ?? node.text?.fontWeight).map { weightName(formatted($0)) }
        let unset = unsetFont(field, raw, shown: shown, on: node, source, span: span)
        var groups = [first(unset, isKnown ? nil : .init(value: raw, name: weightName(raw)))]
        if !tokens.isEmpty { groups.append(group(tokens)) }
        groups.append(.init(title: nil, options: weights.map { .init(value: $0, name: weightName($0)) }))
        return FontChoice(title: "Weight", field: field, chosen: raw, shown: chosenFont(raw, tokens).map(weightName) ?? unset ?? raw, groups: groups, isNumber: true)
    }

    /// A part is as slanted as the text around it, unless it says so.
    func isItalic(_ node: DocNode, _ source: JSONValue, span: String? = nil) -> Bool {
        (fontPart(span, of: node)?.fontStyle ?? source["\(fontStyleField(span)).fontStyle"]?.string) == "italic"
    }

    /// Upright is the default. At a breakpoint, leaving it out would mean what
    /// narrower layouts have.
    func setItalic(_ on: Bool, _ node: DocNode, span: String? = nil) {
        set("\(fontStyleField(span)).fontStyle",
            on ? "italic" : !overriding && (span == nil || node.text?.fontStyle != "italic") ? nil : "normal", on: node.id)
    }

    /// Why the text looks different from what was chosen.
    func fontNote(_ node: DocNode, span: String? = nil) -> String? {
        let part = fontPart(span, of: node), family = fontFamily(of: node, part), styles = fontStyles(of: family)
        if styles == nil, !family.isEmpty, !genericFonts.contains(family) {
            return "\(family) is not in the project’s assets folder or installed on \(Host.device), so another font is shown."
        } else if (part?.fontStyle ?? node.text?.fontStyle) == "italic", styles?.italic == false {
            return "\(family) has no italic, so its letters are slanted instead."
        }
        return nil
    }

    private func fontPart(_ span: String?, of node: DocNode) -> SpanInfo? {
        span.flatMap { name in node.text?.spans?.first { $0.name == name } }
    }
    private func fontStyleField(_ span: String?) -> String { span.map { "spans.\($0).style" } ?? "style" }
    private func fontFamily(of node: DocNode, _ part: SpanInfo?) -> String { part?.fontFamily ?? node.text?.fontFamily ?? "" }

    private func first(_ unset: String?, _ unknown: FontChoice.Option?) -> FontChoice.Group {
        .init(title: nil, options: [unset.map { .init(value: "", name: $0) }, unknown].compactMap { $0 })
    }

    private func group(_ tokens: [TokenInfo]) -> FontChoice.Group {
        .init(title: "Tokens", options: tokens.map { .init(value: $0.reference, name: $0.name) })
    }

    /// What is chosen, by its name in the list. Nil with no override.
    private func chosenFont(_ raw: String, _ tokens: [TokenInfo]) -> String? {
        raw.isEmpty ? nil : tokens.first { $0.reference == raw }?.name ?? raw
    }

    /// The option that takes the value away, named for what the layer gets
    /// then. At a breakpoint that is what narrower layouts have, so a value
    /// that comes from one of them can't be taken away there.
    private func unsetFont(_ field: String, _ raw: String, shown: String?, on node: DocNode, _ source: JSONValue, span: String?) -> String? {
        let from = source["\(fontStyleField(span)).typography"] != nil ? "From style" : span == nil ? "Default" : "Like the rest"
        if raw.isEmpty {
            return shown.map { "\(from) (\($0))" } ?? from
        } else if !overriding {
            return from
        } else if reply?.overrides[node.id]?[field] != nil {
            return state == nil ? "Same as narrower layout" : "Same as normal design"
        }
        return nil
    }
}

/// CSS names for whatever font of a kind a computer has.
private let genericFonts: Set = [
    "serif", "sans-serif", "monospace", "cursive", "fantasy", "system-ui",
    "ui-serif", "ui-sans-serif", "ui-monospace", "ui-rounded",
]

private func weightName(_ weight: String) -> String {
    let names = [
        "100": "Thin", "200": "Extra light", "300": "Light", "400": "Regular", "500": "Medium",
        "600": "Semibold", "700": "Bold", "800": "Extra bold", "900": "Black",
    ]
    return names[weight].map { "\($0) \(weight)" } ?? weight
}
