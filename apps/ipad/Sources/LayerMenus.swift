import SwiftUI

/// What can be done to a layer, from the list both apps share. It is in the menu
/// of a layer on the canvas and in the list, in the Layer button over the canvas
/// or inspector, in the Layer menu with the Mac app's keys, and in VoiceOver's actions.
extension LayerAction {
    /// The ones this app has so far, in the Mac app's order.
    static let onIPad: [[LayerAction]] = {
        let has: Set<LayerAction> = [
            .cut, .copy, .paste, .duplicate, .delete, .group, .ungroup, .createComponent,
            .moveIntoFrameAbove, .moveOutOfFrame,
            .bringToFront, .bringForward, .sendBackward, .sendToBack,
        ]
        return [[.editText]] + sections.map { $0.filter(has.contains) }.filter { !$0.isEmpty }
    }()

    var symbol: String {
        switch self {
        case .cut: "scissors"
        case .copy: "document.on.document"
        case .paste: "document.on.clipboard"
        case .duplicate: "plus.square.on.square"
        case .delete: "trash"
        case .editText: "character.cursor.ibeam"
        case .group: "rectangle.3.group"
        case .ungroup: "rectangle.dashed"
        case .createComponent: "plus.square.dashed"
        case .moveIntoFrameAbove: "arrow.down.right.square"
        case .moveOutOfFrame: "arrow.up.left.square"
        case .bringToFront: "square.3.layers.3d.top.filled"
        case .bringForward: "square.2.layers.3d.top.filled"
        case .sendBackward: "square.2.layers.3d.bottom.filled"
        case .sendToBack: "square.3.layers.3d.bottom.filled"
        default: "square.on.square"
        }
    }

    /// All Screens and the pages of the library show no layers.
    @MainActor func isOffered(_ model: DocumentModel, on id: String?) -> Bool {
        !model.showAllScreens && !model.showsLibraryItem && isEnabled(model, on: id)
    }

    /// Does it after what is being typed is saved, as that can be about the same layer.
    @MainActor func run(_ model: DocumentModel, on id: String?) {
        UIResponder.finishTyping()
        DispatchQueue.main.async { if isOffered(model, on: id) { perform(model, on: id) } }
    }

    /// The menu of a layer on the canvas, or of empty canvas when `id` is nil.
    @MainActor static func menu(for id: String?, _ model: DocumentModel) -> UIMenu {
        let sizes = id.map { id in
            UIMenu(title: LayerNudgeItems.title, image: UIImage(systemName: LayerNudgeItems.symbol), children: [LayerNudge.moves, LayerNudge.sizes].map { section in
                UIMenu(options: .displayInline, children: section.map { nudge in
                    UIAction(title: nudge.title, attributes: nudge.isEnabled(model, on: id) ? .keepsMenuPresented : .disabled) { _ in nudge.perform(model, on: id) }
                })
            })
        }
        let spacing = id.map { id in
            UIMenu(title: SpacingMenu.title, image: UIImage(systemName: SpacingMenu.symbol), children: SpacingMenu.items.map { section in
                UIMenu(options: .displayInline, children: section.map { item in
                    UIAction(title: SpacingMenu.title(item.field, up: item.up), attributes: model.hasLayout(id) ? .keepsMenuPresented : .disabled) { _ in
                        model.changeSpacing(item.field, up: item.up, on: id)
                    }
                })
            })
        }
        return UIMenu(children: (id == nil ? [[.paste]] : onIPad).map { section in
            UIMenu(options: .displayInline, children: section.map { action in
                var attributes: UIMenuElement.Attributes = action.isOffered(model, on: id) ? [] : .disabled
                if action == .delete { attributes.insert(.destructive) }
                return UIAction(title: action.title(model), image: UIImage(systemName: action.symbol), attributes: attributes) { _ in
                    action.run(model, on: id)
                }
            })
        } + [sizes, spacing].compactMap { $0 })
    }
}

/// Moving and resizing a layer without dragging it.
struct LayerNudgeItems: View {
    static let title = "Position and Size"
    static let symbol = "arrow.up.left.and.down.right.and.arrow.up.right.and.down.left"
    @ObservedObject var model: DocumentModel
    let id: String?

    var body: some View {
        Menu(Self.title, systemImage: Self.symbol) {
            ForEach([LayerNudge.moves, LayerNudge.sizes], id: \.self) { section in
                Section {
                    ForEach(section, id: \.self) { nudge in
                        Button(nudge.title) { if let id { nudge.perform(model, on: id) } }
                            .disabled(!nudge.isEnabled(model, on: id))
                    }
                }
            }
            // Stays open, to go on.
            .menuActionDismissBehavior(.disabled)
        }
        .disabled(id == nil)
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
        LayerNudgeItems(model: model, id: id)
        SpacingMenu(model: model, id: id) { model.changeSpacing($0, up: $1, on: id) }
            // Stays open, to go on.
            .menuActionDismissBehavior(.disabled)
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
        ToolCommands(model: model).disabled(model.reply == nil || model.showAllScreens)
        Divider()
        ForEach(LayerAction.onIPad, id: \.self) { section in
            Section {
                ForEach(section.filter { !$0.inEditMenu }, id: \.self) { action in
                    Button(action.title(model)) { action.run(model, on: model.selection) }
                        // Return is the canvas's own, as elsewhere it has other uses.
                        .keyboardShortcut(action == .editText ? nil : action.shortcut)
                        .disabled(!action.isOffered(model, on: model.selection))
                }
            }
        }
        LayerNudgeItems(model: model, id: model.selection)
        SpacingMenu(model: model, id: model.selection, hasKeys: true) { model.changeSpacing($0, up: $1, on: model.selection) }
    }
}
