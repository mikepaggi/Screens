import AppKit
import SwiftUI

// Token modes, such as light and dark or compact and comfortable. Which ones
// the canvas shows is the designer's view, chosen once for the whole project
// on the Design tab and kept by the app, never in a file: people using the
// product pick their own, as they set light or dark on their Mac. Setting a
// mode on a layer is an edit, in the inspector.

// MARK: - Setting

/// The modes a frame or an instance uses. Unlike the view modes, these are
/// saved in the design, for parts that always look one way, such as a dark
/// player in a light app.
struct ModesSection: View {
    @ObservedObject var model: DocumentModel
    let node: String?

    private var isInstance: Bool { node.flatMap { model.sources[$0]?["type"]?.string } == "instance" }

    var body: some View {
        if !model.collections.isEmpty {
            Section {
                ForEach(model.collections) { c in
                    SizedPicker(c.title, selection: Binding(
                        get: { model.modeHere(of: c.name, on: node) ?? "" },
                        set: { model.setMode($0.isEmpty ? nil : $0, of: c, on: node) }),
                        value: model.modeHere(of: c.name, on: node).map(modeTitle) ?? inherited(c)) {
                        Text(inherited(c)).tag("")
                        Divider()
                        ForEach(c.modes, id: \.self) { Text(modeTitle($0)).tag($0) }
                    }
                    .help(c.description ?? "The \(c.title.lowercased()) this uses")
                }
            } header: {
                Text("Modes")
            } footer: {
                Text(node == nil ? "Saved with the screen, for everything in it that doesn’t set its own."
                     : "Saved with the layer, for it and everything inside.")
                    .foregroundStyle(.secondary)
            }
        }
    }

    /// What leaving the mode unset gives.
    private func inherited(_ c: TokenCollection) -> String {
        if model.overriding, model.modeHere(of: c.name, on: node) == nil,
           let narrower = model.ownMode(of: c.name, on: node) {
            return "Same as \(model.state == nil ? "Narrower" : "Normal Design") (\(modeTitle(narrower)))"
        }
        // A component may set its own.
        if isInstance { return "Inherited" }
        return (node == nil ? "Default" : "Inherited") + " (\(modeTitle(model.inheritedMode(of: c, on: node))))"
    }
}

// MARK: - Viewing

/// The language and modes every screen of the project is shown in, on the Design tab
/// when nothing is selected. Kept by the app for this project, not saved in
/// the design: light, dark or compact is up to the people using the product.
struct ViewModesSection: View {
    @ObservedObject var model: DocumentModel

    /// What is chosen, by its name in the list.
    private func shown(_ c: TokenCollection) -> String { title(model.viewChoices[c.name], c) }

    private func title(_ choice: String?, _ c: TokenCollection) -> String {
        switch choice {
        case nil: "Default (\(modeTitle(c.default)))"
        case systemModeChoice?: "System (\(model.systemMode(of: c).map(modeTitle) ?? "None"))"
        case let mode?: modeTitle(mode)
        }
    }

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
                        if model.followsSystem(c) { Text(title(systemModeChoice, c)).tag(systemModeChoice) }
                        Text(title(nil, c)).tag("")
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
