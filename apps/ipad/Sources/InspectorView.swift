import SwiftUI

/// Shows and hides the inspector. A mark says that a check found something.
struct InspectorButton: View {
    @ObservedObject var model: DocumentModel
    @Binding var open: Bool

    var body: some View {
        Button { open.toggle() } label: {
            HStack(spacing: 4) {
                Image(systemName: "info.circle")
                if model.errors + model.warnings > 0 { Image(systemName: "exclamationmark.triangle.fill").imageScale(.small) }
            }
        }
        .accessibilityLabel("Inspector")
        .accessibilityValue(model.checksSummary)
        .disabled(model.reply == nil)
    }
}

/// The inspector in menus, with the Mac app's words and keys.
struct InspectorItems: View {
    @ObservedObject var model: DocumentModel
    @Binding var showInspector: Bool

    var body: some View {
        Button(showInspector ? "Hide Inspector" : "Show Inspector") { showInspector.toggle() }
            .keyboardShortcut("i", modifiers: [.command, .option])
            .disabled(model.reply == nil)
        Button("Show Checks") {
            showInspector = true
            model.inspectorTab = .checks
        }
        .keyboardShortcut("c", modifiers: [.command, .option])
        .disabled(model.reply == nil)
    }
}

/// Chooses what a panel shows. In the largest text sizes it is a menu, as
/// segments keep their text small.
struct PanelTabs<Tab: Hashable>: View {
    let name: String
    let tabs: [Tab]
    @Binding var selection: Tab
    let title: (Tab) -> String
    @Environment(\.dynamicTypeSize) private var textSize

    init(_ name: String, _ tabs: [Tab], selection: Binding<Tab>, title: @escaping (Tab) -> String) {
        self.name = name
        self.tabs = tabs
        _selection = selection
        self.title = title
    }

    var body: some View {
        let picker = Picker(name, selection: $selection) { ForEach(tabs, id: \.self) { Text(title($0)) } }
        if textSize.isAccessibilitySize {
            picker.pickerStyle(.menu).frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
        } else {
            picker.pickerStyle(.segmented)
        }
    }
}

/// The selection's properties and accessibility, and the screen's checks.
struct InspectorView: View {
    @ObservedObject var model: DocumentModel
    let canvas: CanvasRef
    @State private var choice: TokenChoice?
    /// The field whose row VoiceOver goes back to.
    @AccessibilityFocusState private var focusedField: String?

    var body: some View {
        // The list stays where it is scrolled to while tokens are over it.
        ZStack {
            panel
                .opacity(choice == nil ? 1 : 0)
                .disabled(choice != nil)
                .accessibilityHidden(choice != nil)
            if let choice { TokenPicker(model: model, choice: choice, close: close) }
        }
        // The tokens show their own refusals while they are open.
        .onChange(of: choice) { old, new in
            if let old { model.picker(old.field, open: false) }
            if let new { model.picker(new.field, open: true) }
        }
        .onChange(of: model.selection) { choice = nil }
        .onChange(of: model.editPlace) { choice = nil }
        .onChange(of: model.inspectorTab) { choice = nil }
        .onDisappear { if let choice { model.picker(choice.field, open: false) } }
    }

    private func close() {
        let field = choice?.field
        choice = nil
        DispatchQueue.main.async { focusedField = field }
    }

    private var panel: some View {
        VStack(spacing: 0) {
            PanelTabs("Inspector", InspectorTab.allCases, selection: $model.inspectorTab) { $0 == .checks ? model.checksTabTitle : $0.rawValue }
                .padding(.horizontal, 16).padding(.vertical, 8)
            List {
                switch model.inspectorTab {
                case .design: design
                case .accessibility: accessibility
                case .checks: checks
                }
            }
        }
    }

    // MARK: Design

    @ViewBuilder private var design: some View {
        if model.selectedNode != nil { PlaceSection(model: model) }
        ForEach(Array(model.propertyGroups.enumerated()), id: \.offset) { _, group in
            if let node = group.modesOf {
                ModesSection(model: model, node: node) {
                    if let refusal = model.inspectorRefusal, refusal.node == node, refusal.field == "modes" { RefusalLabel(refusal: refusal) }
                }
            } else {
                Section(group.title) {
                    ForEach(Array(group.rows.enumerated()), id: \.offset) { _, row in
                        if let edit = row.edit, let node = model.selection {
                            EditRow(model: model, property: row, edit: edit, node: node) { choice = $0 }
                                .accessibilityFocused($focusedField, equals: row.field ?? "")
                        } else if let goes = row.goes {
                            Button { go(goes) } label: { PropertyRow(property: row, icon: "chevron.right") }
                                .tint(.primary)
                                .accessibilityHint(goes.isScreen ? "Opens the screen" : "Shows the state")
                        } else {
                            PropertyRow(property: row)
                        }
                    }
                }
            }
        }
        if model.selection == nil { hint }
    }

    private var hint: some View {
        Text(model.showAllScreens ? "Open a screen and tap a layer to see what it is made of." : "Tap a layer to see what it is made of.")
            .foregroundStyle(.secondary)
    }

    private func go(_ to: LayerProperty.Destination) {
        switch to {
        case .screen(let id):
            model.selection = nil
            model.openScreen(id)
        case .state(let name): model.showState(name)
        }
    }

