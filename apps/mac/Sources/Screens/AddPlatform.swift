import SwiftUI

/// What a platform would change in the project; `PlatformPlan` in the core.
struct PlatformPlan: Decodable {
    let label: String
    let changes: [Change]
    let notes: [String]
    let problems: [File]

    struct Change: Decodable, Identifiable {
        let id: String
        let message: String
        let included: Bool
    }

    /// The problems the changes bring to one screen or component.
    struct File: Decodable, Identifiable {
        let file: String
        let name: String
        let diagnostics: [Diagnostic]
        var id: String { file }
    }

    var included: [String] { changes.filter(\.included).map(\.id) }

    /// The plan in a sentence or two, for VoiceOver.
    var summary: String {
        guard !changes.isEmpty else { return nothing }
        let count = included.count
        let what = count == 1 ? "1 change" : "\(count) changes"
        return problems.isEmpty ? what : "\(what). New warnings in \(problems.map(\.name).formatted())"
    }

    var nothing: String { "Nothing needs to change for \(label)." }
}

/// A platform being added. The core works out the changes each time one is
/// left out or put back. Nothing is written before `add`.
@MainActor
final class AddPlatform: ObservableObject, Identifiable {
    @Published private(set) var platform: Platform?
    @Published private(set) var plan: PlatformPlan?
    private let model: DocumentModel

    init(_ model: DocumentModel) { self.model = model }

    func choose(_ new: Platform?) {
        guard let new, new != platform else { return }
        platform = new
        look()
    }

    func include(_ change: PlatformPlan.Change, _ on: Bool) {
        guard let plan else { return }
        look(changes: plan.changes.filter { $0.id == change.id ? on : $0.included }.map(\.id))
    }

    /// Shows what would change, with only the `changes` given, or all of them.
    private func look(changes: [String]? = nil) {
        guard let core = model.core, let platform else { return }
        do {
            let plan = try core.call(request("plan_platform", platform, changes), as: PlatformPlan.self)
            self.plan = plan
            model.announce(plan.summary)
        } catch {
            plan = nil
            model.report(error, "Couldn’t look at \(platform.label)")
        }
    }

    /// Makes the changes, as one undo step. Returns whether that worked.
    func add() -> Bool {
        guard let core = model.core, let platform, let plan else { return false }
        do {
            try core.call(request("add_platform", platform, plan.included))
            model.refreshProject()
            model.reload()
            model.announce("Added \(platform.label)", afterSheet: true)
            return true
        } catch {
            model.report(error, "Couldn’t add \(platform.label)")
            return false
        }
    }

    private func request(_ command: String, _ platform: Platform, _ changes: [String]?) -> [String: Any] {
        var request: [String: Any] = ["cmd": command, "platform": platform.rawValue]
        if let changes { request["changes"] = changes }
        return request
    }
}

/// File > Add Platform: choose one, look over what it changes in the design
/// system, and leave out any of it.
struct AddPlatformSheet: View {
    @ObservedObject var adding: AddPlatform
    @Environment(\.dismiss) private var dismiss
    @FocusState private var focused: Bool

    var body: some View {
        Form {
            Section {
                SizedPicker("Platform", selection: Binding(get: { adding.platform }, set: adding.choose), value: adding.platform?.label ?? "Choose…") {
                    if adding.platform == nil { Text("Choose…").tag(Platform?.none) }
                    ForEach(Platform.allCases) { Text($0.label).tag(Platform?.some($0)) }
                }
                .focused($focused)
            } header: {
                Text("Add Platform")
            } footer: {
                note("Adds the breakpoints and touch target size a platform needs. Your own values are never lowered or removed, and your screens don’t change.")
            }
            if let plan = adding.plan {
                Section("Changes") {
                    if plan.changes.isEmpty { Text(plan.nothing) }
                    ForEach(plan.changes) { change in
                        Toggle(change.message, isOn: Binding(get: { change.included }, set: { adding.include(change, $0) }))
                            .toggleStyle(.checkbox)
                    }
                    ForEach(plan.notes, id: \.self, content: note)
                }
                if !plan.problems.isEmpty {
                    Section {
                        ForEach(plan.problems) { file in
                            VStack(alignment: .leading, spacing: 4) {
                                Text(file.name).font(.ui(.body).weight(.semibold))
                                ForEach(file.diagnostics) { note(text($0)) }
                            }
                            .accessibilityElement(children: .combine)
                        }
                    } header: {
                        Text("New Warnings")
                    } footer: {
                        note("You can still add the platform, and fix these afterwards.")
                    }
                }
            }
        }
        .formStyle(.grouped)
        // As in New Project: Tab stays in the form until its end.
        .focusSection()
        .followsTextSize()
        .frame(width: TextSize.panel(480, growth: 0.6), height: adding.plan == nil ? nil : 420)
        .toolbar {
            ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() }.sizedButtons() }
            ToolbarItem(placement: .confirmationAction) {
                Button("Add") { if adding.add() { dismiss() } }.sizedButtons(prominent: true).disabled(adding.plan?.included.isEmpty != false)
            }
        }
        .onAppear { focused = true }
    }

    private func note(_ text: String) -> some View {
        Text(text).font(.ui(.callout)).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
    }

    /// A problem with the layer it is on and where it shows up.
    private func text(_ d: Diagnostic) -> String {
        let place = [d.node, d.breakpoint.map { "at \($0)" }].compactMap { $0 }.joined(separator: " ")
        return inModes(place.isEmpty ? d.message : "\(place): \(d.message)", d.modes)
    }
}
