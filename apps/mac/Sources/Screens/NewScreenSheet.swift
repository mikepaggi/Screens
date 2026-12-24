import SwiftUI

/// A template a new screen can start from, from the core's `templates`.
struct TemplateInfo: Decodable, Identifiable, Hashable {
    let id: String
    let name: String
    let description: String?
    let width: Double
    let height: Double
}

private struct TemplatesReply: Decodable { let templates: [TemplateInfo] }

/// A size a new screen can be made for.
struct ScreenType: Identifiable, Hashable {
    let name: String
    let width: Double
    let height: Double
    var id: String { name }

    static let devices = [
        ScreenType(name: "Phone", width: 390, height: 844),
        ScreenType(name: "Tablet", width: 820, height: 1180),
        ScreenType(name: "Desktop", width: 1440, height: 1024),
    ]
}

extension DocumentModel {
    var templates: [TemplateInfo] {
        (try? core?.call(["cmd": "templates"], as: TemplatesReply.self))?.templates ?? []
    }

    /// Makes a screen from a template and opens it. Returns whether it was made.
    @discardableResult
    func newScreen(id: String, name: String, template: String, size: ScreenType) -> Bool {
        guard let core else { return false }
        do {
            try core.call(["cmd": "new_screen", "id": id, "name": name, "template": template,
                           "width": size.width, "height": size.height])
            refreshProject()
            screenID = id
            announce("Created \(name)", afterSheet: true)
            return true
        } catch {
            report(error, "Couldn’t create the screen")
            return false
        }
    }
}

/// File > New Screen (Cmd-N): a name, the size it is designed for, and a
/// template to start from.
struct NewScreenSheet: View {
    @ObservedObject var model: DocumentModel
    @Environment(\.dismiss) private var dismiss
    @State private var name = ""
    @State private var typeName = ScreenType.devices[0].name
    @State private var template = "blank"
    @State private var templates: [TemplateInfo] = []
    @FocusState private var focused: Bool

    /// Phone, tablet and desktop, then each breakpoint of the design system
    /// at its minimum width.
    private var types: [ScreenType] {
        let breakpoints = model.systemBreakpoints.filter { bp in
            !ScreenType.devices.contains { $0.width == bp.minWidth }
        }
        return ScreenType.devices + breakpoints.map {
            ScreenType(name: "\($0.name) breakpoint", width: $0.minWidth, height: $0.minWidth >= 1024 ? 1024 : 1180)
        }
    }

    private func title(_ t: ScreenType) -> String { "\(t.name), \(formatted(t.width)) × \(formatted(t.height))" }

    private var id: String {
        let slug = name.lowercased().map { $0.isLetter || $0.isNumber ? String($0) : "-" }.joined()
            .split(separator: "-").joined(separator: "-")
        return slug.isEmpty ? "screen" : slug
    }

    private var taken: Bool { model.project?.screen(id) != nil }

    var body: some View {
        Form {
            Section("New Screen") {
                TextField("Name", text: $name, prompt: Text("Checkout"))
                    .focused($focused)
                LabeledContent("File", value: "screens/\(id).json")
                    .foregroundStyle(taken ? .red : .secondary)
                    .accessibilityValue(taken ? "screens/\(id).json, already exists" : "screens/\(id).json")
                if taken {
                    Text("A screen with this name already exists.").font(.ui(.caption1)).foregroundStyle(.red)
                }
                SizedPicker("Screen type", selection: $typeName, value: types.first { $0.name == typeName }.map(title) ?? typeName) {
                    ForEach(types) { t in
                        Text(title(t)).tag(t.name)
                    }
                }
            }
            Section("Template") {
                Picker("Template", selection: $template) {
                    ForEach(templates) { t in
                        VStack(alignment: .leading) {
                            Text(t.name)
                            if let d = t.description { Text(d).font(.ui(.caption1)).foregroundStyle(.secondary) }
                        }
                        .tag(t.id)
                    }
                }
                .pickerStyle(.radioGroup)
                .labelsHidden()
                .accessibilityLabel("Template")
            }
        }
        .formStyle(.grouped)
        .sheetName("New Screen")
        .followsTextSize()
        .frame(width: TextSize.panel(420, growth: 0.6))
        .toolbar {
            ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() }.sizedButtons() }
            ToolbarItem(placement: .confirmationAction) {
                Button("Create", action: create).sizedButtons(prominent: true).disabled(name.isEmpty || taken)
            }
        }
        .onAppear {
            templates = model.templates
            focused = true
        }
    }

    private func create() {
        let size = types.first { $0.name == typeName } ?? ScreenType.devices[0]
        if model.newScreen(id: id, name: name, template: template, size: size) { dismiss() }
    }
}
