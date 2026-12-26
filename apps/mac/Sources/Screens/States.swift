import SwiftUI

/// How far a screen has got with one state, as the core reports it.
enum StateProgress: String, Decodable { case designed, described, notNeeded, notMentioned }

/// "no-permission" as people read it: "No permission".
func stateTitle(_ name: String) -> String { name.replacingOccurrences(of: "-", with: " ").capitalizedFirst }

/// "Invalid and focus" for `invalid+focus`, a look for both at once.
func componentStateTitle(_ name: String) -> String {
    stateTitle(name.replacingOccurrences(of: "+", with: " and "))
}

/// How the core labels the look of a component in one variant or state.
func lookTitle(_ label: String?) -> String {
    guard let label else { return "Default" }
    if label.hasPrefix("state:") { return componentStateTitle(String(label.dropFirst(6))) }
    return label.replacingOccurrences(of: "=", with: ": ")
}

/// What the sheet about a state does.
enum StateSheet: Identifiable, Equatable {
    case new
    case rename(String)
    case notNeeded(String)
    /// A state of the component picked in the library.
    case component
    var id: String {
        switch self {
        case .new: "new"
        case .rename(let name): "rename \(name)"
        case .notNeeded(let name): "not needed \(name)"
        case .component: "component"
        }
    }
}

extension DocumentModel {
    /// What the open screen's file says about its states, by name.
    var screenStates: [String: JSONValue] { reply?.document["states"]?.object ?? [:] }

    func progress(of state: String) -> StateProgress? { reply?.states[state] }

    /// Every state to offer: designed ones first, then what is left to do.
    var stateNames: [String] {
        let order: [StateProgress] = [.designed, .described, .notMentioned, .notNeeded]
        return order.flatMap { p in (reply?.states ?? [:]).filter { $0.value == p }.keys.sorted() }
    }

    /// Whether edits go to a breakpoint or a state, where leaving a field out
    /// means what the design has without it.
    var overriding: Bool { breakpoint != nil || state != nil }

    /// Whether the state shown has a look of its own.
    var stateIsDesigned: Bool { state.flatMap(progress) == .designed }

    /// "Hid Title in Error", "Hid Title at md and wider", or just what was done.
    func placed(_ done: String) -> String {
        if let state { return "\(done) in \(stateTitle(state))" }
        return breakpoint.map { "\(done) at \($0) and wider" } ?? done
    }

    /// Leaving the layer out, as a menu says it.
    var deleteTitle: String {
        if let state { return "Hide in \(stateTitle(state))" }
        return breakpoint.map { "Hide at \($0) and Wider" } ?? "Delete"
    }

    /// What VoiceOver says when another state is shown.
    var stateSummary: String {
        let problems = (reply?.diagnostics ?? []).filter { $0.state == state }.count
        let count = problems == 0 ? "No problems" : problems == 1 ? "1 problem" : "\(problems) problems"
        guard let state else { return "Normal design. \(count)" }
        let undesigned = stateIsDesigned ? "" : ", not designed yet"
        return "\(stateTitle(state)) state\(undesigned). \(count)"
    }

    /// Shows a state, or the normal design for nil. A state that another
    /// screen shows opens that screen.
    func showState(_ name: String?) {
        if let name, let shown = screenStates[name]?["screen"]?.string, let screen = project?.screen(shown) {
            screenID = shown
            announce("\(stateTitle(name)) is shown by \(screen.name)")
            return
        }
        state = name
    }

    /// The next designed state, or the one before; the normal design is first.
    func stepState(forward: Bool) {
        let designed = stateNames.filter { progress(of: $0) == .designed && screenStates[$0]?["screen"] == nil }
        let all: [String?] = [nil] + designed
        let i = all.firstIndex(of: state) ?? 0
        let j = i + (forward ? 1 : -1)
        if all.indices.contains(j) { state = all[j] } else { NSSound.beep() }
    }

