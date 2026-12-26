import SwiftUI

extension DocumentModel {
    /// Turns a layer into a new component, with an instance in its place.
    /// Texts inside become props. Returns whether it was made.
    @discardableResult
    func createComponent(from id: String, componentID: String, name: String) -> Bool {
        guard let core, var request = command("create_component", ["node": id, "id": componentID, "name": name]) else {
            return false
        }
        // Every state shares the layers.
        request["state"] = nil
        do {
            try core.call(request)
            refreshProject()
            reload()
            selection = id
            announce("Created component \(name)", afterSheet: true)
            return true
        } catch {
            report(error, "Couldn’t create the component")
            return false
        }
    }
}

/// Layer > Create Component (Option-Cmd-K): names the new component.
struct CreateComponentSheet: View {
    @ObservedObject var model: DocumentModel
    let id: String
    @State private var name = ""
    @FocusState private var focused: Bool
    @Environment(\.dismiss) private var dismiss

    private var componentID: String {
        let slug = name.lowercased().map { $0.isLetter || $0.isNumber ? String($0) : "-" }.joined()
            .split(separator: "-").joined(separator: "-")
        return slug.isEmpty ? "component" : slug
    }

    private var taken: Bool { model.project?.components.contains { $0.id == componentID } == true }

    var body: some View {
        Form {
            Section {
                TextField("Name", text: $name)
                    .focused($focused)
                LabeledContent("File", value: "components/\(componentID).json")
                    .foregroundStyle(taken ? .red : .secondary)
                    .accessibilityValue(taken ? "components/\(componentID).json, already exists" : "components/\(componentID).json")
                if taken {
                    Text("A component with this name already exists.").font(.ui(.caption1)).foregroundStyle(.red)
                }
            } header: {
                Text("Create Component")
            } footer: {
                Text("The layer is replaced by an instance. Each text inside becomes a property that instances can change.")
                    .foregroundStyle(.secondary)
            }
        }
        .formStyle(.grouped)
        .followsTextSize()
        .frame(width: TextSize.panel(380, growth: 0.6))
        .toolbar {
            ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() }.sizedButtons() }
            ToolbarItem(placement: .confirmationAction) {
                Button("Create", action: create).sizedButtons(prominent: true).disabled(name.isEmpty || taken)
            }
        }
        .onAppear {
            name = model.sources[id]?["name"]?.string ?? model.reply?.screen.node(id)?.displayName ?? ""
            focused = true
        }
    }

    private func create() {
        if model.createComponent(from: id, componentID: componentID, name: name) { dismiss() }
    }
}
