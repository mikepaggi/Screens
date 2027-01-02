import SwiftUI

/// Screens for iPad, for reviewing a project's designs, commenting on them,
/// organizing its screens, and changing what the inspector and the menus of layers can. What it shows and says
/// comes from the code it shares with the Mac app, in `apps/mac/Sources/Screens/Shared`.
@main
struct ScreensApp: App {
    @StateObject private var model: DocumentModel
    @StateObject private var comments: CommentPanel
    @StateObject private var folder = ProjectFolder()
    @StateObject private var canvas = CanvasRef()
    @StateObject private var exporter = Exporter()
    @State private var showInspector = false

    init() {
        let model = DocumentModel()
        _model = StateObject(wrappedValue: model)
        _comments = StateObject(wrappedValue: CommentPanel(model))
    }

    var body: some Scene {
        WindowGroup {
            ContentView(model: model, outside: model.outside, folder: folder, canvas: canvas, comments: comments, exporter: exporter, showInspector: $showInspector)
        }
        .commands {
            CommandGroup(replacing: .newItem) {
                AddItems(model: model, hasKeys: true)
                Divider()
                Button("Open Project…") { folder.picking = true }.keyboardShortcut("o")
            }
            // The same keys as in the Mac app.
            CommandGroup(replacing: .undoRedo) { UndoCommands(model: model) }
            CommandGroup(after: .saveItem) { ExportItems(model: model, exporter: exporter) }
            CommandMenu("Screen") { ScreenMenu(model: model).disabled(model.reply == nil) }
            CommandMenu("Layer") { LayerCommands(model: model) }
            CommandGroup(after: .toolbar) {
                ZoomCommands(canvas: canvas)
                Divider()
                BreakpointCommands(model: model)
                StateCommands(model: model)
                TextBoxesCommand(model: model)
                MotionCommand(canvas: canvas)
                Divider()
                InspectorCommands(model: model, showInspector: $showInspector)
                OutsideCommand(model: model)
                Divider()
                Button("Add Comment") { comments.write(on: model.selection) }
                    .keyboardShortcut("k", modifiers: [.command, .shift])
                    .disabled(model.reply == nil || model.showAllScreens)
                Button(model.showingComments ? "Hide Comments" : "Show Comments") { model.showingComments.toggle() }
                    .keyboardShortcut("c", modifiers: [.command, .shift])
                    .disabled(model.reply == nil)
            }
        }
    }
}
