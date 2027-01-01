import SwiftUI

/// Screens for iPad, for reviewing a project's designs, commenting on them and
/// changing what the inspector and the menus of layers can. What it shows and says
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
                Button("Open Project…") { folder.picking = true }.keyboardShortcut("o")
            }
            // The same keys as in the Mac app.
            CommandGroup(replacing: .undoRedo) { UndoCommands(model: model) }
            CommandGroup(after: .saveItem) { ExportItems(model: model, exporter: exporter) }
            CommandMenu("Layer") { LayerCommands(model: model) }
            CommandGroup(after: .toolbar) {
                Button("Zoom In") { canvas.view?.zoom(by: 1.25) }.keyboardShortcut("=")
                Button("Zoom Out") { canvas.view?.zoom(by: 0.8) }.keyboardShortcut("-")
                Button("Actual Size") { canvas.view?.setZoom(1) }.keyboardShortcut("1")
                Button("Zoom to Fit") { canvas.view?.fit() }.keyboardShortcut("0")
                Divider()
                Button(model.showAllScreens ? "Show One Screen" : "Show All Screens") { model.showAllScreens.toggle() }
                    .keyboardShortcut("a", modifiers: [.command, .control])
                    .disabled(model.reply == nil)
                Toggle("Show All Breakpoints", isOn: $model.showAll)
                    .keyboardShortcut("b", modifiers: [.command, .option])
                    .disabled(model.screenBreakpoints.isEmpty)
                Button("Narrower Breakpoint") { model.stepBreakpoint(wider: false) }
                    .keyboardShortcut("[", modifiers: [.command, .control])
                    .disabled(model.breakpoint == nil)
                Button("Wider Breakpoint") { model.stepBreakpoint(wider: true) }
                    .keyboardShortcut("]", modifiers: [.command, .control])
                    .disabled(model.breakpoint == model.screenBreakpoints.last?.name)
                Button("Next State") { model.stepState(forward: true) }
                    .keyboardShortcut("]", modifiers: [.command, .control, .shift])
                    .disabled(model.reply == nil)
                Button("Previous State") { model.stepState(forward: false) }
                    .keyboardShortcut("[", modifiers: [.command, .control, .shift])
                    .disabled(model.reply == nil)
                Toggle("Show Text Boxes", isOn: Binding(get: { model.showTextBoxes }, set: { model.setTextBoxes($0) }))
                    .keyboardShortcut("t", modifiers: [.command, .shift])
                    .disabled(model.reply == nil)
                MotionCommand(canvas: canvas)
                Divider()
                InspectorItems(model: model, showInspector: $showInspector)
                Button("Show Outside Changes") { model.outside.review() }
                    .keyboardShortcut("o", modifiers: [.command, .option])
                    .disabled(model.core == nil)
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