    // MARK: Accessibility

    @ViewBuilder private var accessibility: some View {
        if let node = model.selectedNode {
            PlaceSection(model: model)
            let entry = model.reply?.readingOrder.first { $0.node == node.id }
            Section(node.displayName) {
                ForEach(model.accessibilityProperties(of: node, read: entry?.role), id: \.title) { row in
                    if let edit = row.edit { EditRow(model: model, property: row, edit: edit, node: node.id) }
                }
                if let hint = node.a11y.hint { PropertyRow(property: LayerProperty(title: "Hint", value: hint)) }
            }
        } else {
            hint
        }
        Section("VoiceOver Reading Order") {
            ForEach(Array((model.reply?.readingOrder ?? []).enumerated()), id: \.offset) { i, entry in
                let language = entry.lang.flatMap { $0 == model.viewLocale ? nil : languageName($0) }
                let role = [entry.level.map { "\(entry.role) \($0)" } ?? entry.role, language].compactMap { $0 }.joined(separator: ", ")
                PropertyRow(property: LayerProperty(title: "\(i + 1). \(entry.name.isEmpty ? "(no name)" : entry.name)", value: role))
            }
        }
    }

    // MARK: Checks

    @ViewBuilder private var checks: some View {
        // It explains most of what is listed below.
        if let library = model.project?.designSystem.library, library.isMissing {
            Section("Design System") {
                Text("Can’t reach \(library.path). Tokens and components that come from it are errors until it is there.")
            }
        }
        // Text can fit in one language and not in another.
        if let locale = model.viewLocale, !model.languageProblems.isEmpty {
            Section("In \(languageName(locale))") { ForEach(model.languageProblems) { problem($0) } }
        }
        Section(model.reply?.screen.name ?? "Checks") {
            if let found = model.reply?.diagnostics, !found.isEmpty {
                ForEach(found) { problem($0) }
            } else {
                Label("No problems", systemImage: "checkmark.seal").foregroundStyle(.secondary)
            }
        }
    }

    @ViewBuilder private func problem(_ d: Diagnostic) -> some View {
        if d.node == nil && d.state == nil && d.breakpoint == nil {
            ProblemRow(problem: d)
        } else {
            Button {
                model.show(d)
                canvas.view?.revealSelection()
            } label: {
                ProblemRow(problem: d)
            }
            .tint(.primary)
            .accessibilityHint(d.node == nil ? "Shows where it is" : "Selects the layer")
        }
    }
}

private extension LayerProperty.Destination {
    var isScreen: Bool { if case .screen = self { true } else { false } }
}

private extension DocumentModel {
    /// Goes to the layer a problem is about, where the problem is.
    func show(_ d: Diagnostic) {
        // What only a state shows can be picked only there.
        if let state = d.state, progress(of: state) == .designed { showState(state) }
        if let breakpoint = d.breakpoint, breakpoint != self.breakpoint { self.breakpoint = breakpoint }
        if let node = d.node { selection = node.components(separatedBy: "/").first }
    }
}

/// A name and its value, beside each other, or below when they don't fit.
struct PropertyRow: View {
    let property: LayerProperty
    /// Says that it leads somewhere.
    var icon: String?

    var body: some View {
        HStack(spacing: 8) {
            ViewThatFits(in: .horizontal) {
                HStack(alignment: .firstTextBaseline, spacing: 12) {
                    title.fixedSize()
                    Spacer(minLength: 0)
                    value(.trailing).fixedSize()
                }
                VStack(alignment: .leading, spacing: 2) {
                    title
                    value(.leading)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            if let icon { Image(systemName: icon).imageScale(.small) }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(property.title)
        .accessibilityValue([property.value, property.detail].compactMap { $0 }.joined(separator: ", "))
    }

    private var title: some View { Text(property.title).foregroundStyle(Color.primary) }

    private func value(_ side: HorizontalAlignment) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            if let color = property.color.flatMap(Color.init(displayP3:)) {
                // Level with the middle of the first line.
                Swatch(color: color).alignmentGuide(.firstTextBaseline) { $0.height * 0.8 }
            }
            VStack(alignment: side, spacing: 0) {
                Text(property.value).foregroundStyle(icon == nil ? .secondary : .primary)
                if let detail = property.detail { Text(detail).font(.caption).foregroundStyle(.secondary) }
            }
            .multilineTextAlignment(side == .trailing ? .trailing : .leading)
        }
    }
}

/// A problem in words, with where it is.
private struct ProblemRow: View {
    let problem: Diagnostic

    private var place: String {
        [problem.node, problem.state.map { "in \(stateTitle($0))" }, problem.breakpoint.map { "at \($0)" },
         problem.modes.flatMap { $0.isEmpty ? nil : "in \(modesSummary($0))" }, problem.code].compactMap { $0 }.joined(separator: " · ")
    }

    var body: some View {
        Label {
            VStack(alignment: .leading, spacing: 2) {
                Text(problem.message)
                Text(place).font(.caption).foregroundStyle(.secondary)
            }
        } icon: {
            Image(systemName: problem.isError ? "xmark.octagon.fill" : "exclamationmark.triangle.fill")
                .foregroundStyle(problem.isError ? .red : .orange)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(problem.isError ? "Error" : "Warning"), \(problem.message)")
        .accessibilityValue(place)
    }
}
