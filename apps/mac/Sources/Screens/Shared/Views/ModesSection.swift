import SwiftUI

/// The modes a frame or an instance uses. Unlike the view modes, these are
/// saved in the design, for parts that always look one way, such as a dark
/// player in a light app.
struct ModesSection<Below: View>: View {
    @ObservedObject var model: DocumentModel
    let node: String
    /// Shown below the modes, such as why a change was refused where the app says it there.
    @ViewBuilder var below: Below

    var body: some View {
        if !model.collections.isEmpty {
            Section {
                ForEach(model.collections) { c in
                    let choices = model.modeChoices(of: c, on: node)
                    SizedPicker(c.title, selection: Binding(
                        get: { model.modeHere(of: c.name, on: node) ?? "" },
                        set: { model.setMode($0.isEmpty ? nil : $0, of: c, on: node) }),
                        value: model.modeHere(of: c.name, on: node).map(modeTitle) ?? choices[0].name) {
                        Text(choices[0].name).tag("")
                        Divider()
                        ForEach(choices.dropFirst(), id: \.value) { Text($0.name).tag($0.value) }
                    }
                    .help(c.description ?? "The \(c.title.lowercased()) this uses")
                }
                below
            } header: {
                Text("Modes")
            } footer: {
                Text("Saved with the layer, for it and everything inside.")
                    #if os(macOS)
                    // iPadOS makes it lighter by itself, and this would do it twice.
                    .foregroundStyle(.secondary)
                    #endif
            }
        }
    }
}

extension ModesSection where Below == EmptyView {
    init(model: DocumentModel, node: String) { self.init(model: model, node: node) {} }
}
