import Foundation

struct PropertyGroup {
    let title: String
    var rows: [LayerProperty]
    /// The layer whose modes it has fields for, in place of rows.
    var modesOf: String?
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
        return groups.filter { !$0.rows.isEmpty || $0.modesOf != nil }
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
            // A state has a section of its own, which lists them.
            PropertyGroup(title: "Hidden here", rows: (state == nil ? hiddenHere : []).map { LayerProperty(title: "Layer", value: $0) }),
            modes(document),
            PropertyGroup(title: "Behavior", rows: notes.map { LayerProperty(title: "Note", value: $0) }),
        ]
    }

    private func properties(of node: DocNode, _ source: JSONValue) -> [PropertyGroup] {
        let component = node.component.flatMap { id in project?.components.first { $0.id == id } }
        let isText = node.kind == "text"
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

        let place = (isPlacedByLayout(node.id) ? [LayerProperty(title: "Position", value: "Set by auto layout")] : []) + placeFields(of: node, source)

        var type: [LayerProperty?] = []
        if let text = node.text {
            let isMissing = fontStyles(of: text.fontFamily ?? "") == nil
            type = [
                tokenField("Style", "style.typography", "typography", node, source),
                font(familyChoice(of: node, source), note: isMissing ? fontNote(node) : nil),
                LayerProperty(title: "Size", value: points(text.fontSize)),
                font(weightChoice(of: node, source)),
                LayerProperty(title: "Italic", value: "", edit: .toggle(isItalic(node, source), hint: nil) { [weak self] in self?.setItalic($0, node) },
                              field: "style.fontStyle", note: isMissing ? nil : fontNote(node)),
                text.lineHeight.map { LayerProperty(title: "Line height", value: String(format: "%g", ($0 * 100).rounded() / 100)) },
                field("Align", "style.align"),
                toggleField("Underline", "style.underline", text.underline == true, on: node.id),
                tokenField("Color", "style.color", "color", node, source),
            ]
        }
        let spans = (node.text?.spans ?? []).map { span in
            let looks = [span.link == true ? "Link" : nil, span.fontWeight.map { "weight \(formatted($0))" },
                         span.fontStyle == "italic" ? "italic" : nil, span.underline == true ? "underlined" : nil].compactMap { $0 }
            return LayerProperty(title: span.name, value: span.text, detail: looks.isEmpty ? nil : looks.joined(separator: ", ").capitalizedFirst)
        }

        let look = [
            lookFields(of: node, source),
            [field("Opacity", "opacity"), !isText && source["clip"]?.bool == false ? LayerProperty(title: "Clips its layers", value: "Off") : nil].compactMap { $0 },
        ].flatMap { $0 }
        let playback = node.kind != "image" ? [] : motion(of: node).map { motion in [
            LayerProperty(title: "Length", value: motion.length),
            LayerProperty(title: "Loop", value: source["playback.loop"]?.bool == false ? "Off" : "On"),
            LayerProperty(title: "Still frame", value: "At \(formatted(source["playback.still"]?.number ?? motion.still)) seconds",
                          detail: "Shown where nothing moves"),
        ] } ?? []

        var layout: [LayerProperty?] = []
        if source["layout"] != nil {
            layout = layoutFields(of: node, source)
            if source["layout.padding"]?.object != nil {
                layout += ["top", "right", "bottom", "left"].map { tokenField("Padding \($0)", "layout.padding.\($0)", "dimension", node, source) }
            } else {
                layout.append(tokenField("Padding", "layout.padding", "dimension", node, source))
            }
            layout += [field("Align", "layout.align"), field("Justify", "layout.justify")]
        }

        return [
            PropertyGroup(title: node.displayName, rows: about),
            PropertyGroup(title: "Props", rows: propFields(of: node, source)),
            PropertyGroup(title: "States", rows: stateFields(of: node, source)),
            PropertyGroup(title: "Position and size", rows: place),
            PropertyGroup(title: "Image", rows: node.kind == "image" ? [tokenField("File", "src", "file", node, source)] : []),
            PropertyGroup(title: "Playback", rows: playback),
            PropertyGroup(title: "Type", rows: type.compactMap { $0 }),
            PropertyGroup(title: "Links and styles", rows: spans),
            PropertyGroup(title: "Appearance", rows: look),
            PropertyGroup(title: "Path", rows: pathFields(of: node, source)),
            PropertyGroup(title: "Right to left", rows: [mirrorField(of: node)].compactMap { $0 }),
            setsModes(node.id) ? PropertyGroup(title: "Modes", rows: [], modesOf: node.id) : modes(source),
            PropertyGroup(title: "Auto layout", rows: layout.compactMap { $0 }),
            PropertyGroup(title: "Behavior", rows: behavior(of: node.id)),
        ]
    }

    // MARK: Values

    private func font(_ choice: FontChoice, note: String? = nil) -> LayerProperty {
        LayerProperty(title: choice.title, value: choice.shown, edit: .font(choice), field: choice.field, note: note)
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
