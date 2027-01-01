import SwiftUI

// What the canvas can show. None of it is saved in the project.

/// The open screen's states, for a picker of one.
struct StateOptions: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        Text("Normal design").tag(String?.none)
        ForEach(model.stateNames, id: \.self) { Text(model.stateChoiceTitle($0)).tag(String?.some($0)) }
    }
}

/// The open screen's base design, its breakpoints, and all of them, for a picker of one.
struct BreakpointOptions: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        Text("Base design").tag(DocumentModel.CanvasBreakpoint.one(nil))
        ForEach(model.screenBreakpoints, id: \.name) { bp in
            Text(model.breakpointChoiceTitle(bp.name)).tag(DocumentModel.CanvasBreakpoint.one(bp.name))
        }
        if !model.screenBreakpoints.isEmpty {
            Text("All breakpoints").tag(DocumentModel.CanvasBreakpoint.all)
        }
    }
}

/// The mode of a token collection that every screen is shown in.
struct ViewModePicker: View {
    @ObservedObject var model: DocumentModel
    let collection: TokenCollection
    /// What is chosen, as the menu says it while it is closed.
    let value: String

    var body: some View {
        let c = collection
        SizedPicker(c.title, selection: Binding(
            get: { model.viewChoices[c.name] ?? "" },
            set: { model.setViewMode($0.isEmpty ? nil : $0, of: c.name) }), value: value) {
            if model.followsSystem(c) { Text(model.modeChoiceTitle(systemModeChoice, c)).tag(systemModeChoice) }
            Text(model.modeChoiceTitle(nil, c)).tag("")
            Divider()
            ForEach(c.modes, id: \.self) { Text(modeTitle($0)).tag($0) }
        }
    }
}

/// Outlines every text's box on the canvas.
struct TextBoxesToggle: View {
    @ObservedObject var model: DocumentModel
    var title = "Text boxes"

    var body: some View {
        Toggle(title, isOn: Binding(get: { model.showTextBoxes }, set: { model.setTextBoxes($0) }))
    }
}
