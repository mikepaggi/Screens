import SwiftUI

/// The states the core suggests for a component, in the order they apply.
private let suggestedLooks = ["hover", "pressed", "selected", "invalid", "disabled", "focus"]

/// A component in one of its states, for one variant or whatever the variant.
struct ComponentLook: Equatable {
    struct Variant: Hashable { let prop: String, option: String }
    /// `hover`, or `invalid+focus` for both at once.
    var name: String
    var variant: Variant?
    var layer: String?
}

/// What a look shows and changes, from `component_look`.
private struct LookReply: Decodable {
    struct Layer: Decodable, Identifiable {
        let id: String
        let name: String?
        let kind: String
        let depth: Int
        let shown: JSONValue
        let changed: [String]
        var title: String { name ?? id }
    }
    let name: String
    let exists: Bool
    let when: String?
    let announce: String?
    let layers: [Layer]
}

extension DocumentModel {
    fileprivate func look(_ look: ComponentLook, of component: String) -> LookReply? {
        try? core?.call(request("component_look", look, of: component), as: LookReply.self)
    }

    private func request(_ cmd: String, _ look: ComponentLook, of component: String) -> [String: Any] {
        var request: [String: Any] = ["cmd": cmd, "component": component, "name": look.name]
        if let variant = look.variant {
            request["prop"] = variant.prop
            request["option"] = variant.option
        }
        return request
    }

    /// Changes a component, which can also change what the project says of it.
    private func change(_ request: [String: Any], _ field: String, on node: String) -> Bool {
        let done = apply(request, field, on: node)
        if done { refreshProject() }
        return done
    }

    /// Sets a field of the layer in the look being edited; nil takes it away
    /// there.
    @discardableResult
    func setLook(_ field: String, _ value: Any?, of component: String) -> Bool {
        guard let look = componentLook, let layer = look.layer else { return false }
        let request = request("set_component_look", look, of: component)
            .merging(["node": layer, "field": field, "value": value ?? NSNull()]) { $1 }
        return change(request, field, on: layer)
    }

    /// Leaves fields as they are without the look, as one step to undo each.
    func resetLook(_ field: String, of component: String) {
        guard let look = componentLook, let layer = look.layer else { return }
        let request = request("set_component_look", look, of: component).merging(["node": layer, "field": field]) { $1 }
        if change(request, field, on: layer) { announce("\(lookFieldTitle(field)) is as in the normal look") }
    }

    /// Changes what a state says, besides its look. Nil removes a field.
    @discardableResult
    func describeLook(_ field: String, _ text: String?, of component: String) -> Bool {
        guard let look = componentLook else { return false }
        return change(["cmd": "set_component_state", "component": component, "name": look.name, field: text ?? NSNull()], field, on: "")
    }

    func removeLook(of component: String) {
        guard let look = componentLook else { return }
        if change(["cmd": "remove_component_state", "component": component, "name": look.name], "states", on: "") {
            componentLook = nil
            announce("Removed \(componentStateTitle(look.name))")
        }
    }

    /// Adds a state with a name of its own. Returns why it failed, or nil.
    func createComponentState(_ name: String, when: String) -> String? {
        guard let core, let componentID else { return "No component is open" }
        do {
            try core.call(["cmd": "set_component_state", "component": componentID, "name": name, "when": when])
        } catch {
            return error.localizedDescription
        }
        refreshProject()
        reload()
        componentLook = ComponentLook(name: name)
        return nil
    }
}

/// `style.color` as people read it. Those without a control go by their path.
private func lookFieldTitle(_ field: String) -> String {
    switch field {
    case "fill": "Fill"
    case "stroke": "Stroke"
    case "strokeWidth": "Stroke width"
    case "radius": "Corner radius"
    case "opacity": "Opacity"
    case "visible": "Visible"
    case "outline", "outline.color": "Outline"
    case "outline.width": "Outline width"
    case "outline.offset": "Outline offset"
    case "style.color": "Color"
    case "style.typography": "Style"
    default: field
    }
}

/// Picks one of a component's states and edits how it looks, which its picture
/// shows beside the normal look.
struct LookEditor: View {
    @ObservedObject var model: DocumentModel
    let component: ProjectInfo.ComponentInfo

    @State private var reply: LookReply?

    private struct Key: Equatable { let look: ComponentLook?, revision: Int }

