import AppKit
import SwiftUI

/// Quick actions on a layer. The canvas and layers panel context menus and the
/// Layer menu are built from this one list, so every action has the same name
/// and shortcut wherever it appears. The menus are native, so VoiceOver and
/// keyboard navigation work in them as in any Mac app.
enum LayerAction: CaseIterable {
    case cut, copy, paste, duplicate, delete
    case group, ungroup, addAutoLayout, wrapInAutoLayout, createComponent
    case moveIntoFrameAbove, moveOutOfFrame
    case bringToFront, bringForward, sendBackward, sendToBack
    case editPoints, union, subtract, intersect, exclude
    case addComment, rename

    /// Menu sections, separated by dividers.
    static let sections: [[LayerAction]] = [
        [.cut, .copy, .paste, .duplicate, .delete],
        [.group, .ungroup, .addAutoLayout, .wrapInAutoLayout, .createComponent],
        [.moveIntoFrameAbove, .moveOutOfFrame],
        [.bringToFront, .bringForward, .sendBackward, .sendToBack],
        [.editPoints, .union, .subtract, .intersect, .exclude],
        [.addComment, .rename],
    ]

    /// How the action combines a shape with the one below it.
    private var operation: BooleanOperation? {
        switch self {
        case .union: .union
        case .subtract: .subtract
        case .intersect: .intersect
        case .exclude: .exclude
        default: nil
        }
    }

    @MainActor func title(_ model: DocumentModel) -> String {
        switch self {
        case .cut: "Cut"
        case .copy: "Copy"
        case .paste: "Paste"
        case .duplicate: "Duplicate"
        case .delete: model.breakpoint.map { "Hide at \($0) and Wider" } ?? "Delete"
        case .group: "Group"
        case .ungroup: "Ungroup"
        case .addAutoLayout: "Add Auto Layout"
        case .wrapInAutoLayout: "Wrap in Auto Layout"
        case .createComponent: "Create Component…"
        case .moveIntoFrameAbove: "Move Into Frame Above"
        case .moveOutOfFrame: "Move Out of Frame"
        case .bringToFront: "Bring to Front"
        case .bringForward: "Bring Forward"
        case .sendBackward: "Send Backward"
        case .sendToBack: "Send to Back"
        case .editPoints: "Edit Points"
        case .union: "Union with Shape Below"
        case .subtract: "Subtract from Shape Below"
        case .intersect: "Intersect with Shape Below"
        case .exclude: "Exclude Overlap with Shape Below"
        case .addComment: "Add Comment…"
        case .rename: "Rename…"
        }
    }

    /// The shortcut, as an AppKit key equivalent.
    var key: (key: String, modifiers: NSEvent.ModifierFlags) {
        switch self {
        case .cut: ("x", .command)
        case .copy: ("c", .command)
        case .paste: ("v", .command)
        case .duplicate: ("d", .command)
        case .delete: ("\u{8}", [])
        case .group: ("g", .command)
        case .ungroup: ("g", [.command, .shift])
        case .addAutoLayout: ("a", [.command, .option])
        case .wrapInAutoLayout: ("a", [.command, .option, .shift])
        case .createComponent: ("k", [.command, .option])
        case .moveIntoFrameAbove: (String(UnicodeScalar(NSRightArrowFunctionKey)!), [.command, .option])
        case .moveOutOfFrame: (String(UnicodeScalar(NSLeftArrowFunctionKey)!), [.command, .option])
        case .bringToFront: ("]", [.command, .option])
        case .bringForward: ("]", .command)
        case .sendBackward: ("[", .command)
        case .sendToBack: ("[", [.command, .option])
        case .editPoints: ("e", [.command, .option])
        case .union: ("u", [.command, .option, .shift])
        case .subtract: ("s", [.command, .option, .shift])
        case .intersect: ("i", [.command, .option, .shift])
        case .exclude: ("e", [.command, .option, .shift])
        case .addComment: ("k", [.command, .shift])
        case .rename: ("r", .command)
        }
    }

    /// The same shortcut for SwiftUI menus.
    var shortcut: KeyboardShortcut {
        let (key, flags) = self.key
        var modifiers: EventModifiers = []
        if flags.contains(.command) { modifiers.insert(.command) }
        if flags.contains(.shift) { modifiers.insert(.shift) }
        if flags.contains(.option) { modifiers.insert(.option) }
        let equivalent: KeyEquivalent = switch self {
        case .delete: .delete
        case .moveIntoFrameAbove: .rightArrow
        case .moveOutOfFrame: .leftArrow
        default: KeyEquivalent(Character(key))
        }
        return KeyboardShortcut(equivalent, modifiers: modifiers)
    }

