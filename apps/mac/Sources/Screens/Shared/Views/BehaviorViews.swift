import SwiftUI

// What a screen's layers do when they are used, in words, for the people and
// agents who build it.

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
        // On iPad, what was typed can be saved after another screen is open.
        let screen = model.screenID
        Section("Behavior") {
            text("When used", "action", does, prompt: "What happens, in words")
            screens(does["goesTo"]?.string ?? "")
            states(does["shows"]?.string ?? "")
            TextList(title: "Rule", prompt: "What input it takes", items: does["rules"]?.array?.compactMap(\.string) ?? [],
                     of: [screen, node]) { [model, node] in
                model.setBehavior("rules", $0.isEmpty ? nil : $0, of: node, in: screen)
            }
            text("Notes", "notes", does, prompt: "Anything else to know")
            ForEach(inside, id: \.self) { id in insideRow(id) }
            BehaviorRefusal(model: model, node: node)
        }
    }

    private func text(_ title: String, _ field: String, _ does: [String: JSONValue], prompt: String) -> some View {
        let screen = model.screenID
        return NamedField(title) {
            CommitField(title: title, value: does[field]?.string ?? "", prompt: prompt, wraps: true) { [model, node] in
                model.setBehavior(field, $0.isEmpty ? nil : $0, of: node, in: screen)
            }
        }
        .id([screen, node, field])
    }

    @ViewBuilder private func screens(_ current: String) -> some View {
        let all = model.project?.allScreens ?? []
        let name = { (id: String) in model.project?.screen(id)?.name ?? id }
        SizedPicker("Opens screen", selection: Binding(
            get: { current }, set: { model.setBehavior("goesTo", $0.isEmpty ? nil : $0, of: node) }),
            value: current.isEmpty ? "None" : name(current)) {
            Text("None").tag("")
            Divider()
            // One that was removed is still what it says.
            if !current.isEmpty, !all.contains(where: { $0.id == current }) { Text(current).tag(current) }
            ForEach(all) { Text($0.name).tag($0.id) }
        }
        if !current.isEmpty { open(screen: current) }
    }

    @ViewBuilder private func states(_ current: String) -> some View {
        // Only those the screen has can be shown.
        let all = model.stateNames.filter { [.designed, .described].contains(model.progress(of: $0)) }
        SizedPicker("Shows state", selection: Binding(
            get: { current }, set: { model.setBehavior("shows", $0.isEmpty ? nil : $0, of: node) }),
            value: current.isEmpty ? "None" : title(current)) {
            Text("None").tag("")
            Text("Normal design").tag("default")
            Divider()
            if !["", "default"].contains(current), !all.contains(current) { Text(title(current)).tag(current) }
            ForEach(all, id: \.self) { Text(stateTitle($0)).tag($0) }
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
        let does = does(id), name = String(id.dropFirst(node.count + 1))
        LabeledContent(name, value: does["action"]?.string ?? "")
        if let screen = does["goesTo"]?.string { open(screen: screen) }
        if let state = does["shows"]?.string { show(state: state) }
        ForEach(Array((does["rules"]?.array?.compactMap(\.string) ?? []).enumerated()), id: \.offset) { i, rule in
            LabeledContent("\(name), rule \(i + 1)", value: rule)
        }
        if let notes = does["notes"]?.string { LabeledContent("\(name), notes", value: notes) }
    }
}

/// Notes on how the whole screen behaves.
struct ScreenNotesSection: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        let screen = model.screenID
        Section("Behavior") {
            TextList(title: "Note", prompt: "How the screen behaves",
                     items: model.reply?.document["behavior"]?["notes"]?.array?.compactMap(\.string) ?? [], of: [screen]) { [model] in
                model.setScreenNotes($0, in: screen)
            }
            BehaviorRefusal(model: model, node: "")
        }
    }
}

/// Why a change to what something does was refused. The Mac's inspector says it
/// above, with those of the other fields.
private struct BehaviorRefusal: View {
    @ObservedObject var model: DocumentModel
    let node: String

    var body: some View {
        #if os(iOS)
        if let refusal = model.inspectorRefusal, refusal.node == node, refusal.field.hasPrefix("behavior.") { RefusalLabel(refusal: refusal) }
        #endif
    }
}

/// A few short texts, each a field of its own. Clearing one takes it away.
struct TextList: View {
    let title: String
    let prompt: String
    let items: [String]
    /// What they belong to. Another one gets fields of its own, so that text
    /// half typed for one is never saved to the next.
    let of: [String?]
    let commit: ([String]) -> Bool

    var body: some View {
        ForEach(Array(items.enumerated()), id: \.offset) { i, item in
            field("\(title) \(i + 1)", item, at: i) { text in
                var new = items
                guard new.indices.contains(i) else { return false }
                if text.isEmpty { new.remove(at: i) } else { new[i] = text }
                return commit(new)
            }
        }
        // A new one starts empty again after each is added.
        field("New \(title.lowercased())", "", prompt: prompt, at: items.count) { text in
            text.isEmpty ? true : commit(items + [text])
        }
    }

    private func field(_ title: String, _ value: String, prompt: String? = nil, at i: Int, commit: @escaping (String) -> Bool) -> some View {
        NamedField(title) { CommitField(title: title, value: value, prompt: prompt, wraps: true, commit: commit) }
            .id(of + [self.title, prompt == nil ? "\(i)" : "new \(i)"])
    }
}
