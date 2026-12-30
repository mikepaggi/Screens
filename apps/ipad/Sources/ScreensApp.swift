import SwiftUI

/// Screens for iPad, for looking at a project's designs. It changes nothing in
/// the project. What it shows and says comes from the code it shares with the
/// Mac app, in `apps/mac/Sources/Screens/Shared`.
@main
struct ScreensApp: App {
    @StateObject private var model = DocumentModel()
    @StateObject private var folder = ProjectFolder()
    @StateObject private var canvas = CanvasRef()

    var body: some Scene {
        WindowGroup {
            ContentView(model: model, outside: model.outside, folder: folder, canvas: canvas)
        }
        .commands {
            CommandGroup(replacing: .newItem) {
                Button("Open Project…") { folder.picking = true }.keyboardShortcut("o")
            }
            // The same keys as in the Mac app.
            CommandGroup(after: .toolbar) {
                Button("Zoom In") { canvas.view?.zoom(by: 1.25) }.keyboardShortcut("=")
                Button("Zoom Out") { canvas.view?.zoom(by: 0.8) }.keyboardShortcut("-")
                Button("Actual Size") { canvas.view?.setZoom(1) }.keyboardShortcut("1")
                Button("Zoom to Fit") { canvas.view?.fit() }.keyboardShortcut("0")
                Divider()
                Button(model.showAllScreens ? "Show One Screen" : "Show All Screens") { model.showAllScreens.toggle() }
                    .keyboardShortcut("a", modifiers: [.command, .control])
                    .disabled(model.reply == nil)
            }
        }
    }
}
