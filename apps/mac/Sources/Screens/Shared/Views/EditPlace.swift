import SwiftUI

// Where changes go, when that isn't the whole design: to the state shown, or
// to a breakpoint and up.

/// Says where changes go.
struct EditPlaceNote: View {
    @ObservedObject var model: DocumentModel

    private var words: String? {
        if model.state != nil {
            return model.stateIsDesigned
                ? "Changes here show only in this state, at every width."
                : "This looks like the normal design until you change something. Changes here show only in this state."
        }
        guard let breakpoint = model.breakpoint else { return nil }
        let from = model.systemBreakpoints.first { $0.name == breakpoint }?.minWidth ?? 0
        return "Changes here apply from \(formatted(from)) points wide and up, and leave narrower layouts alone."
    }

    var body: some View {
        if let words {
            #if os(macOS)
            Label(words, systemImage: model.state == nil ? "rectangle.split.3x1" : "square.stack.3d.down.right")
                .foregroundStyle(.secondary)
            #else
            Text(words)
            #endif
        }
    }
}

/// Takes away what the state or breakpoint shown changes on the selected layer,
/// when it changes anything. On the Mac it also says what that is.
struct ResetLayer: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        if let node = model.selection, let fields = model.reply?.overrides[node]?.object, !fields.isEmpty {
            #if os(macOS)
            LabeledContent("Changed here", value: fields.keys.sorted()
                .map { $0 == "childOrder" ? "layer order" : $0 }.joined(separator: ", "))
            #endif
            Button(model.state == nil ? "Reset Layer to Narrower Layout" : "Reset Layer to Normal Design") { model.resetOverrides(on: node) }
                #if os(macOS)
                .sizedButtons()
                .help("Remove this \(model.state == nil ? "breakpoint" : "state")’s changes to the layer")
                #endif
        }
    }
}