    /// Cut, copy, paste and delete come from the Edit menu, which sends them to
    /// whatever has focus, so text fields keep their own.
    var inEditMenu: Bool { [.cut, .copy, .paste, .delete].contains(self) }

    @MainActor func isEnabled(_ model: DocumentModel, on id: String?) -> Bool {
        if self == .paste { return model.reply != nil && model.pastedLayers() != nil }
        guard let id, model.sources[id] != nil else { return false }
        let position = model.shownPosition(of: id)
        switch self {
        case .ungroup: return model.isGroup(id)
        case .addAutoLayout: return !(model.isFrame(id) && model.sources[id]?["layout"] != nil)
        case .createComponent: return model.sources[id]?["type"]?.string != "instance"
        case .moveIntoFrameAbove: return model.frameAbove(id) != nil
        case .moveOutOfFrame: return model.parents[id] != nil
        case .editPoints: return model.isPath(id) || model.isShape(id)
        case .union, .subtract, .intersect, .exclude: return model.shapeBelow(id) != nil
        case .bringToFront, .bringForward: return position.map { $0.index < $0.count - 1 } ?? false
        case .sendBackward, .sendToBack: return position.map { $0.index > 0 } ?? false
        default: return true
        }
    }

    @MainActor func perform(_ model: DocumentModel, on id: String?) {
        if self == .paste { model.paste(near: id); return }
        guard let id, isEnabled(model, on: id) else { NSSound.beep(); return }
        let position = model.shownPosition(of: id)
        switch self {
        case .cut: model.copyLayer(id); model.delete(id)
        case .copy: model.copyLayer(id)
        case .paste: break
        case .duplicate: model.duplicate(id)
        case .delete: model.delete(id)
        case .group: model.group(id)
        case .ungroup: model.ungroup(id)
        case .addAutoLayout: model.addAutoLayout(id)
        case .wrapInAutoLayout: model.wrapInAutoLayout(id)
        case .createComponent: model.componentizing = id
        case .moveIntoFrameAbove: model.moveIntoFrameAbove(id)
        case .moveOutOfFrame: model.moveOutOfFrame(id)
        case .bringToFront: model.reorder(id, to: (position?.count ?? 1) - 1, "Brought to front")
        case .bringForward: model.reorder(id, to: (position?.index ?? 0) + 1, "Brought forward")
        case .sendBackward: model.reorder(id, to: max((position?.index ?? 0) - 1, 0), "Sent backward")
        case .sendToBack: model.reorder(id, to: 0, "Sent to back")
        case .editPoints: model.editPoints(of: id)
        case .union, .subtract, .intersect, .exclude: if let operation { model.combine(id, operation) }
        case .addComment: model.commentRequest = id
        case .rename: model.renaming = id
        }
    }

    /// The context menu for a layer, or for empty canvas when `id` is nil.
    /// On empty canvas, `commentHere` adds a comment where the menu was opened.
    @MainActor static func menu(for id: String?, model: DocumentModel,
                                commentHere: (() -> Void)? = nil) -> NSMenu {
        let menu = NSMenu(title: "Layer")
        menu.autoenablesItems = false
        let shown = id == nil ? [[LayerAction.paste], [.addComment]] : sections
        for (i, section) in shown.enumerated() {
            if i > 0 { menu.addItem(.separator()) }
            for action in section {
                let run = id == nil && action == .addComment ? commentHere : nil
                let item = ActionMenuItem(title: action.title(model)) {
                    if let run { run() } else { action.perform(model, on: id) }
                }
                item.keyEquivalent = action.key.key
                item.keyEquivalentModifierMask = action.key.modifiers
                item.isEnabled = run != nil || action.isEnabled(model, on: id)
                menu.addItem(item)
            }
        }
        return menu
    }
}

/// The same actions as SwiftUI menu items, for the layers panel and the
/// Layer menu. `edit` leaves out what the Edit menu already has.
struct LayerActionItems: View {
    @ObservedObject var model: DocumentModel
    let id: String?
    var includeEditMenu = true

    var body: some View {
        ForEach(Array(LayerAction.sections.enumerated()), id: \.offset) { i, section in
            if i > 0 { Divider() }
            ForEach(section.filter { includeEditMenu || !$0.inEditMenu }, id: \.self) { action in
                Button(action.title(model)) { action.perform(model, on: id) }
                    .keyboardShortcut(action.shortcut)
                    .disabled(!action.isEnabled(model, on: id))
            }
        }
    }
}

