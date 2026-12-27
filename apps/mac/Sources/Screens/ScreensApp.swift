import AppKit
import SwiftUI
import UniformTypeIdentifiers

@main
struct ScreensApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) var appDelegate
    @StateObject private var model = DocumentModel()
    // Not observed here: only the zoom control follows the canvas.
    @State private var canvas = CanvasRef()
    @AppStorage("showInspector") private var showInspector = true

    init() {
        // `Screens path/to/project`: we read the path ourselves. Left alone, AppKit
        // treats it as a document to open and SwiftUI then skips the first window.
        UserDefaults.standard.register(defaults: ["NSTreatUnknownArgumentsAsOpen": "NO"])
    }

    var body: some Scene {
        WindowGroup("Screens") {
            ContentView(model: model, canvas: canvas)
                .frame(minWidth: 1000, minHeight: 600)
                .onAppear {
                    openInitialProject()
                    UITests.startIfAsked(model)
                }
        }
        .commands {
            CommandGroup(replacing: .newItem) {
                Button("New Screen…") { model.creatingScreen = true }
                    .keyboardShortcut("n")
                    .disabled(model.core == nil)
                Button("Explore a Copy") { model.screenID.map(model.exploreCopy) }
                    .keyboardShortcut("n", modifiers: [.command, .option])
                    .disabled(model.reply == nil)
                Button("Promote to Production…") { model.screenID.map(model.startPromoting) }
                    .disabled(model.currentScreen?.isExploration != true)
                Button("New Section…") { model.sectionSheet = .new(screen: model.screenOutsideSections) }
                    .keyboardShortcut("n", modifiers: [.command, .control])
                    .disabled(model.core == nil)
                Button("Add Platform…") { model.addingPlatform = AddPlatform(model) }
                    .disabled(model.core == nil)
                Button("Attach Design System…") { model.chooseLibrary() }
                    .disabled(model.core == nil)
                Button("Import Screens from App…") { model.importingScreens = true }
                    .disabled(model.core == nil)
                Button("Connect an Agent…") { model.connectingAgent = true }
                    .disabled(model.core == nil)
                Divider()
                Button("New Project…") { model.newProject = NewProject() }
                    .keyboardShortcut("n", modifiers: [.command, .shift])
                    .disabled(model.newProject != nil)
                Button("Open Project…") { model.openPanel() }.keyboardShortcut("o")
            }
            CommandGroup(replacing: .undoRedo) {
                Button("Undo") { history(redo: false) { model.undo() } }.keyboardShortcut("z")
                Button("Redo") { history(redo: true) { model.redo() } }.keyboardShortcut("z", modifiers: [.command, .shift])
            }
            CommandGroup(after: .saveItem) {
                Button("Export Screen as PNG…") { exportPanel() }
                    .keyboardShortcut("e", modifiers: [.command, .shift])
                    .disabled(model.screenID == nil)
                Button("Export Screen as SVG…") { model.exportSVGPanel() }
                    .disabled(model.screenID == nil)
                Button("Export Layer as SVG…") { model.exportSVGPanel(model.selection) }
                    .disabled(model.selection == nil)
                Divider()
                Button("Import SVG…") { model.importSVGPanel() }
                    .keyboardShortcut("i", modifiers: [.command, .shift])
                    .disabled(model.reply == nil)
            }
            CommandGroup(after: .toolbar) {
                Button(showInspector ? "Hide Inspector" : "Show Inspector") { showInspector.toggle() }
                    .keyboardShortcut("i", modifiers: [.command, .option])
                Button("Show Checks") {
                    showInspector = true
                    model.inspectorTab = .checks
                }
                .keyboardShortcut("c", modifiers: [.command, .option])
                .disabled(model.reply == nil)
                Button("Show Comments") { model.showingComments = true }
                    .keyboardShortcut("c", modifiers: [.command, .shift])
                    .disabled(model.reply == nil)
                Button("Pull Requests…") { model.openPulls() }
                    .disabled(model.git?.repo != true)
                Button("Show Changes") { model.showingGit = true }
                    .keyboardShortcut("g", modifiers: [.command, .option])
                    .disabled(model.core == nil)
                Button("Show Outside Changes") { model.outside.review() }
                    .keyboardShortcut("o", modifiers: [.command, .option])
                    .disabled(model.core == nil)
                Divider()
                Button("Zoom In") { canvas.view?.zoom(by: 1.25) }.keyboardShortcut("=")
                Button("Zoom Out") { canvas.view?.zoom(by: 0.8) }.keyboardShortcut("-")
                Button("Actual Size") { canvas.view?.setZoom(1) }.keyboardShortcut("1")
                Button("Zoom to Fit") { canvas.view?.fit() }.keyboardShortcut("0")
                Divider()
                Toggle("Show All Screens", isOn: $model.showAllScreens)
                    // Not ⇧⌘A: Terminal has a service on it in every app, which wins.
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
                Divider()
                StateCommands(model: model)
                Divider()
                LanguagePicker(model: model).disabled(model.project == nil)
                Toggle("Show Text Boxes", isOn: Binding(get: { model.showTextBoxes }, set: { model.setTextBoxes($0) }))
                    .keyboardShortcut("t", modifiers: [.command, .shift])
                    .disabled(model.reply == nil)
                MotionCommand(canvas: canvas)
            }
            CommandMenu("Screen") { ScreenMenu(model: model) }
            CommandMenu("Layer") {
                Button("Select Tool") { model.tool = .select }
                Button("Frame Tool") { model.tool = .frame }
                Button("Text Tool") { model.tool = .text }
                Button("Pen Tool") { model.tool = .pen }
                Button("Pencil Tool") { model.tool = .pencil }
                Menu("Component Tool") {
                    ForEach(model.project?.components ?? []) { c in
                        Button(c.name) { model.tool = .component(c.id) }
                    }
                }
                Button("Place Layer") { model.place() }
                    .keyboardShortcut(.return)
                    .disabled(model.tool == .select)
                Divider()
                Button(model.deleteTitle) { model.deleteSelection() }
                    .disabled(model.selection == nil)
                // Cut, Copy and Paste are in the Edit menu.
                LayerActionItems(model: model, id: model.selection, includeEditMenu: false)
                Divider()
                SpacingMenu(model: model)
                PointsMenu(model: model)
                Divider()
                Button("Select Next in Reading Order") { model.selectNext() }
                Button("Select Previous in Reading Order") { model.selectNext(backwards: true) }
                Button("Deselect") { model.selection = nil }
            }
        }
        Settings {
            SettingsView()
        }
    }

    /// While a text field is being edited, undo belongs to its text.
    private func history(redo: Bool, _ document: () -> Void) {
        if let text = NSApp.keyWindow?.firstResponder as? NSTextView, let manager = text.undoManager,
           redo ? manager.canRedo : manager.canUndo {
            if redo { manager.redo() } else { manager.undo() }
        } else {
            document()
        }
    }

    private func openInitialProject() {
        guard model.core == nil else { return }
        let args = CommandLine.arguments.dropFirst().filter { !$0.hasPrefix("-") }
        if let path = args.first {
            model.open(URL(fileURLWithPath: path).standardizedFileURL)
        } else if AppSettings.reopenLastProject,
                  let last = UserDefaults.standard.string(forKey: "lastProject"),
                  FileManager.default.fileExists(atPath: last + "/screens.json") {
            model.open(URL(fileURLWithPath: last))
        } else {
            model.welcome()
        }
    }

    private func exportPanel() {
        let panel = NSSavePanel()
        panel.allowedContentTypes = [.png]
        // The picture shows the language and modes in view, so its name says so.
        let language = model.viewLocale.map { ".\($0)" } ?? ""
        let modes = model.viewModes.sorted { $0.key < $1.key }.map { ".\($0.value)" }.joined()
        let suffix = (model.stateIsDesigned ? "-\(model.state ?? "")" : "") + (model.breakpoint.map { "@\($0)" } ?? "") + language + modes
        panel.nameFieldStringValue = "\(model.screenID ?? "screen")\(suffix).png"
        if panel.runModal() == .OK, let url = panel.url { model.exportPNG(to: url) }
    }
}

final class AppDelegate: NSObject, NSApplicationDelegate {
    func applicationDidFinishLaunching(_ notification: Notification) {
        // Run as a regular app with a Dock icon, even when launched from Terminal.
        NSApp.setActivationPolicy(.regular)
        AppSettings.applyAppearance()
        NSApp.activate(ignoringOtherApps: true)
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
}
