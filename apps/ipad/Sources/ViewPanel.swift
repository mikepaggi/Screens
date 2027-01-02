import SwiftUI

/// Opens the choices of how the design is shown, and says what they are.
struct ViewButton: View {
    @ObservedObject var model: DocumentModel
    @State private var open = false
    /// The sheet to show once the panel is closed, as only one of them can be open.
    @State private var next: StateSheet?

    var body: some View {
        Button { open.toggle() } label: {
            // The toolbar drops the value of a button with only a title and image.
            HStack { Image(systemName: "slider.horizontal.3") }
        }
        .accessibilityLabel("View")
        .accessibilityValue(model.viewSummary ?? "As designed")
        .popover(isPresented: $open) {
            ViewPanel(model: model) { sheet in
                next = sheet
                open = false
            }
            .onDisappear {
                model.stateSheet = next
                next = nil
            }
        }
        .disabled(model.reply == nil)
    }
}

/// Which breakpoint, state, modes and language the canvas shows. It stays open,
/// so that several can be combined. Choosing isn't saved in the project. Its Edit
/// menus change which breakpoints and states the screen has.
struct ViewPanel: View {
    @ObservedObject var model: DocumentModel
    /// Closes the panel for a sheet about a state.
    let ask: (StateSheet) -> Void
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        Form {
            // All Screens shows each screen's base design, and the library no screen.
            if !model.showAllScreens, !model.showsLibraryItem {
                Section {
                    Picker(selection: $model.canvasBreakpoint) {
                        BreakpointOptions(model: model)
                    } label: {
                        Text("Breakpoint")
                    } currentValueLabel: {
                        value(model.showAll ? "All breakpoints" : model.breakpoint.map(model.breakpointChoiceTitle) ?? "Base design",
                              short: model.showAll ? "All" : model.breakpoint ?? "Base")
                    }
                    Menu { BreakpointEditItems(model: model) } label: { wholeRow("Edit Breakpoints") }
                    Picker(selection: Binding(get: { model.state }, set: { model.showState($0) })) {
                        StateOptions(model: model)
                    } label: {
                        Text("State")
                    } currentValueLabel: {
                        value(model.state.map(model.stateChoiceTitle) ?? "Normal design", short: model.state.map(stateTitle) ?? "Normal")
                    }
                    Menu { StateEditItems(model: model, ask: ask) } label: { wholeRow("Edit States") }
                } header: {
                    Text("This Screen")
                } footer: {
                    if let about = aboutState { Text(about) }
                }
            }
            Section {
                ForEach(model.collections) { c in
                    ViewModePicker(model: model, collection: c, value: textSize.isAccessibilitySize
                        ? modeTitle(model.viewModes[c.name] ?? c.default) : model.modeChoiceTitle(model.viewChoices[c.name], c))
                }
                LanguagePicker(model: model)
                TextBoxesToggle(model: model)
                    .accessibilityHint("Outlines every text’s box, and marks text that doesn’t fit")
            } header: {
                Text("Every Screen")
            } footer: {
                Text("These change only what you see. Nothing is saved in the project.")
            }
        }
        .contentMargins(.top, 20, for: .scrollContent)
        .frame(idealWidth: textSize.isAccessibilitySize ? 560 : 400, idealHeight: textSize.isAccessibilitySize ? 700 : model.showAllScreens || model.showsLibraryItem ? 400 : 660)
        // Glass would leave the small text hard to read over a dark design.
        .scrollContentBackground(.hidden)
        .presentationBackground(Color(.systemGroupedBackground))
    }

    /// A menu in a form opens only from its label, which would be the words alone.
    private func wholeRow(_ title: String) -> some View {
        Text(title).frame(maxWidth: .infinity, alignment: .leading).contentShape(.rect)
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
        let layout = showsLibraryItem ? [] : [showAll ? "All breakpoints" : breakpoint, state.map(stateTitle)].compactMap { $0 }
        let parts = layout + modes + [viewLocale.map(languageName)].compactMap { $0 }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }
}
