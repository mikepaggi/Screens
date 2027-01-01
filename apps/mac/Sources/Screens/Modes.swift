import SwiftUI

// Token modes, such as light and dark or compact and comfortable. Which ones
// the canvas shows is the designer's view, chosen once for the whole project
// on the Design tab and kept by the app, never in a file: people using the
// product pick their own, as they set light or dark on their Mac. Setting a
// mode on a layer is an edit, in the inspector.

// MARK: - Viewing

/// The language and modes every screen of the project is shown in, on the Design tab
/// when nothing is selected. Kept by the app for this project, not saved in
/// the design: light, dark or compact is up to the people using the product.
struct ViewModesSection: View {
    @ObservedObject var model: DocumentModel

    /// What is chosen, by its name in the list.
    private func shown(_ c: TokenCollection) -> String { model.modeChoiceTitle(model.viewChoices[c.name], c) }

    var body: some View {
        if model.project != nil {
            Section {
                LanguageRow(model: model)
                Toggle("Text boxes", isOn: Binding(get: { model.showTextBoxes }, set: { model.setTextBoxes($0) }))
                    .help("Outline every text’s box, and mark text that doesn’t fit (⇧⌘T)")
                    .accessibilityHint("Changes only what you see. Nothing is saved in the design.")
                ForEach(model.collections) { c in
                    SizedPicker(c.title, selection: Binding(
                        get: { model.viewChoices[c.name] ?? "" },
                        set: { model.setViewMode($0.isEmpty ? nil : $0, of: c.name) }), value: shown(c)) {
                        if model.followsSystem(c) { Text(model.modeChoiceTitle(systemModeChoice, c)).tag(systemModeChoice) }
                        Text(model.modeChoiceTitle(nil, c)).tag("")
                        Divider()
                        ForEach(c.modes, id: \.self) { Text(modeTitle($0)).tag($0) }
                    }
                    .help(c.description ?? "The \(c.title.lowercased()) every screen is shown in")
                    .accessibilityHint("Changes only what you see. Nothing is saved in the design.")
                    // Older files may set one on the screen, which the view wins over.
                    if let saved = model.ownMode(of: c.name, on: nil) {
                        HStack {
                            Text("This screen’s file sets \(modeTitle(saved)).")
                                .font(.ui(.caption1))
                                .foregroundStyle(.secondary)
                            Spacer()
                            Button("Remove") { model.setMode(nil, of: c, on: nil) }
                                .controlSize(TextSize.control(.small))
                                .sizedButtons()
                                .help("Leave the \(c.title.lowercased()) to the people using the product")
                        }
                    }
                }
            } header: {
                Text("View")
            } footer: {
                Text("How you see every screen in this project. Not saved in the design: people using the product choose these, as they choose a language and light or dark on their Mac. Agents work in the defaults.")
                    .foregroundStyle(.secondary)
            }
        }
    }
}