/// A menu item that runs a closure.
final class ActionMenuItem: NSMenuItem {
    private let handler: () -> Void

    init(title: String, handler: @escaping () -> Void) {
        self.handler = handler
        super.init(title: title, action: #selector(fire), keyEquivalent: "")
        target = self
    }

    required init(coder: NSCoder) { fatalError() }

    @objc private func fire() { handler() }
}

// MARK: The edits behind the actions

extension DocumentModel {
    /// The ids of a frame's layers, or the top-level ones for nil, in the
    /// order they have at the breakpoint shown, hidden ones included.
    private func children(of parent: String?) -> [String] {
        if let parent, let slot = slots[parent] { return layers(in: slot) }
        let container: JSONValue? = if let parent { sources[parent] } else { reply?.document }
        return (container?["children"]?.array ?? []).compactMap { $0["id"]?.string }
    }

    private func isShown(_ id: String) -> Bool { reply?.screen.node(id) != nil }

    /// Where a layer sits among all its siblings. `parent` is nil at the top level.
    func position(of id: String) -> (parent: String?, index: Int)? {
        let parent = parents[id]
        return children(of: parent).firstIndex(of: id).map { (parent, $0) }
    }

    /// Where a layer sits among the siblings people can see.
    func shownPosition(of id: String) -> (index: Int, count: Int)? {
        let shown = children(of: parents[id]).filter(isShown)
        return shown.firstIndex(of: id).map { ($0, shown.count) }
    }

    /// The core counts hidden layers too. This is the index for a `place`
    /// among the layers shown in `parent`, leaving out the one being moved.
    func storedIndex(in parent: String?, place: Int, moving id: String? = nil) -> Int {
        let others = children(of: parent).filter { $0 != id }
        let shown = others.filter(isShown)
        if place < shown.count { return others.firstIndex(of: shown[max(place, 0)]) ?? 0 }
        return shown.last.flatMap(others.firstIndex).map { $0 + 1 } ?? others.count
    }

    func isFrame(_ id: String) -> Bool { sources[id]?["type"]?.string == "frame" }

    /// A frame that holds layers of its own.
    func isGroup(_ id: String) -> Bool {
        isFrame(id) && !(sources[id]?["children"]?.array ?? []).isEmpty
    }

    func layerName(_ id: String) -> String { reply?.screen.node(id)?.displayName ?? id }

    /// Puts a layer on the clipboard as its JSON, so it can also be pasted into
    /// a file or an agent chat, and JSON from an agent can be pasted back.
    func copyLayer(_ id: String) {
        guard let json = layerJSON(id) else { return }
        let pasteboard = NSPasteboard.general
        pasteboard.clearContents()
        pasteboard.setString(json, forType: .string)
        announce("Copied \(layerName(id))")
    }

    /// A layer as it is stored, with everything inside it.
    func layerJSON(_ id: String) -> String? {
        guard let node = sources[id],
              let data = try? JSONSerialization.data(withJSONObject: node.any, options: [.prettyPrinted, .sortedKeys])
        else { return nil }
        return String(decoding: data, as: UTF8.self)
    }

    /// Layers on the clipboard: one layer's JSON, or a list of them.
    func pastedLayers() -> [JSONValue]? {
        guard let text = NSPasteboard.general.string(forType: .string),
              let first = text.first(where: { !$0.isWhitespace }), first == "{" || first == "[",
              let value = try? JSONDecoder().decode(JSONValue.self, from: Data(text.utf8))
        else { return nil }
        let nodes = value.array ?? [value]
        let valid = !nodes.isEmpty && nodes.allSatisfy { $0["id"]?.string != nil && $0["type"]?.string != nil }
        return valid ? nodes : nil
    }

    /// Pastes into the selected frame or slot, or beside the selected layer.
    func paste(near id: String?) {
        guard let nodes = pastedLayers() else { NSSound.beep(); return }
        if let id, takesLayers(id) {
            insert(nodes, parent: id, index: nil, done: "Pasted")
        } else if let id, let at = position(of: id) {
            insert(nodes, parent: at.parent, index: at.index + 1, done: "Pasted")
        } else {
            insert(nodes, parent: nil, index: nil, done: "Pasted")
        }
    }

    /// Places a copy just after the layer, nudged when it is not in auto layout.
    func duplicate(_ id: String) {
        guard let node = sources[id], let at = position(of: id) else { return }
        insert([node], parent: at.parent, index: at.index + 1, done: "Duplicated")
    }

