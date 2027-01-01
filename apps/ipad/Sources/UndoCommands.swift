import SwiftUI

/// Undo and Redo for the design, in the More menu.
struct UndoButtons: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        Button("Undo", systemImage: "arrow.uturn.backward") { model.step(redo: false) }
            .disabled(!model.history.undo)
        Button("Redo", systemImage: "arrow.uturn.forward") { model.step(redo: true) }
            .disabled(!model.history.redo)
    }
}

/// The same over the canvas or the inspector. In the toolbar of an upright iPad they would leave
/// no room for the line that says how the design is shown.
struct UndoBar: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        HStack(spacing: 0) {
            Group { UndoButtons(model: model) }
                .labelStyle(BarLabel())
        }
        .foregroundStyle(.primary)
        .padding(.horizontal, 6)
        .glassEffect(.regular, in: .capsule)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Undo and redo")
    }

    private struct BarLabel: LabelStyle {
        @Environment(\.isEnabled) private var enabled
        func makeBody(configuration: Configuration) -> some View {
            // Keeps the name for VoiceOver, which only the icon would lose.
            Label(configuration).labelStyle(.iconOnly).opacity(enabled ? 1 : 0.4).frame(minWidth: 44, minHeight: 44).contentShape(.rect)
        }
    }
}

/// The same in the Edit menu. While text is being typed, they belong to it.
struct UndoCommands: View {
    let model: DocumentModel

    var body: some View {
        Button("Undo") { step(redo: false) }.keyboardShortcut("z")
        Button("Redo") { step(redo: true) }.keyboardShortcut("z", modifiers: [.command, .shift])
    }

    private func step(redo: Bool) {
        if let text = UIResponder.current as? UITextInput & UIResponder, let manager = text.undoManager,
           redo ? manager.canRedo : manager.canUndo {
            if redo { manager.redo() } else { manager.undo() }
        } else {
            model.step(redo: redo)
        }
    }
}

private extension DocumentModel {
    /// Undoes or redoes a change to the design, and says why when it can't.
    func step(redo: Bool) {
        // What is being typed is a change too, saved once its field lets go.
        UIResponder.finishTyping()
        DispatchQueue.main.async { [self] in
            guard redo ? history.redo : history.undo else { return }
            guard let problem = redo ? self.redo() : undo() else { return }
            errorTitle = redo ? "Couldn’t Redo" : "Couldn’t Undo"
            errorMessage = problem.capitalizedFirst + "."
            reload()
        }
    }
}

extension UIResponder {
    private static weak var found: UIResponder?

    /// What has the keyboard.
    static var current: UIResponder? {
        found = nil
        UIApplication.shared.sendAction(#selector(noteFirst), to: nil, from: nil, for: nil)
        return found
    }

    /// Has a field that is being typed in save. That takes until the next turn of the run loop.
    static func finishTyping() {
        if let text = current as? UITextInput & UIResponder { text.resignFirstResponder() }
    }

    @objc private func noteFirst() { UIResponder.found = self }
}
