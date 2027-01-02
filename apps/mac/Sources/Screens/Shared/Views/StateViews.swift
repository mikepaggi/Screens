import SwiftUI

// A screen's states: choosing one, naming, describing and removing them.

/// The states to choose from, and what can be done with the one shown. In View >
/// State, and on the Mac in the menu beside the breakpoints.
struct StateItems: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        Picker("State", selection: Binding(get: { model.state }, set: { model.showState($0) })) {
            StateOptions(model: model)
        }
        .pickerStyle(.inline)
        .labelsHidden()
        Divider()
        StateEditItems(model: model) { model.stateSheet = $0 }
    }
}

/// Makes a state, and changes or removes the one shown.
struct StateEditItems: View {
    @ObservedObject var model: DocumentModel
    /// Shows the sheet for it.
    let ask: (StateSheet) -> Void

    var body: some View {
        Button("New State…") { ask(.new) }
        if let state = model.state, let progress = model.progress(of: state) {
            let title = stateTitle(state)
            if progress != .notMentioned { Button("Rename \(title)…") { ask(.rename(state)) } }
            if progress == .described || progress == .notMentioned {
                Button("Mark \(title) as Not Needed…") { ask(.notNeeded(state)) }
            }
            if progress != .notMentioned {
                Button("Remove \(title) and Its Changes", role: .destructive) { model.removeState(state) }
            }
        }
    }
}

/// View > State, and its shortcuts.
struct StateCommands: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        Menu("State") { StateItems(model: model) }.disabled(model.reply == nil)
        StateStepCommands(model: model)
    }
}

/// Names a new state, renames one, or says why one isn't needed.
struct StateSheetView: View {
    @ObservedObject var model: DocumentModel
    let sheet: StateSheet
    @State private var name = ""
    @State private var text = ""
    @State private var failure: String?
    @FocusState private var focused: Bool
    @Environment(\.dismiss) private var dismiss

    private var slug: String {
        name.lowercased().map { $0.isLetter || $0.isNumber ? String($0) : "-" }.joined()
            .split(separator: "-").joined(separator: "-")
    }

    private var taken: Bool {
        switch sheet {
        case .new: model.screenStates[slug] != nil || slug == "default"
        case .rename(let old): slug != old && (model.screenStates[slug] != nil || slug == "default")
        case .notNeeded: false
        case .component: model.selectedComponent?.states?.contains(slug) == true || slug == "default"
        }
    }

    private var ready: Bool {
        let said = !text.trimmingCharacters(in: .whitespaces).isEmpty
        return switch sheet {
        case .new, .component: !slug.isEmpty && !taken && said
        case .rename(let old): !slug.isEmpty && !taken && slug != old
        case .notNeeded: said
        }
    }

    private var title: String {
        switch sheet {
        case .new: "New State"
        case .rename(let old): "Rename \(stateTitle(old))"
        case .notNeeded(let name): "\(stateTitle(name)) Isn’t Needed"
        case .component: "New State of \(model.selectedComponent?.name ?? "the Component")"
        }
    }

    private var about: String {
        switch sheet {
        case .new: "The state starts out like the normal design. What you change while it is shown belongs to it alone."
        case .rename: "What opens this state from the screen’s controls follows the new name."
        case .notNeeded: "The people and agents who build the screen read this instead of wondering whether the state was forgotten."
        case .component: "The state starts out like the normal look. What you change in it shows wherever an instance is in that state."
        }
    }

