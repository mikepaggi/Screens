import SwiftUI

// What the View menus of both apps have in common, with the same words and keys.
// Each app puts them in its own order, among the commands only it has.

/// Shows and hides the inspector, and opens what the checks found.
struct InspectorCommands: View {
    @ObservedObject var model: DocumentModel
    @Binding var showInspector: Bool

    var body: some View {
        Button(showInspector ? "Hide Inspector" : "Show Inspector") { showInspector.toggle() }
            .keyboardShortcut("i", modifiers: [.command, .option])
            #if !os(macOS)
            .disabled(model.reply == nil)
            #endif
        Button("Show Checks") {
            showInspector = true
            model.inspectorTab = .checks
        }
        .keyboardShortcut("c", modifiers: [.command, .option])
        .disabled(model.reply == nil)
    }
}

/// Outlines what was changed outside the app again.
struct OutsideCommand: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        Button("Show Outside Changes") { model.outside.review() }
            .keyboardShortcut("o", modifiers: [.command, .option])
            .disabled(model.core == nil)
    }
}

struct ZoomCommands<Holder: CanvasHolder>: View {
    let canvas: Holder

    var body: some View {
        Button("Zoom In") { canvas.view?.zoom(by: 1.25, around: nil) }.keyboardShortcut("=")
        Button("Zoom Out") { canvas.view?.zoom(by: 0.8, around: nil) }.keyboardShortcut("-")
        Button("Actual Size") { canvas.view?.setZoom(1) }.keyboardShortcut("1")
        Button("Zoom to Fit") { canvas.view?.fit() }.keyboardShortcut("0")
    }
}

/// All Screens, and the breakpoints of the open one.
struct BreakpointCommands: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        allScreens
            // Not ⇧⌘A: on a Mac, Terminal has a service on it in every app, which wins.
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
    }

    @ViewBuilder private var allScreens: some View {
        #if os(macOS)
        Toggle("Show All Screens", isOn: $model.showAllScreens)
        #else
        Button(model.showAllScreens ? "Show One Screen" : "Show All Screens") { model.showAllScreens.toggle() }
        #endif
    }
}

struct StateStepCommands: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        Button("Next State") { model.stepState(forward: true) }
            .keyboardShortcut("]", modifiers: [.command, .control, .shift])
            .disabled(model.reply == nil)
        Button("Previous State") { model.stepState(forward: false) }
            .keyboardShortcut("[", modifiers: [.command, .control, .shift])
            .disabled(model.reply == nil)
    }
}

struct TextBoxesCommand: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        TextBoxesToggle(model: model, title: "Show Text Boxes")
            .keyboardShortcut("t", modifiers: [.command, .shift])
            .disabled(model.reply == nil)
    }
}
