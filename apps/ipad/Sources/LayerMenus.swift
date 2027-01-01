import SwiftUI

/// What can be done to a layer, from the list both apps share. It is in the menu
/// of a layer on the canvas and in the list, in the Layer button over the canvas
/// or inspector, in the Layer menu with the Mac app's keys, and in VoiceOver's actions.
extension LayerAction {
    /// The ones this app has so far, in the Mac app's order.
    static let onIPad: [[LayerAction]] = {
        let has: Set<LayerAction> = [
            .cut, .copy, .paste, .duplicate, .delete, .group, .ungroup, .moveIntoFrameAbove, .moveOutOfFrame,
            .bringToFront, .bringForward, .sendBackward, .sendToBack,
        ]
        return sections.map { $0.filter(has.contains) }.filter { !$0.isEmpty }
    }()

    var symbol: String {
        switch self {
        case .cut: "scissors"
        case .copy: "document.on.document"
        case .paste: "document.on.clipboard"
        case .duplicate: "plus.square.on.square"
        case .delete: "trash"
        case .group: "rectangle.3.group"
        case .ungroup: "rectangle.dashed"
        case .moveIntoFrameAbove: "arrow.down.right.square"
        case .moveOutOfFrame: "arrow.up.left.square"
        case .bringToFront: "square.3.layers.3d.top.filled"
        case .bringForward: "square.2.layers.3d.top.filled"
        case .sendBackward: "square.2.layers.3d.bottom.filled"
        case .sendToBack: "square.3.layers.3d.bottom.filled"
        default: "square.on.square"
        }
    }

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

    /// All Screens shows no layers.
    @MainActor func isOffered(_ model: DocumentModel, on id: String?) -> Bool {
        !model.showAllScreens && isEnabled(model, on: id)
    }

    /// Does it after what is being typed is saved, as that can be about the same layer.
    @MainActor func run(_ model: DocumentModel, on id: String?) {
        UIResponder.finishTyping()
        DispatchQueue.main.async { if isOffered(model, on: id) { perform(model, on: id) } }
    }

    /// The menu of a layer on the canvas, or of empty canvas when `id` is nil.
    @MainActor static func menu(for id: String?, _ model: DocumentModel) -> UIMenu {
        UIMenu(children: (id == nil ? [[.paste]] : onIPad).map { section in
            UIMenu(options: .displayInline, children: section.map { action in
                var attributes: UIMenuElement.Attributes = action.isOffered(model, on: id) ? [] : .disabled
                if action == .delete { attributes.insert(.destructive) }
                return UIAction(title: action.title(model), image: UIImage(systemName: action.symbol), attributes: attributes) { _ in
                    action.run(model, on: id)
                }
            })
        })
    }
}

struct LayerActionItems: View {
    @ObservedObject var model: DocumentModel
    let id: String?

    var body: some View {
        ForEach(LayerAction.onIPad, id: \.self) { section in
            Section {
                ForEach(section, id: \.self) { action in
                    Button(action.title(model), systemImage: action.symbol, role: action == .delete ? .destructive : nil) { action.run(model, on: id) }
                        .disabled(!action.isOffered(model, on: id))
                }
            }
        }
    }
}

/// VoiceOver's actions on a layer in the list: only what can be done now.
struct LayerSpokenActions: View {
    let model: DocumentModel
    let id: String

    var body: some View {
        ForEach(LayerAction.onIPad.joined().filter { $0.isOffered(model, on: id) }, id: \.self) { action in
            Button(action.title(model)) { action.run(model, on: id) }
        }
    }
}

/// The same for the selected layer, where holding a finger on it isn't needed.
struct LayerMenuButton: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        Menu {
            LayerActionItems(model: model, id: model.selection)
        } label: {
            Image(systemName: "square.on.square").frame(minWidth: 44, minHeight: 44).contentShape(.rect)
        }
        // It opens upwards, which would turn the order around.
        .menuOrder(.fixed)
        .foregroundStyle(.primary)
        .padding(.horizontal, 6)
        .glassEffect(.regular, in: .capsule)
        .accessibilityLabel("Layer Actions")
        .accessibilityValue(model.selection.map(model.layerName) ?? "No layer selected")
    }
}

/// The Layer menu. Cut, Copy, Paste and Delete are in the Edit menu, which gives
/// them to a text that is being typed, or else to the canvas.
struct LayerCommands: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        ForEach(LayerAction.onIPad, id: \.self) { section in
            Section {
                ForEach(section.filter { !$0.inEditMenu }, id: \.self) { action in
                    Button(action.title(model)) { action.run(model, on: model.selection) }
                        .keyboardShortcut(action.shortcut)
                        .disabled(!action.isOffered(model, on: model.selection))
                }
            }
        }
    }
}
