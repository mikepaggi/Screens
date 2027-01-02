import SwiftUI

extension LayerAction {
    /// Its keys, for SwiftUI's menus.
    var shortcut: KeyboardShortcut {
        var modifiers: EventModifiers = []
        if keys.command { modifiers.insert(.command) }
        if keys.option { modifiers.insert(.option) }
        if keys.shift { modifiers.insert(.shift) }
        let key: KeyEquivalent = switch keys.key {
        case .character(let c): KeyEquivalent(c)
        case .delete: .delete
        case .return: .return
        case .leftArrow: .leftArrow
        case .rightArrow: .rightArrow
        }
        return KeyboardShortcut(key, modifiers: modifiers)
    }
}
