import SwiftUI

// The string behind a text, in the inspectors of both apps. `TextRow.swift` has
// the field that changes its words.

/// A button for the string behind a text, or to make one of plain text.
struct StringButton: View {
    let title: String
    @ObservedObject var model: DocumentModel
    let target: EditableText
    #if os(macOS)
    @State private var open = false
    #else
    @Environment(\.fieldMover) private var fieldMover
    #endif

    var body: some View {
        if target.string != nil || (target.isOwn && !target.value.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty) {
            Button(action: show) {
                Image(systemName: target.string == nil ? "character.bubble" : "character.bubble.fill")
                    #if !os(macOS)
                    .frame(minWidth: 44, minHeight: 44, alignment: .trailing)
                    .contentShape(Rectangle())
                    #endif
            }
            .buttonStyle(.borderless)
            .help(target.string.map { "String \($0.id)" } ?? "Make this a string, so it can be translated")
            .accessibilityLabel(target.string == nil ? "Make string from \(title)" : "String of \(title)")
            #if os(macOS)
            .popover(isPresented: $open) { StringPanel(title: title, model: model, target: target, open: $open) }
            #endif
        }
    }

    private func show() {
        #if os(macOS)
        open = true
        #else
        // Words half typed are saved first. Saved later, they would be put over
        // the reference to a string made meanwhile.
        fieldMover?.leave()
        // The window shows the sheet, as the keyboard would leave a popover too
        // little room. One on this row starts again when a refused name reloads
        // the project, and loses the name and the reason.
        DispatchQueue.main.async { model.stringSheet = model.editableText(target.field, of: target.node) }
        #endif
    }
}

private let aboutPlainText = "Plain text can’t be translated. The string stays in the project."
private let aboutStrings = "Strings can be translated, and used in more than one place."

#if os(macOS)
/// The string behind a text, or a name for a new one.
private struct StringPanel: View {
    let title: String
    @ObservedObject var model: DocumentModel
    let target: EditableText
    @Binding var open: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if let string = target.string {
                VStack(alignment: .leading, spacing: 4) {
                    Text("String").font(.ui(.caption1)).foregroundStyle(.secondary).accessibilityAddTraits(.isHeader)
                    Text(string.id).font(.ui(.body).monospaced()).textSelection(.enabled)
                }
                if target.locale != nil {
                    VStack(alignment: .leading, spacing: 4) {
                        Text(model.sourceLanguage).font(.ui(.caption1)).foregroundStyle(.secondary)
                        Text(string.text).textSelection(.enabled)
                    }
                }
                if let about = string.description { Text(about).foregroundStyle(.secondary) }
                Button("Use Plain Text Here") { usePlainText(string) }
                    .sizedButtons()
                Text(aboutPlainText)
                    .font(.ui(.caption1)).foregroundStyle(.secondary)
            } else {
                NewNameField(title: title, kind: "string", prompt: "settings_title",
                             hint: "Letters, digits and underscores, such as settings_title",
                             help: "Keep these words in the language file and refer to them here",
                             suggested: model.suggestedStringID(for: target.value),
                             create: { model.makeString(target, id: $0) }) { open = false }
                Text(aboutStrings)
                    .font(.ui(.caption1)).foregroundStyle(.secondary)
            }
        }
        // The inspector's form aligns its values to the right.
        .multilineTextAlignment(.leading)
        .fixedSize(horizontal: false, vertical: true)
        .padding(12)
        .followsTextSize()
        .frame(width: TextSize.panel(300, growth: 0.6), alignment: .leading)
    }

    private func usePlainText(_ string: StringInfo) {
        open = false
        if model.set(target.field, string.text, on: target.node) { model.announce("Now plain text") }
    }
}
#else
/// The string behind a text, or a name for a new one.
struct StringSheet: View {
    @ObservedObject var model: DocumentModel
    let target: EditableText
    @State private var name: String
    @State private var problem: String?
    @Environment(\.dismiss) private var dismiss

    init(model: DocumentModel, target: EditableText) {
        self.model = model
        self.target = target
        _name = State(initialValue: target.string == nil ? model.suggestedStringID(for: target.value) : "")
    }

    var body: some View {
        if let string = target.string { about(string) } else { naming }
    }

    private func usePlainText(_ string: StringInfo) {
        dismiss()
        if model.set(target.field, string.text, on: target.node) { model.announce("Now plain text", afterSheet: true) }
    }

    private func about(_ string: StringInfo) -> some View {
        NavigationStack {
            Form {
                Section {
                    // Wrapped, it would get a hyphen that isn't in the name.
                    Text(string.id).font(.ui(.body).monospaced()).textSelection(.enabled)
                        .typesettingLanguage(.init(identifier: "zxx"))
                    if let about = string.description { Text(about).foregroundStyle(.secondary) }
                }
                if target.locale != nil {
                    Section(model.sourceLanguage) { Text(string.text).textSelection(.enabled) }
                }
                Section {
                    Button("Use Plain Text Here") { usePlainText(string) }
                } footer: {
                    Text(aboutPlainText)
                }
            }
            .navigationTitle("String")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } } }
        }
    }

    private var trimmed: String { name.trimmingCharacters(in: .whitespaces) }

    private var naming: some View {
        FormSheet(title: "Make a String", action: "Create", isReady: !trimmed.isEmpty, width: 300, save: create) {
            Section {
                Text(target.value)
                NamedField("String name") {
                    TextField("String name", text: $name, prompt: Text("settings_title"))
                        .font(.ui(.body).monospaced())
                        .autocorrectionDisabled()
                        .textInputAutocapitalization(.never)
                        .keyboardType(.asciiCapable)
                        .submitLabel(.done)
                        .accessibilityHint("Letters, digits and underscores, such as settings_title")
                        .onChange(of: name) { problem = nil }
                        .onSubmit(create)
                }
                if let problem { SheetProblem(problem).accessibilityLabel("String not created: \(problem)") }
            } footer: {
                Text(aboutStrings)
            }
        }
    }

    private func create() {
        guard !trimmed.isEmpty else { return }
        if let reason = model.makeString(target, id: trimmed, fromSheet: true) {
            problem = reason
            model.announce("String not created. \(reason)")
        } else {
            dismiss()
        }
    }
}
#endif