    /// Adds layers with fresh ids. Free-placed layers move 16 points so the copy
    /// does not hide the original; in auto layout the layout places them.
    private func insert(_ nodes: [JSONValue], parent: String?, index: Int?, done: String) {
        guard let core else { return }
        let inLayout = parent.map(hasLayout) ?? false
        var taken = Set(sources.keys)
        var added: [String] = []
        do {
            for (offset, value) in nodes.enumerated() {
                guard var node = value.any as? [String: Any] else { continue }
                node = Self.withFreshIDs(node, taken: &taken)
                if inLayout, node["absolute"] as? Bool != true {
                    node["x"] = nil
                    node["y"] = nil
                } else {
                    // Token positions stay as they are.
                    for key in ["x", "y"] where !(node[key] is String) {
                        node[key] = ((node[key] as? Double) ?? 0) + 16
                    }
                }
                // Where it goes says the slot, not where it was copied from.
                if parent.map(takesLayers) ?? true { node["slot"] = nil }
                var fields = container(parent)
                fields["node"] = node
                if let index { fields["index"] = index + offset }
                guard let request = command("add_node", fields) else { return }
                try core.call(request)
                added.append(node["id"] as? String ?? "")
            }
        } catch {
            report(error, "Couldn’t paste the layer")
        }
        reload()
        if let last = added.last {
            selection = last
            announce("\(done) \(layerName(last))")
        }
    }

