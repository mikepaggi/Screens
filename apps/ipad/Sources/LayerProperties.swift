import Foundation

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
        case number(String, Double)
        /// Fixed, hugging or filling. The number can be typed when it is fixed.
        case size(String, shown: Double, mode: String, modes: [String], isTyped: Bool)
        case toggle(Bool, hint: String?, save: (Bool) -> Void)
        case choice(String, [(value: String, name: String)], save: (String) -> Void)
        case font(FontChoice)
        /// A design token of a type, or a raw value.
        case token(String)
    }
    /// The field it is, for saying why a change to it was refused.
    var field: String?
    /// Something to know about it, shown below.
    var note: String?

    enum Destination: Equatable {
        case screen(String)
        /// Nil for the normal design.
        case state(String?)
    }
}

struct PropertyGroup {
    let title: String
    var rows: [LayerProperty]
    /// What to know about all of them, shown below.
    var note: String?
}

/// What the inspector says about the selected layer, or the screen without one.
/// It is what the canvas shows: in its breakpoint, state, modes and language.
extension DocumentModel {
    var propertyGroups: [PropertyGroup] {
        let groups: [PropertyGroup]
        if let node = selectedNode, let source = sources[node.id] {
            groups = properties(of: node, source)
        } else if let id = selection, let slot = slots[id] {
            let takes = sources[slot.instance]?["component"]?.string
                .flatMap { c in project?.components.first { $0.id == c } }?.slots?[slot.name]
            groups = [PropertyGroup(title: "\(slot.name) slot", rows: [
                LayerProperty(title: "In", value: layerName(slot.instance)),
                takes.map { LayerProperty(title: "Takes", value: $0.takes, detail: $0.description) },
            ].compactMap { $0 })]
        } else {
            groups = screenProperties
        }
        return groups.filter { !$0.rows.isEmpty }
    }

    /// What VoiceOver gets of a layer. `read` is the role it has without one of its own.
    func accessibilityProperties(of node: DocNode, read: String?) -> [LayerProperty] {
        let roles = ["button", "link", "heading", "image", "text", "textfield", "checkbox", "switch", "radio", "slider", "tab",
                     "list", "listitem", "navigation", "header", "main", "footer", "group", "none"]
        let automatic = node.a11y.role == nil ? read.map { "Automatic (\($0))" } : nil
        let options = [("", automatic ?? "Automatic")] + roles.map { ($0, $0.capitalizedFirst) }
        var rows = [LayerProperty(title: "Role", value: "", edit: .choice(node.a11y.role ?? "", options) { [weak self] in
            self?.set("a11y.role", $0.isEmpty ? nil : $0, on: node.id)
        }, field: "a11y.role")]
        if node.a11y.role == "heading" {
            rows.append(LayerProperty(title: "Heading level", value: "", edit: .choice("\(node.a11y.level ?? 1)", (1...6).map { ("\($0)", "\($0)") }) { [weak self] in
                self?.set("a11y.level", Int($0), on: node.id)
            }, field: "a11y.level"))
        }
        let label = editableText("a11y.label", of: node.id)
        // With no label of its own, an image has its token's.
        rows.append(LayerProperty(title: "Label", value: label.shown,
                                  edit: .words(label, prompt: node.a11y.label ?? "Read by VoiceOver", previews: false), field: "a11y.label"))
        rows.append(toggle("Decorative", "a11y.hidden", node.a11y.hidden == true, on: node.id, hint: "Hides it from VoiceOver"))
        return rows
    }

    private var screenProperties: [PropertyGroup] {
        guard let reply else { return [] }
        let document = reply.document, screen = reply.screen
        let notes = document["behavior"]?["notes"]?.array?.compactMap(\.string) ?? []
        return [
            PropertyGroup(title: screen.name, rows: [
                document["description"]?.string.map { LayerProperty(title: "About", value: $0) },
                LayerProperty(title: "Size", value: "\(formatted(screen.width)) × \(formatted(screen.height))"),
                property("Fill", document["fill"], isColor: true),
            ].compactMap { $0 }),
            PropertyGroup(title: "Hidden Here", rows: hiddenHere.map { LayerProperty(title: "Layer", value: $0) }),
            modes(document),
            PropertyGroup(title: "Behavior", rows: notes.map { LayerProperty(title: "Note", value: $0) }),
        ]
    }

