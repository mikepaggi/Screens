import SwiftUI

/// Properties of the selection, its accessibility, and the screen's checks.
struct Inspector: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        Form {
            switch model.inspectorTab {
            case .design: design
            case .accessibility: accessibility
            case .checks: checks
            }
        }
        .formStyle(.grouped)
        .followsTextSize()
        .safeAreaBar(edge: .top) {
            NeutralTabs(label: "Inspector", tabs: InspectorTab.allCases,
                        title: { $0 == .checks ? model.checksTabTitle : $0.rawValue },
                        help: { $0 == .checks ? "Checks: \(model.checksSummary)" : nil },
                        selection: $model.inspectorTab)
            .padding(.horizontal, 12)
            .padding(.bottom, 8)
        }
    }

    @ViewBuilder private var design: some View {
        if !model.showsLibraryItem {
            if let state = model.state {
                StateSection(model: model, state: state).id(state)
                if model.selection != nil, let refusal = model.refusal, refusal.node.isEmpty { RefusalSection(refusal: refusal) }
            } else if model.breakpoint != nil {
                BreakpointSection(model: model)
            }
        }
        if let component = model.selectedComponent {
            ComponentSection(model: model, component: component)
        } else if let token = model.selectedToken {
            TokenSection(token: token)
        } else if model.libraryItem == .designSystem, let project = model.project {
            DesignSystemSection(project: project)
        } else if let node = model.selectedNode, let source = model.sources[node.id] {
            DesignSections(model: model, node: node, source: source).id(node.id)
        } else if let id = model.selection, let slot = model.slots[id] {
            SlotSection(model: model, id: id, slot: slot)
        } else if let screen = model.reply?.screen {
            Section(screen.name) {
                LabeledContent("Size", value: "\(formatted(screen.width)) × \(formatted(screen.height))")
            }
            if let info = model.currentScreen, info.isExploration { ExplorationSection(model: model, screen: info) }
            if let refusal = model.refusal, refusal.node.isEmpty { RefusalSection(refusal: refusal) }
            Section("Behavior") {
                TextList(title: "Note", prompt: "How the screen behaves",
                         items: model.reply?.document["behavior"]?["notes"]?.array?.compactMap(\.string) ?? []) { model.setScreenNotes($0) }
            }
            ViewModesSection(model: model)
            CanvasSection(model: model)
            hint
        }
    }

    @ViewBuilder private var accessibility: some View {
        if let node = model.selectedNode, let source = model.sources[node.id] {
            AccessibilitySection(model: model, node: node, source: source).id(node.id)
        } else {
            hint
        }
        Section("VoiceOver reading order") {
            ForEach(Array((model.reply?.readingOrder ?? []).enumerated()), id: \.element.id) { i, e in
                HStack(alignment: .firstTextBaseline) {
                    Text("\(i + 1).").monospacedDigit().foregroundStyle(.secondary)
                    Text(e.name.isEmpty ? "(no name)" : e.name)
                    Spacer()
                    // Text with no translation, read in another language.
                    if let lang = e.lang, lang != model.viewLocale {
                        Text(languageName(lang)).font(.ui(.caption1)).foregroundStyle(.secondary)
                    }
                    Text(e.level.map { "\(e.role) \($0)" } ?? e.role).font(.ui(.caption1)).foregroundStyle(.secondary)
                }
                .accessibilityElement(children: .combine)
            }
        }
    }

    private var hint: some View {
        Section {
            Text(model.showAllScreens
                ? "Click a screen or use the arrow keys to pick it. Double-click it or press Return to open it."
                : "Click a layer, or press Tab on the canvas to move through layers in reading order.")
                .foregroundStyle(.secondary)
        }
    }

    @ViewBuilder private var checks: some View {
        // It explains most of what is listed below.
        if let library = model.project?.designSystem.library, library.isMissing {
            Section("Design System") {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Can’t find \(library.path)")
                    Text("Tokens and components that come from it are errors until it is there.")
                        .font(.ui(.caption1)).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
                .accessibilityElement(children: .combine)
                Button("Locate…") { model.chooseLibrary() }.sizedButtons()
            }
        }
        ProblemSections(model: model) { problem($0) }
    }

    /// Selects the layer it is about.
    private func problem(_ d: Diagnostic) -> some View {
        Button {
            // What only a state shows can be picked only there.
            if let state = d.state, model.progress(of: state) == .designed { model.showState(state) }
            if let node = d.node { model.selection = node.components(separatedBy: "/").first }
        } label: {
            DiagnosticLabel(diagnostic: d)
        }
        .buttonStyle(.plain)
    }
}

