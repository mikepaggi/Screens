import SwiftUI

/// How the core labels the look of a component in one variant or state.
func lookTitle(_ label: String?) -> String {
    guard let label else { return "Default" }
    if label.hasPrefix("state:") { return componentStateTitle(String(label.dropFirst(6))) }
    return label.replacingOccurrences(of: "=", with: ": ")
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

// MARK: - The inspector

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