    var body: some View {
        FormSheet(title: title, action: [.new, .component].contains(sheet) ? "Create" : "Save", isReady: ready, width: 400, save: finish) {
            Section {
                switch sheet {
                case .new:
                    NamedField("Name") { TextField("Name", text: $name, prompt: Text("Save failed")).focused($focused) }
                    NamedField("When") { TextField("When", text: $text, prompt: Text("Saving didn’t work")) }
                case .component:
                    NamedField("Name") { TextField("Name", text: $name, prompt: Text("Dragging")).focused($focused) }
                    NamedField("When") { TextField("When", text: $text, prompt: Text("Someone is moving it")) }
                case .rename:
                    NamedField("Name") { TextField("Name", text: $name).focused($focused) }
                case .notNeeded:
                    NamedField("Why") { TextField("Why", text: $text, prompt: Text("There is always something to show")).focused($focused) }
                }
                if taken { SheetProblem("There is already a state with this name.") }
                if let failure { SheetProblem(failure) }
            } header: {
                SheetHeading(title)
            } footer: {
                Text(about)
                    #if os(macOS)
                    // iPadOS makes it lighter by itself, and this would do it twice.
                    .foregroundStyle(.secondary)
                    #endif
            }
        }
        .onAppear {
            if case .rename(let old) = sheet { name = stateTitle(old) }
            focused = true
        }
    }

    private func finish() {
        failure = model.finish(sheet, name: slug, text: text.trimmingCharacters(in: .whitespaces))
        if let failure { model.announce(failure) } else { dismiss() }
    }
}

// MARK: - The inspector

/// The state shown: when it happens, what someone using a screen reader learns
/// then, and what it changes on the selection.
struct StateSection: View {
    @ObservedObject var model: DocumentModel
    let state: String

    private var says: JSONValue? { model.screenStates[state] }
    private var progress: StateProgress { model.progress(of: state) ?? .notMentioned }

    var body: some View {
        Section("\(stateTitle(state)) state") {
            if progress == .notNeeded {
                let screen = model.screenID
                NamedField("Not needed") {
                    CommitField(title: "Not needed", value: says?["notNeeded"]?.string ?? "", wraps: true) { [model, state] in
                        $0.isEmpty ? false : model.describeState(state, ["notNeeded": $0], in: screen)
                    }
                }
                .id([screen, state])
                Button("Design It After All") { model.removeState(state) }
                    .sizedButtons()
                    .help("Take away the reason, so that the state can be designed")
            } else {
                EditPlaceNote(model: model)
                field("When", "when", prompt: "What causes it")
                // With no design and no description there is nothing to announce.
                if progress != .notMentioned {
                    field("Announce", "announce", prompt: "Read by VoiceOver as it appears")
                    focus
                }
                changes
            }
        }
    }

    private func field(_ title: String, _ key: String, prompt: String) -> some View {
        // On iPad, what was typed can be saved after another screen is open.
        let screen = model.screenID
        return NamedField(title) {
            CommitField(title: title, value: says?[key]?.string ?? "", prompt: prompt, wraps: true) { [model, state] in
                model.describeState(state, [key: $0.isEmpty ? NSNull() : $0 as Any], in: screen)
            }
        }
        .id([screen, state, key])
    }

    private var focus: some View {
        let current = says?["focus"]?.string ?? ""
        let entries = model.reply?.readingOrder ?? []
        let name = { (id: String) in
            entries.first { $0.node == id }.map { $0.name.isEmpty ? id : $0.name } ?? id
        }
        return SizedPicker("Focus moves to", selection: Binding(
            get: { current },
            set: { model.describeState(state, ["focus": $0.isEmpty ? NSNull() : $0 as Any]) }),
            value: current.isEmpty ? "Nowhere" : name(current)) {
            Text("Nowhere").tag("")
            Divider()
            if !current.isEmpty, !entries.contains(where: { $0.node == current }) { Text(current).tag(current) }
            ForEach(entries) { Text(name($0.node)).tag($0.node) }
        }
        .help("Where the keyboard and VoiceOver go when the state appears")
    }

    @ViewBuilder private var changes: some View {
        ResetLayer(model: model)
        ForEach(model.hiddenHere, id: \.self) { id in
            LabeledContent {
                Button("Show") { model.set("visible", nil, on: id) }
                    .sizedButtons()
                    .accessibilityLabel("Show \(id)")
            } label: {
                Label(id, systemImage: "eye.slash")
            }
            .help("Hidden in this state")
        }
    }
}
