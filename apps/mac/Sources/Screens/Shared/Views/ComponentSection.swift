import SwiftUI

/// A component's contract: its props and where it lives in code.
struct ComponentSection: View {
    @ObservedObject var model: DocumentModel
    let component: ProjectInfo.ComponentInfo

    #if os(macOS)
    private static let howToPlace = "To place it on a screen, choose it in Layer > Component Tool."
    /// Whether its states can only be looked at.
    private static let onlyLists = false
    #else
    private static let howToPlace = "To place it on a screen, choose it under Component in the tools over the canvas."
    private static let onlyLists = true
    #endif

    var body: some View {
        Section(component.name) {
            LabeledContent("File", value: component.file)
            if model.componentLook == nil {
                Text(Self.howToPlace)
                    .font(.ui(.caption1)).foregroundStyle(.secondary)
            }
        }
        #if os(macOS)
        if !component.isShared { LookEditor(model: model, component: component).id(component.id) }
        #endif
        Section("Props") {
            let props = (component.props ?? [:]).sorted { $0.key < $1.key }
            if props.isEmpty { Text("None").foregroundStyle(.secondary) }
            ForEach(props, id: \.key) { name, prop in
                LabeledContent(name, value: prop.options.map { $0.joined(separator: " | ") } ?? prop.type)
            }
        }
        if Self.onlyLists || component.isShared, let states = component.states, !states.isEmpty {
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
