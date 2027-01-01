import SwiftUI

/// The open screen's layers, in the order of the Mac app's list. What is picked
/// here is picked on the canvas, and the other way around.
struct LayerList: View {
    @ObservedObject var model: DocumentModel
    @ObservedObject var outside: OutsideChanges
    let canvas: CanvasRef
    @State private var closed: Set<String> = []

    private var selection: Binding<String?> {
        Binding { model.selection } set: { id in
            guard let id else { return }
            model.selection = id
            canvas.view?.revealSelection()
        }
    }

    var body: some View {
        ScrollViewReader { reader in
            List(selection: selection) {
                Section {
                    ForEach(model.reply?.screen.layerRows(closed: closed) ?? [], id: \.node.id) { row($0) }
                } header: {
                    ListHeading("Layers")
                }
            }
            .listStyle(.sidebar)
            // The Edit menu gives these to the canvas only while that has the keyboard.
            .onKeyPress(phases: .down) { press in
                let action: LayerAction? = switch (press.key, press.modifiers) {
                case ("x", .command): .cut
                case ("c", .command): .copy
                case ("v", .command): .paste
                case (.delete, []): .delete
                default: nil
                }
                guard let action, action.isOffered(model, on: model.selection) else { return .ignored }
                action.run(model, on: model.selection)
                return .handled
            }
            // Layers of different screens can have the same ids.
            .onChange(of: model.screenID) { closed = [] }
            .onChange(of: model.selection) { show(model.selection, reader) }
        }
    }

    /// Opens the groups around a layer picked elsewhere, and scrolls to it.
    private func show(_ id: String?, _ reader: ScrollViewProxy) {
        guard let id else { return }
        closed.subtract(model.ancestors(of: id))
        DispatchQueue.main.async { reader.scrollTo(id) }
    }

    private func row(_ row: LayerListRow) -> some View {
        let node = row.node, open = !closed.contains(node.id)
        let changed = outside.state(ofLayer: node.id)
        func toggle() { if closed.remove(node.id) == nil { closed.insert(node.id) } }
        return HStack(spacing: 4) {
            // Nothing but room in the others, as a hidden button would take taps.
            if row.isGroup { FoldButton(isOpen: open, toggle: toggle) } else { Color.clear.frame(width: FoldButton.width, height: 1) }
            RowLabel(title: node.displayName, symbol: node.symbol, caption: node.unfilled).lineLimit(2)
            OutsideBadge(state: changed)
        }
        // Deep layers keep room for their names.
        .padding(.leading, CGFloat(min(row.depth, 8)) * 16)
        .tag(node.id)
        .contentShape(.rect)
        .contextMenu { LayerActionItems(model: model, id: node.id) }
        .spokenLayer(node, level: row.depth + 1, isOpen: open, inside: model.parents[node.id].map(model.layerName), changed: changed)
        .accessibilityActions {
            if row.isGroup { Button(open ? "Collapse" : "Expand", action: toggle) }
            LayerSpokenActions(model: model, id: node.id)
        }
    }
}
