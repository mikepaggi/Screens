import SwiftUI

/// Opens the choices of how the design is shown, and says what they are.
struct ViewButton: View {
    @ObservedObject var model: DocumentModel
    @State private var open = false

    var body: some View {
        Button { open.toggle() } label: {
            // The toolbar drops the value of a button with only a title and image.
            HStack { Image(systemName: "slider.horizontal.3") }
        }
        .accessibilityLabel("View")
        .accessibilityValue(model.viewSummary ?? "As designed")
        .popover(isPresented: $open) { ViewPanel(model: model) }
        .disabled(model.reply == nil)
    }
}

/// Which breakpoint, state, modes and language the canvas shows. It stays open,
/// so that several can be combined. None of it is saved in the project.
struct ViewPanel: View {
    @ObservedObject var model: DocumentModel
    @Environment(\.dynamicTypeSize) private var textSize

    private var source: String { "\(model.sourceLanguage) (Source)" }

    var body: some View {
        Form {
            // All Screens shows each screen's base design.
            if !model.showAllScreens {
                Section {
                    Picker(selection: $model.canvasBreakpoint) {
                        Text("Base design").tag(DocumentModel.CanvasBreakpoint.one(nil))
                        ForEach(model.screenBreakpoints, id: \.name) { bp in
                            Text(model.breakpointChoiceTitle(bp.name)).tag(DocumentModel.CanvasBreakpoint.one(bp.name))
                        }
                        if !model.screenBreakpoints.isEmpty {
                            Text("All breakpoints").tag(DocumentModel.CanvasBreakpoint.all)
                        }
                    } label: {
                        Text("Breakpoint")
                    } currentValueLabel: {
                        value(model.showAll ? "All breakpoints" : model.breakpoint.map(model.breakpointChoiceTitle) ?? "Base design",
                              short: model.showAll ? "All" : model.breakpoint ?? "Base")
                    }
                    Picker(selection: Binding(get: { model.state }, set: { model.showState($0) })) {
                        Text("Normal design").tag(String?.none)
                        ForEach(model.stateNames, id: \.self) { Text(model.stateChoiceTitle($0)).tag(String?.some($0)) }
                    } label: {
                        Text("State")
                    } currentValueLabel: {
                        value(model.state.map(model.stateChoiceTitle) ?? "Normal design", short: model.state.map(stateTitle) ?? "Normal")
                    }
                } header: {
                    Text("This Screen")
                } footer: {
                    if let about = aboutState { Text(about) }
                }
            }
            Section {
                ForEach(model.collections) { c in
                    Picker(selection: Binding(
                        get: { model.viewChoices[c.name] ?? "" },
                        set: { model.setViewMode($0.isEmpty ? nil : $0, of: c.name) })) {
                        if model.followsSystem(c) { Text(model.modeChoiceTitle(systemModeChoice, c)).tag(systemModeChoice) }
                        Text(model.modeChoiceTitle(nil, c)).tag("")
                        Divider()
                        ForEach(c.modes, id: \.self) { Text(modeTitle($0)).tag($0) }
                    } label: {
                        Text(c.title)
                    } currentValueLabel: {
                        value(model.modeChoiceTitle(model.viewChoices[c.name], c), short: modeTitle(model.viewModes[c.name] ?? c.default))
                    }
                }
                Picker("Language", selection: Binding(
                    get: { model.viewLocale ?? "" },
                    set: { model.setViewLocale($0.isEmpty ? nil : $0) })) {
                    Text(source).tag("")
                    Divider()
                    ForEach(model.locales.filter { !$0.source }) { Text(languageName($0.locale)).tag($0.locale) }
                    Divider()
                    Text(languageName(testLocale)).tag(testLocale)
                    Text(languageName(rightToLeftTestLocale)).tag(rightToLeftTestLocale)
                }
                Toggle("Text boxes", isOn: Binding(get: { model.showTextBoxes }, set: { model.setTextBoxes($0) }))
                    .accessibilityHint("Outlines every text’s box, and marks text that doesn’t fit")
            } header: {
                Text("Every Screen")
            } footer: {
                Text("These change only what you see. Nothing is saved in the project.")
            }
        }
        .contentMargins(.top, 20, for: .scrollContent)
        .frame(idealWidth: textSize.isAccessibilitySize ? 560 : 400, idealHeight: textSize.isAccessibilitySize ? 700 : model.showAllScreens ? 400 : 570)
        // Glass would leave the small text hard to read over a dark design.
        .scrollContentBackground(.hidden)
        .presentationBackground(Color(.systemGroupedBackground))
    }

    /// Pickers cut off a value that is too long for one line, so the largest
    /// text sizes get a shorter one.
    private func value(_ full: String, short: String) -> Text { Text(textSize.isAccessibilitySize ? short : full) }

    /// When the state shown applies, or why there is nothing to see of it.
    private var aboutState: String? {
        guard let name = model.state else { return nil }
        let info = model.screenStates[name]
        if let why = info?["notNeeded"]?.string { return "Not needed: \(why)" }
        let when = info?["when"]?.string
        return model.stateIsDesigned ? when : [when, "It isn’t designed yet, so this is the normal design."].compactMap { $0 }.joined(separator: "\n")
    }
}

extension DocumentModel {
    /// "md · Error · Dark · German", or nil for the design as it is.
    var viewSummary: String? {
        let modes = viewModes.sorted { $0.key < $1.key }.map { modeTitle($0.value) }
        let parts = [showAll ? "All breakpoints" : breakpoint, state.map(stateTitle)].compactMap { $0 } + modes + [viewLocale.map(languageName)].compactMap { $0 }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }
}
