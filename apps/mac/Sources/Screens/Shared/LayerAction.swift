import Foundation

/// Quick actions on a layer. Both apps build their menus from this one list, so
/// every action has the same name and shortcut wherever it appears.
enum LayerAction: CaseIterable {
    case cut, copy, paste, duplicate, delete
    case group, ungroup, addAutoLayout, wrapInAutoLayout, createComponent
    case moveIntoFrameAbove, moveOutOfFrame
    case bringToFront, bringForward, sendBackward, sendToBack
    case editText
    case editPoints, union, subtract, intersect, exclude
    case addComment, rename

    /// Menu sections, separated by dividers. `editText` is only in the iPad app's: on the
    /// Mac a double-click or Return is enough.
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
        case .delete: model.deleteTitle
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
        case .editText: "Edit Text"
        case .editPoints: "Edit Points"
        case .union: "Union with Shape Below"
        case .subtract: "Subtract from Shape Below"
        case .intersect: "Intersect with Shape Below"
        case .exclude: "Exclude Overlap with Shape Below"
        case .addComment: "Add Comment…"
        case .rename: "Rename…"
        }
    }

    /// Its keys, the same in every app.
    struct Shortcut {
        enum Key { case character(Character), delete, `return`, leftArrow, rightArrow }
        let key: Key
        var command = true, option = false, shift = false
    }

    var keys: Shortcut {
        func key(_ c: Character, option: Bool = false, shift: Bool = false) -> Shortcut {
            Shortcut(key: .character(c), option: option, shift: shift)
        }
        return switch self {
        case .cut: key("x")
        case .copy: key("c")
        case .paste: key("v")
        case .duplicate: key("d")
        case .delete: Shortcut(key: .delete, command: false)
        case .group: key("g")
        case .ungroup: key("g", shift: true)
        case .addAutoLayout: key("a", option: true)
        case .wrapInAutoLayout: key("a", option: true, shift: true)
        case .createComponent: key("k", option: true)
        case .moveIntoFrameAbove: Shortcut(key: .rightArrow, option: true)
        case .moveOutOfFrame: Shortcut(key: .leftArrow, option: true)
        case .bringToFront: key("]", option: true)
        case .bringForward: key("]")
        case .sendBackward: key("[")
        case .sendToBack: key("[", option: true)
        case .editText: Shortcut(key: .return, command: false)
        case .editPoints: key("e", option: true)
        case .union: key("u", option: true, shift: true)
        case .subtract: key("s", option: true, shift: true)
        case .intersect: key("i", option: true, shift: true)
        case .exclude: key("e", option: true, shift: true)
        case .addComment: key("k", shift: true)
        case .rename: key("r")
        }
    }

    /// Cut, copy, paste and delete come from the Edit menu, which sends them to
    /// whatever has focus, so text fields keep their own.
    var inEditMenu: Bool { [.cut, .copy, .paste, .delete].contains(self) }

    @MainActor func isEnabled(_ model: DocumentModel, on id: String?) -> Bool {
        if self == .paste { return model.reply != nil && (Host.pastingAsks || model.pastedLayers() != nil) }
        guard let id, model.sources[id] != nil else { return false }
        let position = model.shownPosition(of: id)
        switch self {
        case .ungroup: return model.isGroup(id)
        case .addAutoLayout: return !(model.isFrame(id) && model.sources[id]?["layout"] != nil)
        case .createComponent: return model.sources[id]?["type"]?.string != "instance"
        case .moveIntoFrameAbove: return model.frameAbove(id) != nil
        case .moveOutOfFrame: return model.parents[id] != nil
        case .editText: return model.canType(in: id)
        case .editPoints: return model.isPath(id) || model.isShape(id)
        case .union, .subtract, .intersect, .exclude: return model.shapeBelow(id) != nil
        case .bringToFront, .bringForward: return position.map { $0.index < $0.count - 1 } ?? false
        case .sendBackward, .sendToBack: return position.map { $0.index > 0 } ?? false
        default: return true
        }
    }

    @MainActor func perform(_ model: DocumentModel, on id: String?) {
        if self == .paste { model.paste(near: id); return }
        guard let id, isEnabled(model, on: id) else { Host.beep(); return }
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
        case .editText:
            model.selection = id
            model.typingRequest = id
        case .editPoints: model.editPoints(of: id)
        case .union, .subtract, .intersect, .exclude: if let operation { model.combine(id, operation) }
        case .addComment: model.commentRequest = id
        case .rename: model.renaming = id
        }
    }
}
