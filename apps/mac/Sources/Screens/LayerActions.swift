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