    /// Gives a layer and everything inside it ids not used on the screen.
    private static func withFreshIDs(_ node: [String: Any], taken: inout Set<String>) -> [String: Any] {
        var node = node
        let base = (node["id"] as? String ?? "layer")
            .replacingOccurrences(of: #"-\d+$"#, with: "", options: .regularExpression)
        var id = base
        var n = 2
        while taken.contains(id) { id = "\(base)-\(n)"; n += 1 }
        taken.insert(id)
        node["id"] = id
        if let children = node["children"] as? [[String: Any]] {
            var fresh: [[String: Any]] = []
            for child in children { fresh.append(withFreshIDs(child, taken: &taken)) }
            node["children"] = fresh
        }
        return node
    }

    /// Which layers there are and what groups they are in is shared by the
    /// base design and every breakpoint, so these commands take no breakpoint.
    @discardableResult
    private func structural(_ fields: [String: Any], failure: String) -> [String: Any]? {
        guard let core, let screenID else { return nil }
        var request = fields
        request["screen"] = screenID
        do {
            let reply = try core.call(request)
            reload()
            return reply
        } catch {
            report(error, failure)
            return nil
        }
    }

    /// Wraps the layer in a new frame that hugs it. Returns the frame's id.
    @discardableResult
    func group(_ id: String) -> String? {
        let name = layerName(id)
        let group = newID("group")
        guard structural(["cmd": "group", "nodes": [id], "id": group], failure: "Couldn’t group the layer") != nil
        else { return nil }
        selection = group
        announce("Grouped \(name)")
        return group
    }

    /// Wraps the layer in a new auto layout column that hugs it, in one step,
    /// so it can take siblings and spacing without moving. Returns the
    /// frame's id.
    @discardableResult
    func wrapInAutoLayout(_ id: String) -> String? {
        let name = layerName(id)
        let stack = newID("stack")
        guard structural(["cmd": "group", "nodes": [id], "id": stack, "direction": "column"],
                         failure: "Couldn’t wrap the layer in auto layout") != nil
        else { return nil }
        selection = stack
        announce("Wrapped \(name) in auto layout")
        return stack
    }

    func ungroup(_ id: String) {
        let name = layerName(id)
        guard let reply = structural(["cmd": "ungroup", "node": id], failure: "Couldn’t ungroup the layer") else {
            return
        }
        selection = (reply["children"] as? [String])?.first
        announce("Ungrouped \(name)")
    }

    /// The frame shown just before a layer among its siblings, which Move Into
    /// Frame Above puts it in. For an instance that is its last slot, and for
    /// the first layer in a slot it is the slot before.
    func frameAbove(_ id: String) -> String? {
        let shown = children(of: parents[id]).filter(isShown)
        guard let i = shown.firstIndex(of: id) else { return nil }
        if i > 0 { return takesLayers(shown[i - 1]) ? shown[i - 1] : slotFrames(of: shown[i - 1]).last }
        guard let slot = parents[id], let instance = slots[slot]?.instance else { return nil }
        let frames = slotFrames(of: instance)
        guard let at = frames.firstIndex(of: slot), at > 0 else { return nil }
        return frames[at - 1]
    }

    /// Whether a layer can go into `frame` (nil: the top level): a frame or slot that
    /// is not the layer itself or inside it.
    func canMove(_ id: String, into frame: String?) -> Bool {
        guard let frame else { return true }
        guard takesLayers(frame) else { return false }
        return frame != id && !ancestors(of: frame).contains(id)
    }

    /// Puts a layer last in the frame shown before it.
    func moveIntoFrameAbove(_ id: String) {
        guard let frame = frameAbove(id) else { NSSound.beep(); return }
        moveInto(id, frame: frame, place: nil, "Moved \(layerName(id)) into \(layerName(frame))")
    }

    /// Puts a layer just after the frame it is in, among that frame's
    /// siblings. A layer in a slot goes after the instance.
    func moveOutOfFrame(_ id: String) {
        guard let frame = parents[id].map({ slots[$0]?.instance ?? $0 }), let place = shownPosition(of: frame)?.index else { NSSound.beep(); return }
        let outer = parents[frame].map(layerName) ?? "the screen"
        moveInto(id, frame: parents[frame], place: place + 1, "Moved \(layerName(id)) out to \(outer)")
    }

    /// Moves a layer into another frame (nil: the top level), at a `place`
    /// among the layers shown there, or last. Every layout shares the layer
    /// tree, so this changes all of them; at a breakpoint, `place` is in its
    /// order. In the frame the layer is in, it is a reorder.
    func moveInto(_ id: String, frame: String?, place: Int?, _ done: String) {
        guard frame != parents[id] || place == nil || shownPosition(of: id)?.index != place else { return }
        guard canMove(id, into: frame) else { NSSound.beep(); return }
        let index: Any = place.map { storedIndex(in: frame, place: $0, moving: id) } ?? NSNull()
        guard let core, let request = command("move_into", container(frame).merging(["node": id, "index": index]) { $1 })
        else { return }
        do {
            try core.call(request)
            reload()
        } catch {
            report(error, "Couldn’t move the layer")
            return
        }
        selection = id
        announce(done)
    }

    /// Moves a layer to a `place` among the other siblings shown. At a
    /// breakpoint, only the order from there up changes.
    func reorder(_ id: String, to place: Int, _ done: String) {
        let index = storedIndex(in: parents[id], place: place, moving: id)
        guard let core, let request = command("reorder_node", ["node": id, "index": index]) else { return }
        do {
            try core.call(request)
            reload()
        } catch {
            report(error, "Couldn’t move the layer")
            return
        }
        selection = id
        announce(breakpoint.map { "\(done) at \($0) and wider" } ?? done)
    }

    /// Turns a frame into an auto layout stack that hugs its layers, so it
    /// grows and shrinks as they change. Any other layer is wrapped in one.
    /// The direction follows how the children are spread out.
    func addAutoLayout(_ id: String) {
        guard isFrame(id) else { wrapInAutoLayout(id); return }
        let target = id
        guard let core, sources[target]?["layout"] == nil else { return }
        let kids = reply?.screen.node(target)?.children.map(\.rect.cgRect) ?? []
        let spread = { (values: [CGFloat]) in (values.max() ?? 0) - (values.min() ?? 0) }
        let row = spread(kids.map(\.midX)) > spread(kids.map(\.midY))
        guard let request = command("add_auto_layout", ["node": target, "direction": row ? "row" : "column"])
        else { return }
        do {
            try core.call(request)
            reload()
        } catch {
            report(error, "Couldn’t add auto layout")
        }
        selection = target
        if sources[target]?["layout"] != nil { announce("Added auto layout") }
    }

    /// Names are the same at every breakpoint. An empty name clears it.
    func rename(_ id: String, to name: String) {
        guard let core, let screenID else { return }
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        do {
            try core.call(["cmd": "set", "screen": screenID, "node": id, "field": "name",
                           "value": trimmed.isEmpty ? NSNull() : trimmed])
            reload()
            announce("Renamed to \(layerName(id))")
        } catch {
            report(error, "Couldn’t rename the layer")
        }
    }
}

extension JSONValue {
    /// The value as Foundation objects, for sending back to the core.
    var any: Any {
        switch self {
        case .null: NSNull()
        case .bool(let b): b
        case .number(let n): n
        case .string(let s): s
        case .array(let a): a.map(\.any)
        case .object(let o): o.mapValues(\.any)
        }
    }
}
