import SwiftUI

/// Layer > Create Component (Option-Cmd-K): names the new component.
struct CreateComponentSheet: View {
    @ObservedObject var model: DocumentModel
    /// The layer it is made from.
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
        FormSheet(title: "Create Component", action: "Create", isReady: !name.isEmpty && !taken, width: 380, save: create) {
            Section {
                NamedField("Name") {
                    TextField("Name", text: $name)
                        .focused($focused)
                }
                LabeledContent("File", value: "components/\(componentID).json")
                    .foregroundStyle(fileColor)
                    .accessibilityValue(taken ? "components/\(componentID).json, already exists" : "components/\(componentID).json")
                if taken {
                    SheetProblem("A component with this name already exists.")
                }
            } header: {
                SheetHeading("Create Component")
            } footer: {
                Text("The layer is replaced by an instance. Each text inside becomes a property that instances can change.")
                    #if os(macOS)
                    // iPadOS makes it lighter by itself, and this would do it twice.
                    .foregroundStyle(.secondary)
                    #endif
            }
        }
        .onAppear {
            name = model.sources[id]?["name"]?.string ?? model.reply?.screen.node(id)?.displayName ?? ""
            focused = true
        }
    }

    private var fileColor: Color {
        #if os(macOS)
        taken ? .red : .secondary
        #else
        .secondary
        #endif
    }

    private func create() {
        if model.createComponent(from: id, componentID: componentID, name: name) { dismiss() }
    }
}