    /// The options of its enum props, which looks can differ by.
    private var variants: [ComponentLook.Variant] {
        (component.props ?? [:]).sorted { $0.key < $1.key }.filter { $0.value.type == "enum" }
            .flatMap { name, prop in (prop.options ?? []).map { ComponentLook.Variant(prop: name, option: $0) } }
    }

    private var layer: LookReply.Layer? {
        reply?.layers.first { $0.id == model.componentLook?.layer }
    }

    var body: some View {
        Section {
            statePicker
            Button("New State…") { model.stateSheet = .component }.sizedButtons()
        } header: {
            Text("States")
        } footer: {
            Text(model.componentLook == nil ? "Choose a state to change how the component looks in it."
                : reply?.exists == false ? "This looks like the normal look until you change something."
                : "Changes show wherever an instance is in this state.")
                .foregroundStyle(.secondary)
        }
        .onAppear(perform: load)
        .onChange(of: Key(look: model.componentLook, revision: model.revision)) { load() }
        if let look = model.componentLook, let reply, reply.name == look.name {
            if let refusal = model.inspectorRefusal { RefusalSection(refusal: refusal) }
            if let layer { appearance(layer, in: look).id("\(look)") }
            about(look, reply).id(look.name)
        }
    }

    // MARK: Choosing

    private var statePicker: some View {
        let has = component.states ?? []
        let rest = suggestedLooks.filter { !has.contains($0) }
        let current = model.componentLook?.name
        return SizedPicker("State", selection: Binding(get: { current ?? "" }, set: { show($0.isEmpty ? nil : $0) }),
                           value: current.map(title) ?? "Normal look") {
            Text("Normal look").tag("")
            Divider()
            ForEach(has, id: \.self) { Text(title($0)).tag($0) }
            if let current, !has.contains(current), !rest.contains(current) { Text(title(current)).tag(current) }
            Divider()
            ForEach(rest, id: \.self) { Text(title($0)).tag($0) }
        }
        .help("The state to change the look of. The picture then shows it beside the normal look")
    }

    private func title(_ name: String) -> String {
        component.states?.contains(name) == true ? componentStateTitle(name) : "\(componentStateTitle(name)) (no look yet)"
    }

    /// Another state keeps the variant and layer, to compare them.
    private func show(_ name: String?) {
        model.clearRefusal()
        guard let name else {
            model.componentLook = nil
            model.announce("Normal look")
            return
        }
        var look = model.componentLook ?? ComponentLook(name: name)
        look.name = name
        // Combined states come back in order.
        look.name = model.look(look, of: component.id)?.name ?? name
        model.componentLook = look
        model.announce(title(look.name))
    }

    private func load() {
        guard var look = model.componentLook else { reply = nil; return }
        guard let shown = model.look(look, of: component.id) else { reply = nil; return }
        reply = shown
        look.name = shown.name
        // It can be gone, or not picked yet.
        if !shown.layers.contains(where: { $0.id == look.layer }) {
            look.layer = (shown.layers.first { !$0.changed.isEmpty } ?? shown.layers.first)?.id
        }
        if look != model.componentLook { model.componentLook = look }
    }

    // MARK: Editing

    private func about(_ look: ComponentLook, _ reply: LookReply) -> some View {
        Section(componentStateTitle(look.name)) {
            text("When", "when", reply.when, prompt: "What causes it")
            text("Announce", "announce", reply.announce, prompt: "Read by VoiceOver as it appears")
            together(look)
            if reply.exists {
                Button("Remove \(componentStateTitle(look.name))", role: .destructive) { model.removeLook(of: component.id) }
                    .sizedButtons()
                    .help("Take away the state and everything it changes. Undo brings it back")
            }
        }
    }

    private func text(_ title: String, _ field: String, _ value: String?, prompt: String) -> some View {
        CommitField(title: title, value: value ?? "", prompt: prompt, wraps: true) {
            model.describeLook(field, $0.isEmpty ? nil : $0, of: component.id)
        }
    }

    /// A look for this state together with another one.
    @ViewBuilder private func together(_ look: ComponentLook) -> some View {
        let parts = look.name.components(separatedBy: "+")
        let others = suggestedLooks + component.ownStates.filter { !suggestedLooks.contains($0) }
        SizedPicker("Together with", selection: Binding(
            get: { parts.count == 1 ? "" : parts.dropFirst().joined(separator: "+") },
            set: { show($0.isEmpty ? parts[0] : "\(parts[0])+\($0)") }),
            value: parts.count == 1 ? "Nothing" : componentStateTitle(parts.dropFirst().joined(separator: "+"))) {
            Text("Nothing").tag("")
            Divider()
            if parts.count > 2 {
                let rest = parts.dropFirst().joined(separator: "+")
                Text(componentStateTitle(rest)).tag(rest)
            }
            ForEach(others.filter { $0 != parts[0] }, id: \.self) { Text(stateTitle($0)).tag($0) }
        }
        .help("For a look of its own when two states are on at once, such as invalid and focus")
    }