    private func properties(of node: DocNode, _ source: JSONValue) -> [PropertyGroup] {
        let component = node.component.flatMap { id in project?.components.first { $0.id == id } }
        let isText = node.kind == "text", isPath = node.kind == "path"
        func field(_ title: String, _ path: String, isColor: Bool = false) -> LayerProperty? { property(title, source[path], isColor: isColor) }

        var about = [LayerProperty(title: "Type", value: component.map { "Instance of \($0.name)" } ?? node.kind.capitalized)]
        if let text = node.text {
            let reference = source["text"]?.string.flatMap { $0.hasPrefix("{strings.") ? "String \($0.dropFirst(9).dropLast())" : nil }
            about.append(LayerProperty(title: "Text", value: text.content, detail: reference,
                                       edit: .words(editableText("text", of: node.id), prompt: nil, previews: true), field: "text"))
        }
        if let changed = reply?.overrides[node.id]?.object?.keys.sorted(), !changed.isEmpty {
            about.append(LayerProperty(title: "Changed here", value: changed.map { $0 == "childOrder" ? "layer order" : $0 }.joined(separator: ", ")))
        }

        let props = (component?.props ?? [:]).sorted { $0.key < $1.key }.compactMap { name, prop in
            // Names can have dots in them, which a path would split.
            propProperty(name, prop, source["props"]?.object?[name] ?? prop.default, on: node.id)
        }
        let statesOn = (source["states"]?.array ?? []).compactMap(\.string)
        // One that the component doesn't have can only be turned off.
        let states = component.map { c in c.ownStates + statesOn.filter { !c.ownStates.contains($0) } } ?? []
        let stateRows = states.map { name in
            LayerProperty(title: stateTitle(name), value: "", edit: .toggle(statesOn.contains(name), hint: nil) { [weak self] shown in
                guard let self else { return }
                let now = states.filter { $0 == name ? shown : statesOn.contains($0) }
                // In a state of the screen, none is a choice too.
                set("states", now.isEmpty && !overriding ? nil : now, on: node.id)
            }, field: name == states.last ? "states" : nil)
        }

        var place: [LayerProperty] = isPlacedByLayout(node.id) ? [LayerProperty(title: "Position", value: "Set by auto layout")] : [
            numberProperty("X", "x", source["x"]?.number ?? node.rect.x),
            numberProperty("Y", "y", source["y"]?.number ?? node.rect.y),
        ]
        place += [size("Width", "width", node.rect.w, node, source), size("Height", "height", node.rect.h, node, source)]

        var type: [LayerProperty?] = []
        if let text = node.text {
            let isMissing = fontStyles(of: text.fontFamily ?? "") == nil
            type = [
                token("Style", "style.typography", "typography", node, source),
                font(familyChoice(of: node, source), note: isMissing ? fontNote(node) : nil),
                LayerProperty(title: "Size", value: points(text.fontSize)),
                font(weightChoice(of: node, source)),
                LayerProperty(title: "Italic", value: "", edit: .toggle(isItalic(node, source), hint: nil) { [weak self] in self?.setItalic($0, node) },
                              field: "style.fontStyle", note: isMissing ? nil : fontNote(node)),
                text.lineHeight.map { LayerProperty(title: "Line height", value: String(format: "%g", ($0 * 100).rounded() / 100)) },
                field("Align", "style.align"),
                toggle("Underline", "style.underline", text.underline == true, on: node.id),
                token("Color", "style.color", "color", node, source),
            ]
        }
        let spans = (node.text?.spans ?? []).map { span in
            let looks = [span.link == true ? "Link" : nil, span.fontWeight.map { "weight \(formatted($0))" },
                         span.fontStyle == "italic" ? "italic" : nil, span.underline == true ? "underlined" : nil].compactMap { $0 }
            return LayerProperty(title: span.name, value: span.text, detail: looks.isEmpty ? nil : looks.joined(separator: ", ").capitalizedFirst)
        }

        // An instance looks the way its component does.
        let hasLook = !isText && component == nil && node.kind != "instance"
        let hasStroke = hasLook && source["stroke"] != nil, hasOutline = hasLook && source["outline.color"] != nil
        let look = isText ? [field("Opacity", "opacity")] : [
            hasLook && node.kind != "image" ? token("Fill", "fill", "color", node, source) : nil,
            hasLook ? token("Stroke", "stroke", "color", node, source) : nil,
            hasStroke ? token("Stroke width", "strokeWidth", "dimension", node, source) : nil,
            hasLook ? token("Outline", "outline.color", "color", node, source) : nil,
            hasOutline ? token("Outline width", "outline.width", "dimension", node, source) : nil,
            hasOutline ? token("Outline offset", "outline.offset", "dimension", node, source) : nil,
            hasLook && !["ellipse", "path"].contains(node.kind) ? token("Corner radius", "radius", "dimension", node, source) : nil,
            field("Opacity", "opacity"),
            source["clip"]?.bool == false ? LayerProperty(title: "Clips its layers", value: "Off") : nil,
            isPath && source["stroke"] != nil
                ? choice("Line ends", "strokeCap", [("butt", "Flat"), ("round", "Round"), ("square", "Square")], source, on: node.id) : nil,
            isPath && source["stroke"] != nil
                ? choice("Line corners", "strokeJoin", [("miter", "Sharp"), ("round", "Round"), ("bevel", "Cut off")], source, on: node.id) : nil,
            isPath && source["fill"] != nil
                ? choice("Overlaps", "fillRule", [("nonzero", "Filled"), ("evenodd", "Cut out")], source, on: node.id) : nil,
            component != nil || ["path", "image", "frame"].contains(node.kind) ? mirror(node, isInstance: component != nil) : nil,
        ]
        let playback = node.kind != "image" ? [] : motion(of: node).map { motion in [
            LayerProperty(title: "Length", value: motion.length),
            LayerProperty(title: "Loop", value: source["playback.loop"]?.bool == false ? "Off" : "On"),
            LayerProperty(title: "Still frame", value: "At \(formatted(source["playback.still"]?.number ?? motion.still)) seconds",
                          detail: "Shown where nothing moves"),
        ] } ?? []

        var layout: [LayerProperty?] = []
        if source["layout"] != nil {
            layout = [
                LayerProperty(title: "Direction", value: "", edit: .choice(source["layout.direction"]?.string ?? "column", [("row", "Row"), ("column", "Column")]) { [weak self] in
                    self?.set("layout.direction", $0, on: node.id)
                }, field: "layout.direction"),
                toggle("Wrap", "layout.wrap", source["layout.wrap"]?.bool == true, on: node.id,
                       hint: source["layout.direction"]?.string == "row" ? "Layers that don’t fit the width flow onto a new line"
                                                                        : "Layers that don’t fit the height flow into a new column"),
                token("Gap", "layout.gap", "dimension", node, source),
            ]
            if source["layout.padding"]?.object != nil {
                layout += ["top", "right", "bottom", "left"].map { token("Padding \($0)", "layout.padding.\($0)", "dimension", node, source) }
            } else {
                layout.append(token("Padding", "layout.padding", "dimension", node, source))
            }
            layout += [field("Align", "layout.align"), field("Justify", "layout.justify")]
        }

        return [
            PropertyGroup(title: node.displayName, rows: about),
            PropertyGroup(title: "Props", rows: props),
            PropertyGroup(title: "States", rows: stateRows),
            PropertyGroup(title: "Position and Size", rows: place),
            PropertyGroup(title: "Image", rows: node.kind == "image" ? [token("File", "src", "file", node, source)] : []),
            PropertyGroup(title: "Playback", rows: playback),
            PropertyGroup(title: "Type", rows: type.compactMap { $0 }),
            PropertyGroup(title: "Links and Styles", rows: spans),
            PropertyGroup(title: "Appearance", rows: look.compactMap { $0 }),
            PropertyGroup(title: "Auto Layout", rows: layout.compactMap { $0 }),
            setsModes(node.id) ? modes(on: node.id) : modes(source),
            PropertyGroup(title: "Behavior", rows: behavior(of: node.id)),
        ]
    }