/// What editing at a breakpoint means, what it changes on the selection, and
/// the layers it hides (which the canvas cannot show).
private struct BreakpointSection: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        Section("Breakpoint \(model.breakpoint ?? "")") {
            EditPlaceNote(model: model)
            ResetLayer(model: model)
            if model.reordersScreen {
                LabeledContent("Screen’s layer order") {
                    Button("Reset") { model.resetScreenOrder() }
                        .sizedButtons()
                        .accessibilityLabel("Reset the screen’s layer order")
                }
                .help("This breakpoint orders the screen’s top-level layers differently. Reset to use the narrower layout’s order.")
            }
            ForEach(model.hiddenHere, id: \.self) { id in
                LabeledContent {
                    Button("Show") { model.set("visible", nil, on: id) }
                        .sizedButtons()
                        .accessibilityLabel("Show \(id)")
                } label: {
                    Label(id, systemImage: "eye.slash")
                }
                .help("Hidden at this breakpoint and wider")
            }
        }
    }
}

struct RefusalSection: View {
    let refusal: Refusal

    var body: some View {
        Section { RefusalLabel(refusal: refusal) }
    }
}

private struct DesignSections: View {
    @ObservedObject var model: DocumentModel
    let node: DocNode
    let source: JSONValue

    private var component: ProjectInfo.ComponentInfo? {
        node.component.flatMap { id in model.project?.components.first { $0.id == id } }
    }

    var body: some View {
        Section(node.displayName) {
            LabeledContent("Type", value: component.map { "Instance of \($0.name)" } ?? node.kind.capitalized)
            if node.kind == "text" {
                TextRow(title: "Text", model: model, target: model.editableText("text", of: node.id))
            }
        }
        if let refusal = model.inspectorRefusal, refusal.node == node.id { RefusalSection(refusal: refusal) }
        if component != nil { Section("Props") { rows(model.propFields(of: node, source)) } }
        fields("States", model.stateFields(of: node, source))
        Section("Position and size") {
            if model.isPlacedByLayout(node.id) { LabeledContent("Position", value: "Set by auto layout") }
            rows(model.placeFields(of: node, source))
        }
        if node.kind == "image" {
            // A photo is usually a file of its own; a token suits a logo that
            // is another file in each mode.
            Section("Image") { token("File", "src", type: "file") }
            PlaybackSection(model: model, node: node, source: source)
        }
        if node.kind == "text" {
            Section("Type") {
                token("Style", "style.typography", type: "typography")
                FontPickers(model: model, node: node, source: source)
                rows([model.toggleField("Underline", "style.underline", node.text?.underline == true, on: node.id)])
                token("Color", "style.color", type: "color")
            }
            SpansSection(model: model, node: node, source: source) { AnyView(token($0, $1, type: $2)) }
        }
        fields("Appearance", model.lookFields(of: node, source))
        if node.kind == "path" { pathSection }
        fields("Right to left", [model.mirrorField(of: node)].compactMap { $0 })
        if node.kind == "frame" || component != nil { ModesSection(model: model, node: node.id) }
        if source["layout"] != nil {
            Section("Auto layout") {
                rows(model.layoutFields(of: node, source))
                token("Padding", "layout.padding", type: "dimension")
            }
        }
        BehaviorSection(model: model, node: node.id)
    }

    private var pathSection: some View {
        Section("Path") {
            rows(model.pathFields(of: node, source))
            let editing = model.editingPath == node.id
            Button(editing ? "Done Editing Points" : "Edit Points") {
                if editing { model.stopEditingPath() } else { model.editPoints(of: node.id) }
            }
            .sizedButtons()
        }
    }

    /// A section for fields the layer has, if it has any.
    @ViewBuilder private func fields(_ title: String, _ all: [LayerProperty]) -> some View {
        if !all.isEmpty { Section(title) { rows(all) } }
    }

    private func rows(_ all: [LayerProperty]) -> some View {
        ForEach(all, id: \.title) { FieldRow(model: model, property: $0, node: node, source: source) }
    }

    private func token(_ title: String, _ field: String, type: String) -> some View {
        TokenRow(model: model, title: title, field: field, type: type, node: node, source: source)
    }
}

/// A token picker for a layer's field.
private struct TokenRow: View {
    @ObservedObject var model: DocumentModel
    let title: String, field: String, type: String
    let node: DocNode
    let source: JSONValue

