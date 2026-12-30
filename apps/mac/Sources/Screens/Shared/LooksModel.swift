import Foundation

/// A component in one of its states, for one variant or whatever the variant.
struct ComponentLook: Equatable {
    struct Variant: Hashable { let prop: String, option: String }
    /// `hover`, or `invalid+focus` for both at once.
    var name: String
    var variant: Variant?
    var layer: String?
}

/// What a look shows and changes, from `component_look`.
struct LookReply: Decodable {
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
    func look(_ look: ComponentLook, of component: String) -> LookReply? {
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
func lookFieldTitle(_ field: String) -> String {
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
