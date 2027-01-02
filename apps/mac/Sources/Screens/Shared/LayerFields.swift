import Foundation

// The fields of a layer that the inspectors of both apps change: what they are
// called, when a layer has them, what there is to choose, and what is saved.
// Each app lays them out and draws them in its own way.

/// Something a layer or screen has, in words.
struct LayerProperty {
    let title: String
    let value: String
    /// Where the value comes from, or what it comes to.
    var detail: String?
    /// Display P3 red, green, blue and alpha.
    var color: [Double]?
    /// Where a control leads.
    var goes: Destination?
    /// How it is changed; nil for what can only be read.
    var edit: Edit?

    enum Edit {
        case words(EditableText, prompt: String?, previews: Bool)
        case number(String, Double?)
        /// Fixed, hugging or filling. The number can be typed when it is fixed.
        case size(String, shown: Double, mode: String, modes: [String], isTyped: Bool)
        case toggle(Bool, hint: String?, save: (Bool) -> Void)
        case choice(String, [(value: String, name: String)], save: (String) -> Void)
        /// A whole number that goes up and down by one.
        case steps(Int, in: ClosedRange<Int>, save: (Int) -> Void)
        case font(FontChoice)
        /// A design token of a type, or a raw value.
        case token(String)
    }
    /// The field it is, for saying why a change to it was refused.
    var field: String?
    /// Something to know about it, shown below.
    var note: String?
    /// Two fields can have the same title, such as props whose names differ only in case.
    var id: String { "\(title) \(field ?? "")" }

    enum Destination: Equatable {
        case screen(String)
        /// Nil for the normal design.
        case state(String?)
    }
}

extension DocumentModel {
    /// What VoiceOver gets of a layer. `read` is the role it has without one of its own.
    func accessibilityFields(of node: DocNode, read: String?) -> [LayerProperty] {
        let roles = ["button", "link", "heading", "image", "text", "textfield", "checkbox", "switch", "radio", "slider", "tab",
                     "list", "listitem", "navigation", "header", "main", "footer", "group", "none"]
        #if os(macOS)
        let options = [("", "Automatic")] + roles.map { ($0, $0.capitalizedFirst) }, decorative = "Decorative (hidden from VoiceOver)", hides: String? = nil
        #else
        let automatic = node.a11y.role == nil ? read.map { "Automatic (\($0.capitalizedFirst))" } : nil
        let options = [("", automatic ?? "Automatic")] + roles.map { ($0, $0.capitalizedFirst) }, decorative = "Decorative", hides: String? = "Hides it from VoiceOver"
        #endif
        var rows = [LayerProperty(title: "Role", value: "", edit: .choice(node.a11y.role ?? "", options) { [weak self] in
            self?.set("a11y.role", $0.isEmpty ? nil : $0, on: node.id)
        }, field: "a11y.role")]
        if node.a11y.role == "heading" {
            rows.append(LayerProperty(title: "Heading level", value: "", edit: .steps(node.a11y.level ?? 1, in: 1...6) { [weak self] in
                self?.set("a11y.level", $0, on: node.id)
            }, field: "a11y.level"))
        }
        let label = editableText("a11y.label", of: node.id)
        // With no label of its own, an image has its token's.
        rows.append(LayerProperty(title: "Label", value: label.shown,
                                  edit: .words(label, prompt: node.a11y.label ?? "Read by VoiceOver", previews: false), field: "a11y.label"))
        rows.append(toggleField(decorative, "a11y.hidden", node.a11y.hidden == true, on: node.id, hint: hides))
        return rows
    }

    /// What an instance's component lets it set.
    func propFields(of node: DocNode, _ source: JSONValue) -> [LayerProperty] {
        (component(of: node)?.props ?? [:]).sorted { $0.key < $1.key }.compactMap { name, prop in
            // Names can have dots in them, which a path would split.
            propProperty(name, prop, source["props"]?.object?[name] ?? prop.default, on: node.id)
        }
    }

    /// Which of its component's states the instance shows. Several can be on.
    func stateFields(of node: DocNode, _ source: JSONValue) -> [LayerProperty] {
        guard let component = component(of: node) else { return [] }
        let on = (source["states"]?.array ?? []).compactMap(\.string)
        // One that the component doesn't have can only be turned off.
        let all = component.ownStates + on.filter { !component.ownStates.contains($0) }
        return all.map { name in
            LayerProperty(title: stateTitle(name), value: "", edit: .toggle(on.contains(name), hint: nil) { [weak self] shown in
                guard let self else { return }
                let now = all.filter { $0 == name ? shown : on.contains($0) }
                // In a state of the screen, none is a choice too.
                set("states", now.isEmpty && !overriding ? nil : now, on: node.id)
            }, field: name == all.last ? "states" : nil)
        }
    }

    /// Its size, and where it is unless auto layout says.
    func placeFields(of node: DocNode, _ source: JSONValue) -> [LayerProperty] {
        (isPlacedByLayout(node.id) ? [] : [
            numberProperty("X", "x", source["x"]?.number ?? node.rect.x),
            numberProperty("Y", "y", source["y"]?.number ?? node.rect.y),
        ]) + [size("Width", "width", node.rect.w, node, source), size("Height", "height", node.rect.h, node, source)]
    }

