import SwiftUI

/// File > New Screen (Cmd-N), and the iPad's Add menu: a name, the size it is designed for, and a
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
        FormSheet(title: "New Screen", action: "Create", isReady: !name.isEmpty && !taken, width: 420, save: create) {
            Section {
                NamedField("Name") {
                    TextField("Name", text: $name, prompt: Text("Checkout"))
                        .focused($focused)
                }
                LabeledContent("File", value: "screens/\(id).json")
                    .foregroundStyle(fileColor)
                    .accessibilityValue(taken ? "screens/\(id).json, already exists" : "screens/\(id).json")
                if taken {
                    SheetProblem("A screen with this name already exists.")
                }
                SizedPicker("Screen type", selection: $typeName, value: types.first { $0.name == typeName }.map(title) ?? typeName) {
                    ForEach(types) { t in
                        Text(title(t)).tag(t.name)
                    }
                }
            } header: {
                SheetHeading("New Screen")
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
                #if os(macOS)
                .pickerStyle(.radioGroup)
                .accessibilityLabel("Template")
                #else
                // A label here would replace each template's name.
                .pickerStyle(.inline)
                #endif
                .labelsHidden()
            }
        }
        .onAppear {
            templates = model.templates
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
        let size = types.first { $0.name == typeName } ?? ScreenType.devices[0]
        if model.newScreen(id: id, name: name, template: template, size: size) { dismiss() }
    }
}