    var body: some View {
        TokenPicker(title: title, field: field, type: type, current: source[field], tokens: model.tokens(for: field, on: node.kind),
                    chooseRaw: { [model, id = node.id] value in _ = model.set(field, value, on: id) },
                    previewRaw: { [model, id = node.id] value in
                        if let value { model.preview(field, value, on: id) } else { model.endPreview() }
                    },
                    cssColor: { [model] in model.cssHex($0).flatMap(Color.init(hex:)) },
                    strict: model.needsToken(field, on: node.kind),
                    allowRaw: { [model] in model.setStrictTokens(false) },
                    promote: { [model, id = node.id] in model.promoteToToken(field, on: id, token: $0) },
                    refusal: model.refusal.flatMap { $0.node == node.id && $0.field == field ? $0 : nil },
                    picking: { [model] in model.picker(field, open: $0) }) {
            model.setToken(field, $0, on: node.id)
        }
    }
}

/// A field of a layer that can be changed. What it saves is in `Shared/LayerFields.swift`.
private struct FieldRow: View {
    @ObservedObject var model: DocumentModel
    let property: LayerProperty
    let node: DocNode
    let source: JSONValue

    var body: some View {
        switch property.edit {
        case .words(let target, let prompt, let previews):
            TextRow(title: property.title, model: model, target: target, prompt: prompt, previews: previews)
        case .number(let field, let value):
            number(property.title, field, value)
        case .size(let field, let shown, let mode, let modes, let isTyped):
            size(field, shown: shown, mode: mode, modes: modes, isTyped: isTyped)
        case .toggle(let on, let hint, let save):
            Toggle(property.title, isOn: Binding(get: { on }, set: save))
                .help(hint ?? "")
                .accessibilityHint(hint ?? "")
            if let note = property.note { Text(note).font(.ui(.caption1)).foregroundStyle(.secondary) }
        case .choice(let chosen, let options, let save):
            SizedPicker(property.title, selection: Binding(get: { chosen }, set: save),
                        value: options.first { $0.value == chosen }?.name ?? chosen) {
                ForEach(options, id: \.value) { Text($0.name).tag($0.value) }
            }
        case .token(let type):
            TokenRow(model: model, title: property.title, field: property.field ?? "", type: type, node: node, source: source)
        // Fonts have their own pickers.
        case .font, nil:
            LabeledContent(property.title, value: property.value)
        }
    }

    private func number(_ title: String, _ field: String, _ value: Double?) -> some View {
        CommitField(title: title, value: value.map(formatted) ?? "", preview: numberPreview(field)) { setNumber(field, $0) }
    }

    /// Shows a number on the canvas while it is typed: half-typed text such
    /// as `-` leaves the last number shown.
    private func numberPreview(_ field: String) -> (String?) -> Void {
        { [model, id = node.id] text in
            guard let text else { return model.endPreview() }
            if let v = parseNumber(text) { model.preview(field, v, on: id) }
        }
    }

    /// Saves typed text as a number, or says it isn't one.
    private func setNumber(_ field: String, _ text: String) -> Bool {
        guard let v = parseNumber(text) else {
            NSSound.beep()
            model.announce("\(text) is not a number")
            return false
        }
        return model.set(field, v, on: node.id)
    }

    /// A size is fixed, hugs its content, or fills its auto layout parent.
    private func size(_ field: String, shown: Double, mode: String, modes: [String], isTyped: Bool) -> some View {
        LabeledContent(property.title) {
            HStack(spacing: 8) {
                if isTyped {
                    number("\(property.title) in points", field, shown)
                        .labelsHidden()
                        .frame(width: TextSize.scaled(64))
                } else {
                    Text(formatted(shown)).monospacedDigit()
                }
                SizedPicker("\(property.title) sizing", selection: Binding(get: { mode }, set: { new in
                    model.set(field, new == "fixed" ? shown.rounded() as Any : new, on: node.id)
                }), value: mode.capitalized) {
                    ForEach(modes, id: \.self) { Text($0.capitalized).tag($0) }
                }
                .labelsHidden()
                .fixedSize()
            }
        }
    }
}

private struct AccessibilitySection: View {
    @ObservedObject var model: DocumentModel
    let node: DocNode
    let source: JSONValue

    var body: some View {
        Section(node.displayName) {
            ForEach(model.accessibilityFields(of: node, read: nil), id: \.title) { field in
                if field.field == "a11y.level" {
                    Stepper("Heading level \(node.a11y.level ?? 1)", value: Binding(
                        get: { node.a11y.level ?? 1 },
                        set: { model.set("a11y.level", $0, on: node.id) }
                    ), in: 1...6)
                } else {
                    FieldRow(model: model, property: field, node: node, source: source)
                }
            }
        }
        if let refusal = model.refusal, refusal.node == node.id { RefusalSection(refusal: refusal) }
    }
}

