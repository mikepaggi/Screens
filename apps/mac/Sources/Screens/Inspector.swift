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
        if let node = model.selectedNode, model.sources[node.id] != nil {
            AccessibilitySection(model: model, node: node).id(node.id)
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
        // Text can fit in one language and not in another.
        if let locale = model.viewLocale, !model.languageProblems.isEmpty {
            Section("In \(languageName(locale))") { ForEach(model.languageProblems) { problem($0) } }
        }
        Section(model.reply?.screen.name ?? "Checks") {
            if let diags = model.reply?.diagnostics, !diags.isEmpty {
                ForEach(diags) { problem($0) }
            } else {
                Label("No problems", systemImage: "checkmark.seal").foregroundStyle(.secondary)
            }
        }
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

/// A problem in words, with where it is.
struct DiagnosticLabel: View {
    let diagnostic: Diagnostic

    var body: some View {
        let d = diagnostic
        HStack(alignment: .firstTextBaseline) {
            Image(systemName: d.isError ? "xmark.octagon.fill" : "exclamationmark.triangle.fill")
                .foregroundStyle(d.isError ? .red : .orange)
                .accessibilityLabel(d.isError ? "Error" : "Warning")
            VStack(alignment: .leading, spacing: 2) {
                Text(d.message)
                Text([d.code, d.node, d.state.map { "in \(stateTitle($0))" }, d.breakpoint.map { "at \($0)" },
                      d.modes.flatMap { $0.isEmpty ? nil : "in \(modesSummary($0))" }].compactMap { $0 }.joined(separator: " · "))
                    .font(.ui(.caption1)).foregroundStyle(.secondary)
            }
        }
    }
}

/// What editing at a breakpoint means, what it changes on the selection, and
/// the layers it hides (which the canvas cannot show).
private struct BreakpointSection: View {
    @ObservedObject var model: DocumentModel

    private var minWidth: Double {
        model.systemBreakpoints.first { $0.name == model.breakpoint }?.minWidth ?? 0
    }

    var body: some View {
        Section("Breakpoint \(model.breakpoint ?? "")") {
            Label("Changes here apply from \(formatted(minWidth)) points wide and up, and leave narrower layouts alone.",
                  systemImage: "rectangle.split.3x1")
                .foregroundStyle(.secondary)
            if let node = model.selection, let fields = model.reply?.overrides[node]?.object, !fields.isEmpty {
                LabeledContent("Changed here", value: fields.keys.sorted()
                    .map { $0 == "childOrder" ? "layer order" : $0 }.joined(separator: ", "))
                Button("Reset Layer to Narrower Layout") { model.resetOverrides(on: node) }
                    .sizedButtons()
                    .help("Remove this breakpoint’s changes to the layer")
            }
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

/// A text field that saves on Return and when it loses focus, and follows
/// changes made elsewhere while it is not being edited. With `preview`, the
/// canvas shows each keystroke right away (`nil` ends the preview) and the
/// final value is saved once, as one undo step. Escape puts the value back,
/// and so does a save that is refused, so the field never shows a value the
/// layer doesn't have.
struct CommitField: View {
    let title: String
    let value: String
    var prompt: String?
    var preview: ((String?) -> Void)?
    /// For sentences: the text goes on over more lines instead of being cut off.
    var wraps = false
    /// Saves the text; false when it was not saved.
    let commit: (String) -> Bool

    @State private var draft = ""
    @State private var saved = ""
    @State private var previewing = false
    @FocusState private var focused: Bool

    var body: some View {
        TextField(title, text: $draft, prompt: prompt.map { Text($0) }, axis: wraps ? .vertical : .horizontal)
            .focused($focused)
            .onAppear { draft = value; saved = value }
            .onChange(of: value) { _, new in
                // While a change is being typed, the value shown elsewhere
                // follows the preview; keep the draft and what it replaces.
                guard !focused || draft == saved else { return }
                draft = new
                saved = new
            }
            .onChange(of: draft) { _, new in
                guard focused, let preview else { return }
                if new == saved {
                    endPreview()
                } else {
                    previewing = true
                    preview(new)
                }
            }
            .onSubmit(save)
            .onExitCommand {
                draft = saved
                endPreview()
            }
            .onChange(of: focused) { _, now in if !now { save() } }
            .onDisappear(perform: save)
    }

    private func save() {
        guard draft != saved else {
            endPreview()
            return
        }
        saved = draft
        // The write replaces the preview.
        previewing = false
        if !commit(draft) {
            draft = value
            saved = value
        }
    }

    private func endPreview() {
        guard previewing else { return }
        previewing = false
        preview?(nil)
    }
}

/// Why a change to the selection was refused, or would be if saved, with
/// the design system or accessibility rule it breaks.
struct RefusalSection: View {
    let refusal: Refusal

    var body: some View {
        Section { RefusalLabel(refusal: refusal) }
    }
}

/// The same words, for the inspector and for a picker's popover.
struct RefusalLabel: View {
    let refusal: Refusal

    var body: some View {
        Label {
            VStack(alignment: .leading, spacing: 4) {
                Text(refusal.title).font(.ui(.headline))
                ForEach(refusal.reasons, id: \.self) {
                    Text($0).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
            }
        } icon: {
            Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.orange)
        }
        .accessibilityElement(children: .combine)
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
        if let component { props(component) }
        if let component { states(component) }
        Section("Position and size") {
            if model.isPlacedByLayout(node.id) {
                LabeledContent("Position", value: "Set by auto layout")
            } else {
                number("X", "x", shown: node.rect.x)
                number("Y", "y", shown: node.rect.y)
            }
            size("Width", "width", shown: node.rect.w)
            size("Height", "height", shown: node.rect.h)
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
                Toggle("Underline", isOn: Binding(
                    get: { node.text?.underline ?? false },
                    set: { model.set("style.underline", $0 || model.overriding ? $0 : nil, on: node.id) }
                ))
                token("Color", "style.color", type: "color")
            }
            SpansSection(model: model, node: node, source: source) { AnyView(token($0, $1, type: $2)) }
        } else if component == nil {
            Section("Appearance") {
                if node.kind != "image" { token("Fill", "fill", type: "color") }
                token("Stroke", "stroke", type: "color")
                if source["stroke"] != nil {
                    token("Stroke width", "strokeWidth", type: "dimension")
                }
                token("Outline", "outline.color", type: "color")
                if source["outline.color"] != nil {
                    token("Outline width", "outline.width", type: "dimension")
                    token("Outline offset", "outline.offset", type: "dimension")
                }
                if !["ellipse", "path"].contains(node.kind) { token("Corner radius", "radius", type: "dimension") }
            }
        }
        if node.kind == "path" { pathSection }
        if component != nil || ["path", "image", "frame"].contains(node.kind) {
            Section("Right to left") { mirror }
        }
        if node.kind == "frame" || component != nil { ModesSection(model: model, node: node.id) }
        if source["layout"] != nil {
            Section("Auto layout") {
                SizedPicker("Direction", selection: Binding(
                    get: { source["layout.direction"]?.string ?? "column" },
                    set: { model.set("layout.direction", $0, on: node.id) }
                ), value: source["layout.direction"]?.string == "row" ? "Row" : "Column") {
                    Text("Row").tag("row")
                    Text("Column").tag("column")
                }
                wrap
                token("Gap", "layout.gap", type: "dimension")
                token("Padding", "layout.padding", type: "dimension")
            }
        }
        BehaviorSection(model: model, node: node.id)
    }

    private var pathSection: some View {
        Section("Path") {
            if source["stroke"] != nil {
                choice("Line ends", "strokeCap", [("butt", "Flat"), ("round", "Round"), ("square", "Square")])
                choice("Line corners", "strokeJoin", [("miter", "Sharp"), ("round", "Round"), ("bevel", "Cut off")])
            }
            if source["fill"] != nil {
                choice("Overlaps", "fillRule", [("nonzero", "Filled"), ("evenodd", "Cut out")])
            }
            let editing = model.editingPath == node.id
            Button(editing ? "Done Editing Points" : "Edit Points") {
                if editing { model.stopEditingPath() } else { model.editPoints(of: node.id) }
            }
            .sizedButtons()
        }
    }

    /// One of a few named values, the first being the default.
    private func choice(_ title: String, _ field: String, _ options: [(value: String, name: String)]) -> some View {
        let chosen = source[field]?.string ?? options[0].value
        return SizedPicker(title, selection: Binding(
            get: { chosen },
            // At a breakpoint, leaving it out means what narrower layouts have.
            set: { model.set(field, $0 == options[0].value && !model.overriding ? nil : $0, on: node.id) }
        ), value: options.first { $0.value == chosen }?.name ?? chosen) {
            ForEach(options, id: \.value) { Text($0.name).tag($0.value) }
        }
    }

    /// Off is the default, so the base design leaves it out. A breakpoint says
    /// so, as a narrower layout may have it on.
    @ViewBuilder private var wrap: some View {
        let column = source["layout.direction"]?.string != "row"
        let what = column ? "Layers that don’t fit the height flow into a new column"
                          : "Layers that don’t fit the width flow onto a new line"
        let on = source["layout.wrap"]?.bool ?? false
        Toggle("Wrap", isOn: Binding(
            get: { on },
            set: { model.set("layout.wrap", $0 ? true : !model.overriding ? nil : false, on: node.id) }))
            .help(what)
            .accessibilityHint(what)
        if on, column, source["height"] == nil || source["height"]?.string == "hug" {
            Text("This column hugs its height, so it never runs out of room. Give it a height to wrap.")
                .font(.ui(.caption1))
                .foregroundStyle(.secondary)
        }
    }

    /// Off is the default, so it is left out where that means the same. A
    /// component, a layer around this one or a narrower layout can have it on.
    private var mirror: some View {
        let what = "Turns icons that point somewhere, such as a back arrow, around in Arabic, Hebrew and other right-to-left languages. Leave it off for logos and photos."
        let around = model.ancestors(of: node.id).first.flatMap { model.reply?.screen.node($0) }?.mirrored ?? false
        let says = component != nil || around || model.overriding
        return Toggle("Mirror drawing", isOn: Binding(
            get: { node.mirrored ?? false },
            set: { model.set("mirror", $0 ? true : says ? false : nil, on: node.id) }))
            .help(what)
            .accessibilityHint(what)
    }

    private func token(_ title: String, _ field: String, type: String) -> some View {
        TokenPicker(title: title, field: field, type: type, current: source[field], tokens: model.tokens(for: field, on: node.kind),
                    chooseRaw: { [model, id = node.id] value in _ = model.set(field, value, on: id) },
                    previewRaw: { [model, id = node.id] value in
                        if let value { model.preview(field, value, on: id) } else { model.endPreview() }
                    },
                    cssColor: { [model] in model.cssHex($0).flatMap(Color.init(hex:)) },
                    // A path's line is part of its drawing, so its width can be
                    // raw. So can how far an outline is from its layer.
                    strict: model.strictTokens && field != "outline.offset" && !(node.kind == "path" && field == "strokeWidth"),
                    allowRaw: { [model] in model.setStrictTokens(false) },
                    promote: { [model, id = node.id] in model.promoteToToken(field, on: id, token: $0) },
                    refusal: model.refusal.flatMap { $0.node == node.id && $0.field == field ? $0 : nil },
                    picking: { [model] in model.picker(field, open: $0) }) {
            // An outline can't do without its color.
            model.set(field == "outline.color" && $0 == nil ? "outline" : field, $0, on: node.id)
        }
    }

    private func number(_ title: String, _ field: String, shown: Double) -> some View {
        CommitField(title: title, value: formatted(source[field]?.number ?? shown), preview: numberPreview(field)) {
            setNumber(field, $0)
        }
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
    @ViewBuilder private func size(_ title: String, _ field: String, shown: Double) -> some View {
        let raw = source[field]
        let mode = raw?.string == "fill" ? "fill" : raw == nil || raw?.string == "hug" ? "hug" : "fixed"
        LabeledContent(title) {
            HStack(spacing: 8) {
                if mode == "fixed" && raw?.string == nil {
                    number("\(title) in points", field, shown: shown)
                        .labelsHidden()
                        .frame(width: TextSize.scaled(64))
                } else {
                    Text(formatted(shown)).monospacedDigit()
                }
                SizedPicker("\(title) sizing", selection: Binding(get: { mode }, set: { new in
                    model.set(field, new == "fixed" ? shown.rounded() as Any : new, on: node.id)
                }), value: mode.capitalized) {
                    Text("Fixed").tag("fixed")
                    if mode == "hug" || source["layout"] != nil || ["text", "path"].contains(node.kind) || node.component != nil {
                        Text("Hug").tag("hug")
                    }
                    if mode == "fill" || model.isPlacedByLayout(node.id) { Text("Fill").tag("fill") }
                }
                .labelsHidden()
                .fixedSize()
            }
        }
    }

    /// Which of its component's states the instance shows. Several can be on.
    /// One it lists that the component doesn't have can only be turned off.
    @ViewBuilder
    private func states(_ component: ProjectInfo.ComponentInfo) -> some View {
        let on = (source["states"]?.array ?? []).compactMap(\.string)
        let all = component.ownStates + on.filter { !component.ownStates.contains($0) }
        if !all.isEmpty {
            Section("States") {
                ForEach(all, id: \.self) { name in
                    Toggle(stateTitle(name), isOn: Binding(
                        get: { on.contains(name) },
                        set: { shown in
                            let states = all.filter { $0 == name ? shown : on.contains($0) }
                            // In a state of the screen, none is a choice too.
                            model.set("states", states.isEmpty && !model.overriding ? nil : states, on: node.id)
                        }))
                }
            }
        }
    }

    private func props(_ component: ProjectInfo.ComponentInfo) -> some View {
        Section("Props") {
            ForEach((component.props ?? [:]).sorted { $0.key < $1.key }, id: \.key) { name, prop in
                let value = source["props.\(name)"] ?? prop.default
                switch prop.type {
                case "enum":
                    SizedPicker(name.capitalized, selection: Binding(
                        get: { value?.string ?? "" }, set: { model.set("props.\(name)", $0, on: node.id) }
                    ), value: (value?.string ?? "").capitalized) {
                        ForEach(prop.options ?? [], id: \.self) { Text($0.capitalized).tag($0) }
                    }
                case "boolean":
                    Toggle(name.capitalized, isOn: Binding(
                        get: { value?.bool ?? false }, set: { model.set("props.\(name)", $0, on: node.id) }))
                case "number":
                    CommitField(title: name.capitalized, value: value?.number.map(formatted) ?? "",
                                preview: numberPreview("props.\(name)")) {
                        setNumber("props.\(name)", $0)
                    }
                default:
                    TextRow(title: name.capitalized, model: model,
                            target: model.editableText("props.\(name)", of: node.id, inherited: prop.default?.string))
                }
            }
        }
    }
}

private struct AccessibilitySection: View {
    @ObservedObject var model: DocumentModel
    let node: DocNode

    var body: some View {
        Section(node.displayName) {
            SizedPicker("Role", selection: Binding(
                get: { node.a11y.role ?? "" },
                set: { model.set("a11y.role", $0.isEmpty ? nil : $0, on: node.id) }
            ), value: node.a11y.role ?? "Automatic") {
                Text("Automatic").tag("")
                ForEach(["button", "link", "heading", "image", "text", "textfield", "checkbox", "switch", "radio",
                         "slider", "tab", "list", "listitem", "navigation", "header", "main", "footer", "group", "none"],
                        id: \.self) { Text($0).tag($0) }
            }
            if node.a11y.role == "heading" {
                Stepper("Heading level \(node.a11y.level ?? 1)", value: Binding(
                    get: { node.a11y.level ?? 1 },
                    set: { model.set("a11y.level", $0, on: node.id) }
                ), in: 1...6)
            }
            TextRow(title: "Label", model: model, target: model.editableText("a11y.label", of: node.id),
                    // With no label of its own, an image has its token's.
                    prompt: node.a11y.label ?? "Read by VoiceOver", previews: false)
            Toggle("Decorative (hidden from VoiceOver)", isOn: Binding(
                get: { node.a11y.hidden ?? false },
                set: { model.set("a11y.hidden", $0 ? true : nil, on: node.id) }
            ))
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