    /// Its fill, stroke, outline and corners. Text has its own color, and an
    /// instance looks the way its component does.
    func lookFields(of node: DocNode, _ source: JSONValue) -> [LayerProperty] {
        guard node.kind != "text", component(of: node) == nil else { return [] }
        #if !os(macOS)
        // One whose component is missing.
        if node.kind == "instance" { return [] }
        #endif
        let hasStroke = source["stroke"] != nil, hasOutline = source["outline.color"] != nil
        return [
            node.kind != "image" ? tokenField("Fill", "fill", "color", node, source) : nil,
            tokenField("Stroke", "stroke", "color", node, source),
            hasStroke ? tokenField("Stroke width", "strokeWidth", "dimension", node, source) : nil,
            tokenField("Outline", "outline.color", "color", node, source),
            hasOutline ? tokenField("Outline width", "outline.width", "dimension", node, source) : nil,
            hasOutline ? tokenField("Outline offset", "outline.offset", "dimension", node, source) : nil,
            !["ellipse", "path"].contains(node.kind) ? tokenField("Corner radius", "radius", "dimension", node, source) : nil,
        ].compactMap { $0 }
    }

    func pathFields(of node: DocNode, _ source: JSONValue) -> [LayerProperty] {
        guard node.kind == "path" else { return [] }
        return (source["stroke"] == nil ? [] : [
            choice("Line ends", "strokeCap", [("butt", "Flat"), ("round", "Round"), ("square", "Square")], source, on: node.id),
            choice("Line corners", "strokeJoin", [("miter", "Sharp"), ("round", "Round"), ("bevel", "Cut off")], source, on: node.id),
        ]) + (source["fill"] == nil ? [] : [
            choice("Overlaps", "fillRule", [("nonzero", "Filled"), ("evenodd", "Cut out")], source, on: node.id),
        ])
    }

    /// A component, or a layer around this one, can have it on.
    func mirrorField(of node: DocNode) -> LayerProperty? {
        let isInstance = component(of: node) != nil
        guard isInstance || ["path", "image", "frame"].contains(node.kind) else { return nil }
        #if os(macOS)
        let hint = "Turns icons that point somewhere, such as a back arrow, around in Arabic, Hebrew and other right-to-left languages. Leave it off for logos and photos."
        #else
        let hint = "Turns icons that point somewhere, such as a back arrow, around in right-to-left languages"
        #endif
        let around = ancestors(of: node.id).first.flatMap { reply?.screen.node($0) }?.mirrored ?? false
        return toggleField("Mirror drawing", "mirror", node.mirrored == true, on: node.id, hint: hint, saysOff: isInstance || around)
    }

    /// How an auto layout frame places its layers, without its padding.
    func layoutFields(of node: DocNode, _ source: JSONValue) -> [LayerProperty] {
        let isRow = source["layout.direction"]?.string == "row"
        var wrap = toggleField("Wrap", "layout.wrap", source["layout.wrap"]?.bool == true, on: node.id,
                               hint: isRow ? "Layers that don’t fit the width flow onto a new line" : "Layers that don’t fit the height flow into a new column")
        #if os(macOS)
        if source["layout.wrap"]?.bool == true, !isRow, source["height"] == nil || source["height"]?.string == "hug" {
            wrap.note = "This column hugs its height, so it never runs out of room. Give it a height to wrap."
        }
        #endif
        return [
            LayerProperty(title: "Direction", value: "", edit: .choice(source["layout.direction"]?.string ?? "column", [("row", "Row"), ("column", "Column")]) { [weak self] in
                self?.set("layout.direction", $0, on: node.id)
            }, field: "layout.direction"),
            wrap,
            tokenField("Gap", "layout.gap", "dimension", node, source),
        ]
    }

    // MARK: Kinds of fields

    private func component(of node: DocNode) -> ProjectInfo.ComponentInfo? {
        node.component.flatMap { id in project?.components.first { $0.id == id } }
    }

    /// A prop or one of its options, as the inspector calls it.
    private static func fieldName(_ name: String) -> String {
        name.capitalizedWords
    }

    func points(_ v: Double) -> String { "\(formatted(v)) pt" }

    /// A token by its name with what it comes to, or a value as it is.
    func property(_ title: String, _ value: JSONValue?, isColor: Bool = false, unit: String = " pt") -> LayerProperty? {
        switch value {
        case nil, .null?, .object?, .array?: return nil
        case .bool(let on)?: return LayerProperty(title: title, value: on ? "On" : "Off")
        case .number(let n)?:
            // The one number that isn't a length.
            if title == "Opacity" { return LayerProperty(title: title, value: "\(Int((n * 100).rounded()))%") }
            return LayerProperty(title: title, value: formatted(n) + unit)
        case .string(let s)?:
            if s.hasPrefix("{"), s.hasSuffix("}") {
                let token = tokens.first { $0.reference == s }
                return LayerProperty(title: title, value: tokenName(String(s.dropFirst().dropLast())), detail: token?.detail, color: token?.color?.displayP3)
            }
            guard isColor else {
                // Words of the format, such as "space-between", but not a file or a prop's text.
                let isWord = !unit.isEmpty && title != "File"
                return LayerProperty(title: title, value: isWord ? stateTitle(s) : s)
            }
            let rgba = cssHex(s).flatMap(AppSettings.rgba)
            return LayerProperty(title: title, value: s, detail: "Not from a token",
                                 color: rgba.map { v in [24, 16, 8, 0].map { Double(v >> UInt32($0) & 0xFF) / 255 } })
        }
    }