    // MARK: Values

    private func points(_ v: Double) -> String { "\(formatted(v)) pt" }

    /// A token by its name with what it comes to, or a value as it is.
    private func property(_ title: String, _ value: JSONValue?, isColor: Bool = false, unit: String = " pt") -> LayerProperty? {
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
    private func token(_ title: String, _ field: String, _ type: String, _ node: DocNode, _ source: JSONValue) -> LayerProperty {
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
    }

    private func font(_ choice: FontChoice, note: String? = nil) -> LayerProperty {
        LayerProperty(title: choice.title, value: choice.shown, edit: .font(choice), field: choice.field, note: note)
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
    private func toggle(_ title: String, _ field: String, _ on: Bool, on node: String, hint: String? = nil, saysOff: Bool = false) -> LayerProperty {
        LayerProperty(title: title, value: "", edit: .toggle(on, hint: hint) { [weak self] new in
            guard let self else { return }
            set(field, new ? true : overriding || saysOff ? false : nil, on: node)
        }, field: field)
    }

    /// A component, or a layer around this one, can have it on.
    private func mirror(_ node: DocNode, isInstance: Bool) -> LayerProperty {
        let around = ancestors(of: node.id).first.flatMap { reply?.screen.node($0) }?.mirrored ?? false
        return toggle("Mirror drawing", "mirror", node.mirrored == true, on: node.id,
                      hint: "Turns icons that point somewhere, such as a back arrow, around in right-to-left languages", saysOff: isInstance || around)
    }

    /// One of a few named values, the first being the default.
    private func choice(_ title: String, _ field: String, _ options: [(value: String, name: String)], _ source: JSONValue, on node: String) -> LayerProperty {
        LayerProperty(title: title, value: "", edit: .choice(source[field]?.string ?? options[0].value, options) { [weak self] new in
            guard let self else { return }
            set(field, new == options[0].value && !overriding ? nil : new, on: node)
        }, field: field)
    }

    private func propProperty(_ name: String, _ prop: ProjectInfo.ComponentInfo.Prop, _ value: JSONValue?, on node: String) -> LayerProperty? {
        let title = name.capitalizedFirst, field = "props.\(name)"
        switch prop.type {
        case "enum":
            return LayerProperty(title: title, value: "", edit: .choice(value?.string ?? "", (prop.options ?? []).map { ($0, $0.capitalizedFirst) }) { [weak self] in
                self?.set(field, $0, on: node)
            }, field: field)
        case "boolean":
            return LayerProperty(title: title, value: "", edit: .toggle(value?.bool ?? false, hint: nil) { [weak self] in self?.set(field, $0, on: node) }, field: field)
        case "number":
            guard let number = value?.number else { return property(title, value, unit: "") }
            return LayerProperty(title: title, value: formatted(number), edit: .number(field, number), field: field)
        default:
            let words = editableText(field, of: node, inherited: prop.default?.string)
            return LayerProperty(title: title, value: words.shown, edit: .words(words, prompt: nil, previews: true), field: field)
        }
    }

    /// The modes a frame or an instance always uses. View has the ones only to look with.
    private func modes(on node: String) -> PropertyGroup {
        let rows = collections.map { c in
            LayerProperty(title: c.title, value: "", edit: .choice(modeHere(of: c.name, on: node) ?? "", modeChoices(of: c, on: node)) { [weak self] in
                self?.setMode($0.isEmpty ? nil : $0, of: c, on: node)
            }, field: c.id == collections.last?.id ? "modes" : nil)
        }
        return PropertyGroup(title: "Modes", rows: rows, note: savedModesNote)
    }

    private func modes(_ source: JSONValue) -> PropertyGroup {
        let set = source["modes"]?.object ?? [:]
        return PropertyGroup(title: "Modes", rows: set.sorted { $0.key < $1.key }.compactMap { name, mode in
            mode.string.map { LayerProperty(title: modeTitle(name), value: modeTitle($0)) }
        })
    }

    /// What a layer does, then what those inside an instance do.
    private func behavior(of node: String) -> [LayerProperty] {
        let all = reply?.document["behavior"]?["layers"]?.object ?? [:]
        let inside = all.keys.filter { $0.hasPrefix(node + "/") }.sorted()
        return ([node] + inside).flatMap { id -> [LayerProperty] in
            guard let does = all[id]?.object else { return [] }
            let part = id == node ? nil : String(id.dropFirst(node.count + 1))
            var rows: [LayerProperty] = []
            func add(_ title: String, _ value: String?, goes: LayerProperty.Destination? = nil) {
                if let value { rows.append(LayerProperty(title: title, value: value, detail: part.map { "On \($0)" }, goes: goes)) }
            }
            add("When used", does["action"]?.string)
            if let screen = does["goesTo"]?.string {
                let info = project?.screen(screen)
                add("Opens screen", info?.name ?? screen, goes: info.map { .screen($0.id) })
            }
            if let state = does["shows"]?.string {
                add("Shows state", state == "default" ? "Normal design" : stateTitle(state), goes: .state(state == "default" ? nil : state))
            }
            does["rules"]?.array?.compactMap(\.string).forEach { add("Rule", $0) }
            add("Notes", does["notes"]?.string)
            return rows
        }
    }
}