    /// Changes what a state says, besides its look. Nil removes a field.
    @discardableResult
    func describeState(_ name: String, _ change: [String: Any]) -> Bool {
        guard let screenID else { return false }
        let request = change.merging(["cmd": "set_state", "screen": screenID, "name": name]) { $1 }
        return apply(request, "states.\(name)", on: "")
    }

    /// Changes a field of what a layer does. Nil removes it.
    @discardableResult
    func setBehavior(_ field: String, _ value: Any?, of node: String) -> Bool {
        guard let screenID else { return false }
        return apply(["cmd": "set_behavior", "screen": screenID, "node": node, field: value ?? NSNull()], "behavior.\(field)", on: node)
    }

    /// Replaces the notes on how the whole screen behaves.
    func setScreenNotes(_ notes: [String]) -> Bool {
        guard let screenID else { return false }
        return apply(["cmd": "set_behavior", "screen": screenID, "screenNotes": notes], "behavior.notes", on: "")
    }

    /// Removes a state with everything it changes. Undo brings it back.
    func removeState(_ name: String) {
        guard let core, let screenID else { return }
        do {
            try core.call(["cmd": "remove_state", "screen": screenID, "name": name])
            switchingQuietly = true
            state = nil
            switchingQuietly = false
            reload()
            announce("Removed the \(stateTitle(name)) state")
        } catch {
            report(error, "Couldn’t remove the state")
        }
    }

    /// Does what the sheet was filled in for. Returns why it failed, or nil.
    func finish(_ sheet: StateSheet, name: String, text: String) -> String? {
        if sheet == .component { return createComponentState(name, when: text) }
        guard let core, let screenID else { return "No screen is open" }
        do {
            switch sheet {
            case .new:
                try core.call(["cmd": "set_state", "screen": screenID, "name": name, "when": text])
            case .rename(let old):
                try core.call(["cmd": "rename_state", "screen": screenID, "name": old, "to": name])
            case .notNeeded(let name):
                try core.call(["cmd": "set_state", "screen": screenID, "name": name, "notNeeded": text,
                               "when": NSNull(), "announce": NSNull(), "focus": NSNull()])
            case .component: break
            }
        } catch {
            return error.localizedDescription
        }
        reload()
        switch sheet {
        case .new: state = name
        case .rename:
            state = name
            announce("Renamed to \(stateTitle(name))", afterSheet: true)
        case .notNeeded(let name): announce("\(stateTitle(name)) is marked as not needed", afterSheet: true)
        case .component: break
        }
        return nil
    }
}

// MARK: - Choosing a state

/// The state shown, on glass beside the breakpoints.
struct StateBar: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        Menu { StateItems(model: model) } label: {
            HStack(spacing: 6) {
                Image(systemName: "square.stack.3d.down.right")
                Text(model.state.map(stateTitle) ?? "Normal").lineLimit(1)
                Image(systemName: "chevron.down").font(.ui(.caption2, upTo: barScale).weight(.semibold))
            }
            .font(.ui(upTo: barScale))
            .padding(.horizontal, 10)
            .frame(height: TextSize.scaled(28, upTo: barScale))
            .contentShape(.capsule)
        }
        .menuIndicator(.hidden)
        .buttonStyle(.plain)
        .fixedSize()
        .padding(4)
        .canvasBarGlass()
        .help("Choose the state of the screen to show and edit, such as empty or error")
        .accessibilityLabel("State")
        .accessibilityValue(model.state.map(stateTitle) ?? "Normal design")
    }
}

/// The states to choose from, and what can be done with the one shown. In the
/// bar's menu and in View > State.
struct StateItems: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        Picker("State", selection: Binding(get: { model.state }, set: { model.showState($0) })) {
            Text("Normal design").tag(String?.none)
            ForEach(model.stateNames, id: \.self) { Text(title($0)).tag(String?.some($0)) }
        }
        .pickerStyle(.inline)
        .labelsHidden()
        Divider()
        Button("New State…") { model.stateSheet = .new }
        if let state = model.state, let progress = model.progress(of: state) {
            let title = stateTitle(state)
            if progress != .notMentioned { Button("Rename \(title)…") { model.stateSheet = .rename(state) } }
            if progress == .described || progress == .notMentioned {
                Button("Mark \(title) as Not Needed…") { model.stateSheet = .notNeeded(state) }
            }
            if progress != .notMentioned {
                Button("Remove \(title) and Its Changes", role: .destructive) { model.removeState(state) }
            }
        }
    }

    private func title(_ name: String) -> String {
        if let shown = model.screenStates[name]?["screen"]?.string {
            return "\(stateTitle(name)) (opens \(model.project?.screen(shown)?.name ?? shown))"
        }
        return switch model.progress(of: name) {
        case .designed, nil: stateTitle(name)
        case .described, .notMentioned: "\(stateTitle(name)) (not designed)"
        case .notNeeded: "\(stateTitle(name)) (not needed)"
        }
    }
}

