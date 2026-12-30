import Foundation

/// How a slot's frame places its layers, from the core.
struct SlotInfo: Decodable {
    let name: String
    /// `row` or `column`; nil without auto layout.
    let direction: String?
    let wrap: Bool?
}

/// A slot of an instance on the screen.
struct ShownSlot {
    let instance: String
    let name: String
    let direction: String?
    let wrap: Bool
}

/// A slot to outline on the canvas, in screen points.
struct SlotMark {
    let id: String
    let name: String
    let instance: String
    let area: CGRect
    let isEmpty: Bool
    let label: String?
}

extension DocNode {
    /// A layer of the screen itself, not one from a component.
    private var isOwn: Bool { !id.contains("/") }

    /// A frame inside a component that is a slot. When the component's root is
    /// the slot, the instance itself takes the layers.
    var isSlotFrame: Bool { slot != nil && !isOwn }

    /// What to say of a slot with no layers, which may show the component's own.
    var unfilled: String? {
        guard isSlotFrame, listedChildren.isEmpty else { return nil }
        return children.isEmpty ? "Empty" : "Default content"
    }

    /// The layers people can work with inside this one. Those inside an
    /// instance belong to its component, apart from what is in its slots.
    var listedChildren: [DocNode] {
        if slot != nil { return children.filter(\.isOwn) }
        return component == nil ? children : slotFrames
    }

    /// The slots in an instance, in paint order.
    private var slotFrames: [DocNode] {
        children.flatMap { $0.isOwn ? [] : $0.slot != nil ? [$0] : $0.slotFrames }
    }

    /// Where a layer can be dropped into this frame. A slot with nothing in it
    /// can have no size, so it gets one that is easy to hit.
    var dropArea: CGRect {
        let r = rect.cgRect
        guard slot != nil, children.isEmpty else { return r }
        return r.insetBy(dx: min(0, (r.width - 24) / 2), dy: min(0, (r.height - 24) / 2))
    }
}

extension ProjectInfo.ComponentInfo.Slot {
    /// "button or list-row, up to 2 layers".
    var takes: String {
        let what = allow.map { $0.isEmpty ? "Any layer" : $0.joined(separator: " or ") } ?? "Any layer"
        return max.map { "\(what), up to \($0)" } ?? what
    }
}

extension DocumentModel {
    /// Puts each slot shown between its instance and the layers in it.
    func indexSlots() {
        slots = [:]
        for (node, _) in reply?.screen.flattened() ?? [] {
            guard let slot = node.slot, let instance = node.id.components(separatedBy: "/").first else { continue }
            slots[node.id] = ShownSlot(instance: instance, name: slot.name, direction: slot.direction, wrap: slot.wrap ?? false)
            if node.id != instance { parents[node.id] = instance }
            for layer in layers(in: slots[node.id]!) { parents[layer] = node.id }
        }
    }

    /// The layers in a slot, hidden ones included.
    func layers(in slot: ShownSlot) -> [String] {
        (sources[slot.instance]?["children"]?.array ?? [])
            .filter { $0["slot"]?.string == slot.name }.compactMap { $0["id"]?.string }
    }

    /// The slots shown in an instance.
    func slotFrames(of instance: String) -> [String] {
        if slots[instance]?.instance == instance { return [instance] }
        guard sources[instance]?["type"]?.string == "instance" else { return [] }
        return reply?.screen.node(instance)?.listedChildren.map(\.id) ?? []
    }

    /// Whether layers can be put in it: a frame of the screen, or a slot.
    func takesLayers(_ id: String) -> Bool { isFrame(id) || slots[id] != nil }

    /// Whether a frame or slot has auto layout.
    func hasLayout(_ id: String) -> Bool {
        slots[id].map { $0.direction != nil } ?? (sources[id]?["layout"] != nil)
    }

    func isRow(_ id: String) -> Bool {
        (slots[id].map { $0.direction } ?? sources[id]?["layout"]?["direction"]?.string) == "row"
    }

    /// How a request to the core names a frame or slot to put layers in; nil
    /// is the top level.
    func container(_ id: String?) -> [String: Any] {
        guard let id else { return [:] }
        guard let slot = slots[id] else { return ["parent": id] }
        return ["parent": slot.instance, "slot": slot.name]
    }

    /// The slots of the innermost instance around the selection, or of the
    /// selected one, apart from a slot the selection is in, which is outlined
    /// as its frame. They have names while the instance or a slot is selected: beside a
    /// selected layer those would be in the way.
    func slotMarks() -> [SlotMark] {
        guard let selection, let screen = reply?.screen,
              let instance = ([selection] + ancestors(of: selection)).first(where: { !slotFrames(of: $0).isEmpty })
        else { return [] }
        let named = selection == instance || slots[selection] != nil
        let around = ancestors(of: selection)
        return slotFrames(of: instance).compactMap { id in
            guard id != instance, !around.contains(id), let node = screen.node(id), let slot = slots[id] else { return nil }
            let isEmpty = node.children.isEmpty
            return SlotMark(id: id, name: slot.name, instance: layerName(instance), area: node.dropArea, isEmpty: isEmpty,
                            label: named ? (isEmpty ? "\(slot.name), empty" : slot.name) : nil)
        }
    }
}
