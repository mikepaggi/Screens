import AppKit
import SwiftUI
import UniformTypeIdentifiers

// Vector paths: drawing them with the pen and pencil, editing their points,
// combining shapes, and SVG files in and out. The core does the geometry
// (`edit_path`, `add_path`, `combine`); this keeps which path and points are
// being worked on. `PathCanvas.swift` has the canvas's half.

// MARK: A path as the core reports it, in screen points

/// Layer > Points. Everything point editing does, from the menu bar.
struct PointsMenu: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        let selected = !model.pathSelection.isEmpty
        Menu("Points") {
            Button("Select Next Point") { model.selectNextPoint() }
            Button("Select Previous Point") { model.selectNextPoint(backwards: true) }
            Divider()
            Button("Add Point After") { model.insertPointAfterSelection() }
            Button("Delete Points") { model.deletePoints() }.disabled(!selected)
            Button("Make Smooth") { model.setPoints(smooth: true) }.disabled(!selected)
            Button("Make Corner") { model.setPoints(smooth: false) }.disabled(!selected)
            Divider()
            Button(model.editedPathIsClosed ? "Open Path" : "Close Path") { model.toggleClosed() }
            Button("Done Editing Points") { model.stopEditingPath() }
        }
        .disabled(model.editingPath == nil)
    }
}
