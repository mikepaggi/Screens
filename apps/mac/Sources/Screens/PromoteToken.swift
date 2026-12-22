import SwiftUI

extension DocumentModel {
    /// Turns a layer's raw color or size into a new design token and points
    /// the field at it, as one undo step over the screen and the token file.
    /// Returns why it failed, or nil once the token is saved.
    func promoteToToken(_ field: String, on node: String, token: String) -> String? {
        guard let core, let request = command("promote_to_token", ["node": node, "field": field, "token": token]) else {
            return "No screen is open"
        }
        do {
            try core.call(request)
            loadTokens()
            reload()
            announce("Created token \(token)")
            return nil
        } catch {
            reload()
            return error.localizedDescription
        }
    }
}

/// Names a new token for a raw value and saves it, inside the value picker.
/// Return or the button saves; the reason shows below when the core refuses.
struct PromoteTokenField: View {
    let title: String
    /// A starting name, such as `color.surface.new`.
    let suggested: String
    let promote: (String) -> String?
    /// Called after the token is saved, to close the picker.
    let done: () -> Void

    @State private var name = ""
    @State private var problem: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("Save as token").font(.ui(.caption1)).foregroundStyle(.secondary).accessibilityAddTraits(.isHeader)
            HStack {
                TextField("Token name", text: $name, prompt: Text("color.brand.primary"))
                    .labelsHidden()
                    .textFieldStyle(.roundedBorder)
                    .font(.ui(.body).monospaced())
                    .accessibilityLabel("New token name for \(title)")
                    .accessibilityHint("Dot-separated, such as color.brand.primary")
                    .onAppear { name = suggested }
                    .onChange(of: name) { problem = nil }
                    .onSubmit(save)
                Button("Create", action: save)
                    .sizedButtons()
                    .disabled(name.trimmingCharacters(in: .whitespaces).isEmpty)
                    .help("Add this value to the design system and use the token here")
            }
            if let problem {
                Label(problem, systemImage: "exclamationmark.triangle")
                    .font(.ui(.caption1))
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityLabel("Token not created: \(problem)")
            }
        }
    }

    private func save() {
        let path = name.trimmingCharacters(in: .whitespaces)
        guard !path.isEmpty else { return }
        if let reason = promote(path) {
            problem = reason
            NSAccessibility.post(
                element: NSApp.mainWindow as Any,
                notification: .announcementRequested,
                userInfo: [.announcement: "Token not created. \(reason)",
                           .priority: NSAccessibilityPriorityLevel.high.rawValue])
        } else {
            done()
        }
    }
}