    /// A field that takes a token. It is listed without one too, to choose it.
    func tokenField(_ title: String, _ field: String, _ type: String, _ node: DocNode, _ source: JSONValue) -> LayerProperty {
        #if os(macOS)
        // Its picker shows the value.
        return LayerProperty(title: title, value: "", edit: .token(type), field: field)
        #else
        let raw = source[field], fits = tokens(for: field, on: node.kind).filter { $0.type == type }
        var row = property(title, raw, isColor: type == "color") ?? LayerProperty(title: title, value: raw == nil ? "None" : "Mixed")
        if let token = fits.first(where: { $0.reference == raw?.string }) {
            let notes = [token.detail, token.isWideGamut ? "outside sRGB" : nil, token.fields.contains(field) ? nil : "meant for other fields"]
            row.detail = notes.contains { $0 != nil } ? notes.compactMap { $0 }.joined(separator: ", ") : nil
        } else if raw?.number != nil, !fits.isEmpty {
            row.detail = "Not from a token"
        }
        row.edit = .token(type)
        row.field = field
        return row
        #endif
    }

    /// The size it has, and how it gets it: fixed, from its content, or from
    /// the auto layout around it.
    private func size(_ title: String, _ field: String, _ shown: Double, _ node: DocNode, _ source: JSONValue) -> LayerProperty {
        let raw = source[field]
        let mode = raw?.string == "fill" ? "fill" : raw == nil || raw?.string == "hug" ? "hug" : "fixed"
        let isToken = mode == "fixed" && raw?.string != nil
        var modes = ["fixed"]
        if mode == "hug" || source["layout"] != nil || ["text", "path"].contains(node.kind) || node.component != nil { modes.append("hug") }
        if mode == "fill" || isPlacedByLayout(node.id) { modes.append("fill") }
        return LayerProperty(title: title, value: points(shown), detail: isToken ? raw?.string.map { tokenName(String($0.dropFirst().dropLast())) } : nil,
                             edit: .size(field, shown: raw?.number ?? shown, mode: mode, modes: modes, isTyped: mode == "fixed" && !isToken), field: field)
    }

    private func numberProperty(_ title: String, _ field: String, _ value: Double) -> LayerProperty {
        LayerProperty(title: title, value: points(value), edit: .number(field, value), field: field)
    }

    /// Off is the default, so the base design leaves it out. A breakpoint or
    /// state says so, as the design without it may have it on.
    func toggleField(_ title: String, _ field: String, _ on: Bool, on node: String, hint: String? = nil, saysOff: Bool = false) -> LayerProperty {
        LayerProperty(title: title, value: "", edit: .toggle(on, hint: hint) { [weak self] new in
            guard let self else { return }
            set(field, new ? true : overriding || saysOff ? false : nil, on: node)
        }, field: field)
    }

    /// One of a few named values, the first being the default.
    private func choice(_ title: String, _ field: String, _ options: [(value: String, name: String)], _ source: JSONValue, on node: String) -> LayerProperty {
        LayerProperty(title: title, value: "", edit: .choice(source[field]?.string ?? options[0].value, options) { [weak self] new in
            guard let self else { return }
            set(field, new == options[0].value && !overriding ? nil : new, on: node)
        }, field: field)
    }

    private func propProperty(_ name: String, _ prop: ProjectInfo.ComponentInfo.Prop, _ value: JSONValue?, on node: String) -> LayerProperty? {
        let title = Self.fieldName(name), field = "props.\(name)"
        switch prop.type {
        case "enum":
            return LayerProperty(title: title, value: "", edit: .choice(value?.string ?? "", (prop.options ?? []).map { ($0, Self.fieldName($0)) }) { [weak self] in
                self?.set(field, $0, on: node)
            }, field: field)
        case "boolean":
            return LayerProperty(title: title, value: "", edit: .toggle(value?.bool ?? false, hint: nil) { [weak self] in self?.set(field, $0, on: node) }, field: field)
        case "number":
            #if !os(macOS)
            guard value?.number != nil else { return property(title, value, unit: "") }
            #endif
            return LayerProperty(title: title, value: value?.number.map(formatted) ?? "", edit: .number(field, value?.number), field: field)
        default:
            let words = editableText(field, of: node, inherited: prop.default?.string)
            return LayerProperty(title: title, value: words.shown, edit: .words(words, prompt: nil, previews: true), field: field)
        }
    }
}