    @ViewBuilder private func appearance(_ layer: LookReply.Layer, in look: ComponentLook) -> some View {
        Section("Look") {
            if !variants.isEmpty {
                let name = { (v: ComponentLook.Variant) in "\(v.prop): \(v.option)" }
                SizedPicker("Variant", selection: Binding(get: { look.variant }, set: { variant in
                    model.clearRefusal()
                    model.componentLook?.variant = variant
                }), value: look.variant.map(name) ?? "Every variant") {
                    Text("Every variant").tag(ComponentLook.Variant?.none)
                    Divider()
                    ForEach(variants, id: \.self) { Text(name($0)).tag(ComponentLook.Variant?.some($0)) }
                }
                .help("Changes to one variant win over changes to every variant")
            }
            if let layers = reply?.layers, layers.count > 1 {
                SizedPicker("Layer", selection: Binding(get: { layer.id }, set: { id in
                    model.clearRefusal()
                    model.componentLook?.layer = id
                }), value: layer.title) {
                    ForEach(layers) { Text(String(repeating: "    ", count: $0.depth) + $0.title).tag($0.id) }
                }
            }
            fields(layer)
        }
        if !layer.changed.isEmpty {
            Section("Changed in this look") {
                ForEach(layer.changed, id: \.self) { field in
                    LabeledContent(lookFieldTitle(field)) {
                        Button("Reset") { model.resetLook(field, of: component.id) }
                            .sizedButtons()
                            .accessibilityLabel("Reset \(lookFieldTitle(field))")
                            .help("Leave it as it is without this change")
                    }
                }
            }
        }
    }

    @ViewBuilder private func fields(_ layer: LookReply.Layer) -> some View {
        let shown = layer.shown
        if layer.kind == "text" {
            token("Color", "style.color", type: "color", layer)
            token("Style", "style.typography", type: "typography", layer)
        } else if layer.kind != "instance" {
            if layer.kind != "image" { token("Fill", "fill", type: "color", layer) }
            token("Stroke", "stroke", type: "color", layer)
            if shown["stroke"] != nil { token("Stroke width", "strokeWidth", type: "dimension", layer) }
            token("Outline", "outline.color", type: "color", layer)
            if shown["outline.color"] != nil {
                token("Outline width", "outline.width", type: "dimension", layer)
                token("Outline offset", "outline.offset", type: "dimension", layer)
            }
            if !["ellipse", "path"].contains(layer.kind) { token("Corner radius", "radius", type: "dimension", layer) }
        }
        number("Opacity", "opacity", shown["opacity"]?.number ?? 1)
        Toggle("Visible", isOn: Binding(
            get: { shown["visible"]?.bool ?? true },
            set: { model.setLook("visible", $0, of: component.id) }))
    }

    private func token(_ title: String, _ field: String, type: String, _ layer: LookReply.Layer) -> some View {
        TokenPicker(title: title, field: field, type: type, current: layer.shown[field], tokens: model.tokens(for: field, on: layer.kind),
                    chooseRaw: { [model, id = component.id] in model.setLook(field, $0, of: id) },
                    cssColor: { [model] in model.cssHex($0).flatMap(Color.init(hex:)) },
                    // As on a screen, these two can be raw.
                    strict: model.strictTokens && field != "outline.offset" && !(layer.kind == "path" && field == "strokeWidth"),
                    allowRaw: { [model] in model.setStrictTokens(false) },
                    refusal: model.refusal.flatMap { $0.node == layer.id && $0.field == field ? $0 : nil },
                    picking: { [model] in model.picker(field, open: $0) }) {
            // An outline can't do without its color.
            model.setLook(field == "outline.color" && $0 == nil ? "outline" : field, $0, of: component.id)
        }
    }

    private func number(_ title: String, _ field: String, _ value: Double) -> some View {
        CommitField(title: title, value: formatted(value)) { text in
            guard let v = parseNumber(text) else {
                NSSound.beep()
                model.announce("\(text) is not a number")
                return false
            }
            return model.setLook(field, v, of: component.id)
        }
    }
}
