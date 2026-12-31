import AppKit
import SwiftUI

/// The actions as native menus, so VoiceOver and keyboard navigation work in
/// them as in any Mac app.
extension LayerAction {
    /// The shortcut, as an AppKit key equivalent.
    var key: (key: String, modifiers: NSEvent.ModifierFlags) {
        var modifiers: NSEvent.ModifierFlags = []
        if keys.command { modifiers.insert(.command) }
        if keys.option { modifiers.insert(.option) }
        if keys.shift { modifiers.insert(.shift) }
        let key = switch keys.key {
        case .character(let c): String(c)
        case .delete: "\u{8}"
        case .leftArrow: String(UnicodeScalar(NSLeftArrowFunctionKey)!)
        case .rightArrow: String(UnicodeScalar(NSRightArrowFunctionKey)!)
        }
        return (key, modifiers)
    }

    /// The same shortcut for SwiftUI menus.
    var shortcut: KeyboardShortcut {
        var modifiers: EventModifiers = []
        if keys.command { modifiers.insert(.command) }
        if keys.option { modifiers.insert(.option) }
        if keys.shift { modifiers.insert(.shift) }
        let key: KeyEquivalent = switch keys.key {
        case .character(let c): KeyEquivalent(c)
        case .delete: .delete
        case .leftArrow: .leftArrow
        case .rightArrow: .rightArrow
        }
        return KeyboardShortcut(key, modifiers: modifiers)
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
