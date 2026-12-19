import SwiftUI

/// Properties of the selection, the screen's checks, and what VoiceOver reads.
struct Inspector: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        Form {
            if let component = model.selectedComponent {
                ComponentSection(component: component)
            } else if let node = model.selectedNode {
                NodeSection(model: model, node: node)
            } else {
                Section("Selection") {
                    Text("Click a layer, or press Tab to move through layers in reading order.")
                        .foregroundStyle(.secondary)
                }
            }
            Section("Checks") {
                if let diags = model.reply?.diagnostics, !diags.isEmpty {
                    ForEach(diags) { d in
                        Button {
                            if let node = d.node { model.selection = node.components(separatedBy: "/").first }
                        } label: {
                            HStack(alignment: .firstTextBaseline) {
                                Image(systemName: d.isError ? "xmark.octagon.fill" : "exclamationmark.triangle.fill")
                                    .foregroundStyle(d.isError ? .red : .orange)
                                    .accessibilityLabel(d.isError ? "Error" : "Warning")
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(d.message)
                                    Text([d.code, d.node].compactMap { $0 }.joined(separator: " · "))
                                        .font(.caption).foregroundStyle(.secondary)
                                }
                            }
                        }
                        .buttonStyle(.plain)
                    }
                } else {
                    Label("No problems", systemImage: "checkmark.seal").foregroundStyle(.secondary)
                }
            }
            Section("VoiceOver reading order") {
                ForEach(Array((model.reply?.readingOrder ?? []).enumerated()), id: \.element.id) { i, e in
                    HStack(alignment: .firstTextBaseline) {
                        Text("\(i + 1).").monospacedDigit().foregroundStyle(.secondary)
                        Text(e.name.isEmpty ? "(no name)" : e.name)
                        Spacer()
                        Text(e.level.map { "\(e.role) \($0)" } ?? e.role).font(.caption).foregroundStyle(.secondary)
                    }
                    .accessibilityElement(children: .combine)
                }
            }
        }
        .formStyle(.grouped)
    }
}

private struct NodeSection: View {
    @ObservedObject var model: DocumentModel
    let node: DocNode
    @State private var text = ""
    @State private var label = ""
    @State private var fill = ""

    var body: some View {
        Section(node.displayName) {
            LabeledContent("Type", value: node.component.map { "Instance of \($0)" } ?? node.kind.capitalized)
            LabeledContent("Position", value: "\(fmt(node.rect.x)), \(fmt(node.rect.y))")
            LabeledContent("Size", value: "\(fmt(node.rect.w)) × \(fmt(node.rect.h))")
            if node.text != nil && node.component == nil {
                TextField("Text", text: $text)
                    .onSubmit { model.set("text", text) }
            }
            TextField("Fill token", text: $fill, prompt: Text("{color.surface.default}"))
                .onSubmit { model.set("fill", fill.isEmpty ? nil : fill) }
        }
        Section("Accessibility") {
            Picker("Role", selection: Binding(
                get: { node.a11y.role ?? "" },
                set: { model.set("a11y.role", $0.isEmpty ? nil : $0) }
            )) {
                Text("Automatic").tag("")
                ForEach(["button", "link", "heading", "image", "text", "textfield", "checkbox", "switch", "radio",
                         "slider", "tab", "list", "listitem", "navigation", "header", "main", "footer", "group", "none"],
                        id: \.self) { Text($0).tag($0) }
            }
            if node.a11y.role == "heading" {
                Stepper("Heading level \(node.a11y.level ?? 1)", value: Binding(
                    get: { node.a11y.level ?? 1 },
                    set: { model.set("a11y.level", $0) }
                ), in: 1...6)
            }
            TextField("Label", text: $label, prompt: Text("Read by VoiceOver"))
                .onSubmit { model.set("a11y.label", label.isEmpty ? nil : label) }
            Toggle("Decorative (hidden from VoiceOver)", isOn: Binding(
                get: { node.a11y.hidden ?? false },
                set: { model.set("a11y.hidden", $0 ? true : nil) }
            ))
        }
        .onAppear(perform: load)
        .onChange(of: node.id) { load() }
    }

    private func load() {
        text = node.text?.content ?? ""
        label = node.a11y.label ?? ""
        fill = ""
    }

    private func fmt(_ v: Double) -> String {
        v == v.rounded() ? String(Int(v)) : String(format: "%.1f", v)
    }
}

/// A component's contract: its props and where it lives in code.
private struct ComponentSection: View {
    let component: ProjectInfo.ComponentInfo

    var body: some View {
        Section(component.name) {
            LabeledContent("File", value: component.file)
            Text("Components open on the canvas in a later version. Place one on a screen as an instance.")
                .font(.caption).foregroundStyle(.secondary)
        }
        Section("Props") {
            let props = (component.props ?? [:]).sorted { $0.key < $1.key }
            if props.isEmpty { Text("None").foregroundStyle(.secondary) }
            ForEach(props, id: \.key) { name, prop in
                LabeledContent(name, value: prop.options.map { $0.joined(separator: " | ") } ?? prop.type)
            }
        }
        Section("Code") {
            let code = (component.code ?? [:]).sorted { $0.key < $1.key }
            if code.isEmpty { Text("No code linked").foregroundStyle(.secondary) }
            ForEach(code, id: \.key) { framework, binding in
                VStack(alignment: .leading, spacing: 2) {
                    Text("\(framework): \(binding.name)")
                    if let from = binding.import { Text("import from \(from)").font(.caption).foregroundStyle(.secondary) }
                    if let source = binding.source { Text(source).font(.caption).foregroundStyle(.secondary) }
                }
                .accessibilityElement(children: .combine)
            }
        }
    }
}