/// View > State, and its shortcuts.
struct StateCommands: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        Menu("State") { StateItems(model: model) }.disabled(model.reply == nil)
        Button("Next State") { model.stepState(forward: true) }
            .keyboardShortcut("]", modifiers: [.command, .control, .shift])
            .disabled(model.reply == nil)
        Button("Previous State") { model.stepState(forward: false) }
            .keyboardShortcut("[", modifiers: [.command, .control, .shift])
            .disabled(model.reply == nil)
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
        Form {
            Section {
                switch sheet {
                case .new:
                    TextField("Name", text: $name, prompt: Text("Save failed")).focused($focused)
                    TextField("When", text: $text, prompt: Text("Saving didn’t work"))
                case .component:
                    TextField("Name", text: $name, prompt: Text("Dragging")).focused($focused)
                    TextField("When", text: $text, prompt: Text("Someone is moving it"))
                case .rename:
                    TextField("Name", text: $name).focused($focused)
                case .notNeeded:
                    TextField("Why", text: $text, prompt: Text("There is always something to show")).focused($focused)
                }
                if taken { Text("There is already a state with this name.").font(.ui(.caption1)).foregroundStyle(.red) }
                if let failure { Text(failure).font(.ui(.caption1)).foregroundStyle(.red).fixedSize(horizontal: false, vertical: true) }
            } header: {
                Text(title)
            } footer: {
                Text(about).foregroundStyle(.secondary)
            }
        }
        .formStyle(.grouped)
        .followsTextSize()
        .frame(width: TextSize.panel(400, growth: 0.6))
        .sheetName(title)
        .toolbar {
            ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() }.sizedButtons() }
            ToolbarItem(placement: .confirmationAction) {
                Button([.new, .component].contains(sheet) ? "Create" : "Save", action: finish).sizedButtons(prominent: true).disabled(!ready)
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
                CommitField(title: "Not needed", value: says?["notNeeded"]?.string ?? "", wraps: true) {
                    $0.isEmpty ? false : model.describeState(state, ["notNeeded": $0])
                }
                Button("Design It After All") { model.removeState(state) }
                    .sizedButtons()
                    .help("Take away the reason, so that the state can be designed")
            } else {
                Label(progress == .designed
                    ? "Changes here show only in this state, at every width."
                    : "This looks like the normal design until you change something. Changes here show only in this state.",
                      systemImage: "square.stack.3d.down.right")
                    .foregroundStyle(.secondary)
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
        CommitField(title: title, value: says?[key]?.string ?? "", prompt: prompt, wraps: true) {
            model.describeState(state, [key: $0.isEmpty ? NSNull() : $0 as Any])
        }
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
        if let node = model.selection, let fields = model.reply?.overrides[node]?.object, !fields.isEmpty {
            LabeledContent("Changed here", value: fields.keys.sorted()
                .map { $0 == "childOrder" ? "layer order" : $0 }.joined(separator: ", "))
            Button("Reset Layer to Normal Design") { model.resetOverrides(on: node) }
                .sizedButtons()
                .help("Remove this state’s changes to the layer")
        }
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

/// What a layer does when it is used, and the way to what it opens.
struct BehaviorSection: View {
    @ObservedObject var model: DocumentModel
    let node: String

    private func does(_ id: String) -> [String: JSONValue] {
        // Ids can have dots in them, which a path would split.
        model.reply?.document["behavior"]?["layers"]?.object?[id]?.object ?? [:]
    }

    /// Layers inside an instance that do something of their own.
    private var inside: [String] {
        (model.reply?.document["behavior"]?["layers"]?.object ?? [:]).keys.filter { $0.hasPrefix(node + "/") }.sorted()
    }

    var body: some View {
        let does = does(node)
        Section("Behavior") {
            text("When used", "action", does, prompt: "What happens, in words")
            screens(does["goesTo"]?.string ?? "")
            states(does["shows"]?.string ?? "")
            TextList(title: "Rule", prompt: "What input it takes", items: does["rules"]?.array?.compactMap(\.string) ?? []) {
                model.setBehavior("rules", $0.isEmpty ? nil : $0, of: node)
            }
            text("Notes", "notes", does, prompt: "Anything else, such as what moves")
            ForEach(inside, id: \.self) { id in insideRow(id) }
        }
    }

    private func text(_ title: String, _ field: String, _ does: [String: JSONValue], prompt: String) -> some View {
        CommitField(title: title, value: does[field]?.string ?? "", prompt: prompt, wraps: true) {
            model.setBehavior(field, $0.isEmpty ? nil : $0, of: node)
        }
    }

    @ViewBuilder private func screens(_ current: String) -> some View {
        let name = { (id: String) in model.project?.screen(id)?.name ?? id }
        SizedPicker("Opens screen", selection: Binding(
            get: { current }, set: { model.setBehavior("goesTo", $0.isEmpty ? nil : $0, of: node) }),
            value: current.isEmpty ? "None" : name(current)) {
            Text("None").tag("")
            Divider()
            ForEach(model.project?.allScreens ?? []) { Text($0.name).tag($0.id) }
        }
        if !current.isEmpty { open(screen: current) }
    }

    @ViewBuilder private func states(_ current: String) -> some View {
        SizedPicker("Shows state", selection: Binding(
            get: { current }, set: { model.setBehavior("shows", $0.isEmpty ? nil : $0, of: node) }),
            value: current.isEmpty ? "None" : title(current)) {
            Text("None").tag("")
            Text("Normal design").tag("default")
            Divider()
            // Only those the screen has can be shown.
            ForEach(model.stateNames.filter { [.designed, .described].contains(model.progress(of: $0)) }, id: \.self) {
                Text(stateTitle($0)).tag($0)
            }
        }
        if !current.isEmpty { show(state: current) }
    }

    private func title(_ state: String) -> String { state == "default" ? "Normal design" : stateTitle(state) }

    private func open(screen: String) -> some View {
        Button("Open \(model.project?.screen(screen)?.name ?? screen)") { model.screenID = screen }
            .sizedButtons()
            .disabled(model.project?.screen(screen) == nil)
    }

    private func show(state: String) -> some View {
        Button("Show \(title(state))") { model.showState(state == "default" ? nil : state) }.sizedButtons()
    }

    @ViewBuilder private func insideRow(_ id: String) -> some View {
        let does = does(id)
        LabeledContent(String(id.dropFirst(node.count + 1)), value: does["action"]?.string ?? "")
        if let screen = does["goesTo"]?.string { open(screen: screen) }
        if let state = does["shows"]?.string { show(state: state) }
    }
}

/// A few short texts, each a field of its own. Clearing one takes it away.
struct TextList: View {
    let title: String
    let prompt: String
    let items: [String]
    let commit: ([String]) -> Bool

    var body: some View {
        ForEach(Array(items.enumerated()), id: \.offset) { i, item in
            CommitField(title: "\(title) \(i + 1)", value: item, wraps: true) { text in
                var new = items
                guard new.indices.contains(i) else { return false }
                if text.isEmpty { new.remove(at: i) } else { new[i] = text }
                return commit(new)
            }
        }
        // A new one starts empty again after each is added.
        CommitField(title: "New \(title.lowercased())", value: "", prompt: prompt, wraps: true) { text in
            text.isEmpty ? true : commit(items + [text])
        }
        .id(items.count)
    }
}
