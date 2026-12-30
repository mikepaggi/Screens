import SwiftUI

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
