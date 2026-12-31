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

    enum Destination: Equatable {
        case screen(String)
        /// Nil for the normal design.
        case state(String?)
    }
}

struct PropertyGroup {
    let title: String
    var rows: [LayerProperty]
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
            about.append(LayerProperty(title: "Text", value: text.content, detail: reference))
        }
        if let changed = reply?.overrides[node.id]?.object?.keys.sorted(), !changed.isEmpty {
            about.append(LayerProperty(title: "Changed here", value: changed.map { $0 == "childOrder" ? "layer order" : $0 }.joined(separator: ", ")))
        }

        let props = (component?.props ?? [:]).sorted { $0.key < $1.key }.compactMap { name, prop in
            // Names can have dots in them, which a path would split.
            property(name.capitalizedFirst, source["props"]?.object?[name] ?? prop.default, unit: "")
        }
        let states = (source["states"]?.array ?? []).compactMap(\.string).map(stateTitle)

        var place: [LayerProperty] = isPlacedByLayout(node.id) ? [LayerProperty(title: "Position", value: "Set by auto layout")] : [
            LayerProperty(title: "X", value: points(source["x"]?.number ?? node.rect.x)),
            LayerProperty(title: "Y", value: points(source["y"]?.number ?? node.rect.y)),
        ]
        place += [size("Width", source["width"], node.rect.w), size("Height", source["height"], node.rect.h)]

        var type: [LayerProperty?] = []
        if let text = node.text {
            type = [
                field("Style", "style.typography"),
                text.fontFamily.map { LayerProperty(title: "Font", value: $0) },
                LayerProperty(title: "Size", value: points(text.fontSize)),
                text.fontWeight.map { LayerProperty(title: "Weight", value: formatted($0)) },
                text.fontStyle == "italic" ? LayerProperty(title: "Italic", value: "On") : nil,
                text.lineHeight.map { LayerProperty(title: "Line height", value: String(format: "%g", ($0 * 100).rounded() / 100)) },
                field("Align", "style.align"),
                text.underline == true ? LayerProperty(title: "Underline", value: "On") : nil,
                field("Color", "style.color", isColor: true),
            ]
        }
        let spans = (node.text?.spans ?? []).map { span in
            let looks = [span.link == true ? "Link" : nil, span.fontWeight.map { "weight \(formatted($0))" },
                         span.fontStyle == "italic" ? "italic" : nil, span.underline == true ? "underlined" : nil].compactMap { $0 }
            return LayerProperty(title: span.name, value: span.text, detail: looks.isEmpty ? nil : looks.joined(separator: ", ").capitalizedFirst)
        }

        let look = isText ? [field("Opacity", "opacity")] : [
            field("Fill", "fill", isColor: true),
            field("Stroke", "stroke", isColor: true), field("Stroke width", "strokeWidth"),
            field("Outline", "outline.color", isColor: true), field("Outline width", "outline.width"), field("Outline offset", "outline.offset"),
            field("Corner radius", "radius"), field("Opacity", "opacity"),
            source["clip"]?.bool == false ? LayerProperty(title: "Clips its layers", value: "Off") : nil,
            isPath ? field("Line ends", "strokeCap") : nil, isPath ? field("Line corners", "strokeJoin") : nil,
            node.mirrored == true ? LayerProperty(title: "Right to left", value: "Mirrored") : nil,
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
                LayerProperty(title: "Direction", value: source["layout.direction"]?.string == "row" ? "Row" : "Column"),
                source["layout.wrap"]?.bool == true ? LayerProperty(title: "Wrap", value: "On") : nil,
                field("Gap", "layout.gap"),
            ]
            if let sides = source["layout.padding"]?.object {
                layout += ["top", "right", "bottom", "left"].map { property("Padding \($0)", sides[$0]) }
            } else {
                layout.append(field("Padding", "layout.padding"))
            }
            layout += [field("Align", "layout.align"), field("Justify", "layout.justify")]
        }

        return [
            PropertyGroup(title: node.displayName, rows: about),
            PropertyGroup(title: "Props", rows: props),
            PropertyGroup(title: "States", rows: states.map { LayerProperty(title: $0, value: "On") }),
            PropertyGroup(title: "Position and Size", rows: place),
            PropertyGroup(title: "Image", rows: node.kind == "image" ? [field("File", "src")].compactMap { $0 } : []),
            PropertyGroup(title: "Playback", rows: playback),
            PropertyGroup(title: "Type", rows: type.compactMap { $0 }),
            PropertyGroup(title: "Links and Styles", rows: spans),
            PropertyGroup(title: "Appearance", rows: look.compactMap { $0 }),
            PropertyGroup(title: "Auto Layout", rows: layout.compactMap { $0 }),
            modes(source),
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

    /// The size it has, and how it gets it.
    private func size(_ title: String, _ value: JSONValue?, _ shown: Double) -> LayerProperty {
        let how: String? = switch value?.string {
        case "fill": "Fills the space"
        case "hug": "Hugs its content"
        case let token?: tokenName(String(token.dropFirst().dropLast()))
        case nil: value?.number == nil ? "Hugs its content" : "Fixed"
        }
        return LayerProperty(title: title, value: points(shown), detail: how)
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