/// A component's contract: its props and where it lives in code.
private struct ComponentSection: View {
    @ObservedObject var model: DocumentModel
    let component: ProjectInfo.ComponentInfo

    var body: some View {
        Section(component.name) {
            LabeledContent("File", value: component.file)
            if model.componentLook == nil {
                Text("To place it on a screen, choose it in Layer > Component Tool.")
                    .font(.ui(.caption1)).foregroundStyle(.secondary)
            }
        }
        if !component.isShared { LookEditor(model: model, component: component).id(component.id) }
        Section("Props") {
            let props = (component.props ?? [:]).sorted { $0.key < $1.key }
            if props.isEmpty { Text("None").foregroundStyle(.secondary) }
            ForEach(props, id: \.key) { name, prop in
                LabeledContent(name, value: prop.options.map { $0.joined(separator: " | ") } ?? prop.type)
            }
        }
        if component.isShared, let states = component.states, !states.isEmpty {
            Section("States") {
                ForEach(states, id: \.self) { Text(componentStateTitle($0)) }
            }
        }
        if let slots = component.slots, !slots.isEmpty {
            Section("Slots") {
                ForEach(slots.sorted { $0.key < $1.key }, id: \.key) { name, slot in
                    LabeledContent {
                        Text(slot.takes)
                    } label: {
                        Text(name)
                        if let about = slot.description { Text(about) }
                    }
                }
            }
        }
        Section("Code") {
            let code = (component.code ?? [:]).sorted { $0.key < $1.key }
            if code.isEmpty { Text("No code linked").foregroundStyle(.secondary) }
            ForEach(code, id: \.key) { framework, binding in
                VStack(alignment: .leading, spacing: 2) {
                    Text("\(framework): \(binding.name)")
                    if let from = binding.import { Text("import from \(from)").font(.ui(.caption1)).foregroundStyle(.secondary) }
                    if let source = binding.source { Text(source).font(.ui(.caption1)).foregroundStyle(.secondary) }
                }
                .accessibilityElement(children: .combine)
            }
        }
    }
}

/// The project's canvas colors, for light and dark appearance. Unset, each
/// person's Settings decide; set, they are stored in `screens.json` and
/// everyone sees the same canvas.
private struct CanvasSection: View {
    @ObservedObject var model: DocumentModel

    private var canvas: ProjectInfo.Canvas? { model.project?.canvas }
    private var isSet: Bool { canvas?.light != nil || canvas?.darkIsOwn == true }

    var body: some View {
        Section {
            Toggle("Only allow design tokens", isOn: Binding(
                get: { model.strictTokens },
                set: { model.setStrictTokens($0) }))
                .help("strictTokens in screens.json: raw colors and sizes are refused")
        } header: {
            Text("Design System")
        } footer: {
            Text(model.strictTokens
                ? "Colors and sizes must come from tokens."
                : "Raw colors and sizes are allowed and marked as not from a token.")
                .foregroundStyle(.secondary)
        }
        Section {
            row("Light", dark: false)
            row("Dark", dark: true)
        } header: {
            Text("Canvas")
        } footer: {
            Text(isSet
                ? "Saved in this project for everyone. Dark uses the light color unless it has its own."
                : "Choosing a color saves it in this project for everyone. Your own defaults are in Settings.")
                .foregroundStyle(.secondary)
        }
    }

    /// The color for one appearance, where it comes from, and a way to clear it.
    private func row(_ title: String, dark: Bool) -> some View {
        let own = dark ? (canvas?.darkIsOwn == true ? canvas?.dark : nil) : canvas?.light
        let shown = canvas?.color(dark: dark)?.hex
            ?? String(format: "#%08x", AppSettings.canvasBackground(dark: dark))
        let source = own?.css ?? (dark && canvas?.light != nil ? "Same as light" : "App setting")
        return LabeledContent(title) {
            HStack {
                Text(source)
                    .font(own == nil ? .ui() : .ui(.caption1).monospaced())
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                ColorPicker("\(title) canvas background", selection: Binding(
                    get: { Color(hex: shown) ?? .gray },
                    set: { model.setCanvasBackground($0.hexString, dark: dark) }),
                    supportsOpacity: false)
                .labelsHidden()
                if own != nil {
                    Button {
                        model.setCanvasBackground(nil, dark: dark)
                    } label: {
                        Image(systemName: "arrow.uturn.backward")
                    }
                    .buttonStyle(.borderless)
                    .help(dark ? "Use the light color" : "Use the app setting")
                    .accessibilityLabel(dark ? "Use the light color for dark" : "Use the app setting for light")
                }
            }
        }
    }
}
