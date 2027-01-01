import SwiftUI

/// Names a new token or string for a value and saves it, inside a popover or, on
/// iPad, the page that tokens are chosen on.
/// Return or the button saves; the reason shows below when the core refuses.
struct NewNameField: View {
    let title: String
    /// What is made: "token" or "string".
    let kind: String
    let prompt: String
    let hint: String
    let help: String
    /// A starting name, such as `color.surface.new`.
    let suggested: String
    /// Saves it; returns why it failed.
    let create: (String) -> String?
    /// Called after it is saved, to close what it is in.
    let done: () -> Void

    @State private var name = ""
    @State private var problem: String?

    var body: some View {
        #if os(macOS)
        VStack(alignment: .leading, spacing: 6) {
            heading.font(.ui(.caption1))
            HStack {
                field
                    .labelsHidden()
                    .textFieldStyle(.roundedBorder)
                Button("Create", action: save)
                    .sizedButtons()
                    .disabled(isBlank)
                    .help(help)
            }
            if let problem {
                Label(problem, systemImage: "exclamationmark.triangle")
                    .font(.ui(.caption1))
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityLabel("\(kind.capitalized) not created: \(problem)")
            }
        }
        #else
        // Each is a row of its own in a list.
        heading.font(.ui(.subheadline))
        field
            .autocorrectionDisabled()
            .textInputAutocapitalization(.never)
            .keyboardType(.asciiCapable)
            .submitLabel(.done)
            .frame(minHeight: 32)
        Button("Create \(kind.capitalized)", action: save)
            .disabled(isBlank)
            .accessibilityHint(help)
        if let problem { Text(problem).font(.ui(.subheadline)).foregroundStyle(.secondary) }
        #endif
    }

    private var heading: some View {
        Text("Save as \(kind)").foregroundStyle(.secondary).accessibilityAddTraits(.isHeader)
    }

    private var field: some View {
        TextField("\(kind.capitalized) name", text: $name, prompt: Text(prompt))
            .font(.ui(.body).monospaced())
            .accessibilityLabel("New \(kind) name for \(title)")
            .accessibilityHint(hint)
            .onAppear { name = suggested }
            .onChange(of: name) { problem = nil }
            .onSubmit(save)
    }

    private var isBlank: Bool { name.trimmingCharacters(in: .whitespaces).isEmpty }

    private func save() {
        let path = name.trimmingCharacters(in: .whitespaces)
        guard !path.isEmpty else { return }
        if let reason = create(path) {
            problem = reason
            Host.announce("\(kind.capitalized) not created. \(reason)", priority: .high, follows: false, afterSheet: false, movesFocus: false)
        } else {
            done()
        }
    }
}
