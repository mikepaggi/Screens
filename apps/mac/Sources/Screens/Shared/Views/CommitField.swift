import SwiftUI

/// A text field that saves on Return and when it loses the keyboard, and
/// follows changes made elsewhere while it is not being edited. With `preview`,
/// the canvas shows what is typed right away (nil ends the preview), and it is
/// saved once, as one undo step. Escape puts the value back, and so does a save
/// that is refused.
struct CommitField: View {
    let title: String
    let value: String
    var prompt: String?
    var preview: ((String?) -> Void)?
    /// For sentences: the text goes on over more lines.
    var wraps = false
    /// Saves the text; false when it was not saved.
    let commit: (String) -> Bool

    @State private var draft = ""
    @State private var saved = ""
    @State private var previewing = false
    @FocusState private var focused: Bool
    #if os(iOS)
    @Environment(\.scenePhase) private var phase
    #endif

    var body: some View {
        TextField(title, text: $draft, prompt: prompt.map { Text($0) }, axis: wraps ? .vertical : .horizontal)
            .focused($focused)
            .onAppear { draft = value; saved = value }
            .onChange(of: value) { _, new in
                // While a change is being typed, keep it and what it replaces.
                guard !focused || draft == saved else { return }
                draft = new
                saved = new
            }
            .onChange(of: draft) { old, new in
                guard focused else { return }
                #if os(iOS)
                // Return only adds a line to a field that has several.
                if wraps, new.count == old.count + 1, new.filter(\.isNewline).count == old.filter(\.isNewline).count + 1 {
                    draft = old
                    focused = false
                    return
                }
                #endif
                guard let preview else { return }
                if new == saved {
                    endPreview()
                } else {
                    previewing = true
                    preview(new)
                }
            }
            .onSubmit(save)
            .onChange(of: focused) { _, now in if !now { save() } }
            .onDisappear(perform: save)
            #if os(macOS)
            .onExitCommand(perform: putBack)
            #else
            // Its title is only the placeholder here, so VoiceOver would read no name.
            .accessibilityLabel(title)
            .submitLabel(.done)
            .onKeyPress(.escape) {
                putBack()
                focused = false
                return .handled
            }
            // iPadOS can end the app without another word once it is away.
            .onChange(of: phase) { _, now in if now != .active { save() } }
            #endif
    }

    private func putBack() {
        draft = saved
        endPreview()
    }

    private func save() {
        guard draft != saved else {
            endPreview()
            return
        }
        saved = draft
        // The write replaces the preview.
        previewing = false
        if !commit(draft) {
            draft = value
            saved = value
        }
    }

    private func endPreview() {
        guard previewing else { return }
        previewing = false
        preview?(nil)
    }
}
