import SwiftUI

// Typing in a text on the canvas. What it edits is in `Shared/CanvasTypingModel.swift`.
//
// It starts with a double tap or click, Return, or Edit Text in a layer's menu. While it
// goes on, the bar over the canvas has what a keyboard on the screen has no keys for. One
// finger selects inside the text and moves the canvas everywhere else.

extension CanvasUIView {
    /// Opens an editor over the selected text.
    func startTyping() {
        guard editor == nil, allScreens == nil, model.tool == .select, let typing = model.typing() else { return }
        let target = typing.target, editor = CanvasTextEditor(typing)
        note = nil
        editor.onChange = { [weak self] draft in
            self?.model.preview(draft, in: target)
            self?.revealTyping()
        }
        editor.onSelect = { [weak self] in self?.typingChanged() }
        editor.onFinish = { [weak self] final in self?.stopTyping(final, target) }
        editor.onStyle = { [weak self] words, kind in
            guard let self else { return }
            // What was typed is saved first, so the words are in the text.
            finishTyping()
            guard let problem = model.addSpan(words.words, nth: words.nth, as: kind, to: target.node) else { return }
            note = "Not changed. \(problem)"
            model.announce("Not changed. \(problem)")
        }
        self.editor = editor
        addSubview(editor)
        holdStill()
        documentChanged()
        layoutIfNeeded()
        editor.becomeFirstResponder()
        editor.selectedRange = NSRange(location: 0, length: (editor.text as NSString).length)
        model.announce(typing.opening)
        typingChanged()
        revealTyping()
    }

    /// Saves what is being typed, as a tap elsewhere does.
    func finishTyping() { editor?.finish() }

    private func stopTyping(_ final: String?, _ target: EditableText) {
        editor?.removeFromSuperview()
        editor = nil
        if let final {
            model.clearRefusal()
            if model.save(final, to: target) {
                // A string is the same in every layout and state.
                if model.overriding, target.string == nil, target.place == model.editPlace { note = model.placed("Changed") }
            } else if let refusal = model.refusal {
                // The inspector says why too, but may be closed.
                model.errorTitle = refusal.title
                model.errorMessage = refusal.reasons.joined(separator: " ")
            }
        } else {
            model.endPreview()
        }
        // Unless a field was tapped, which has it now.
        if UIResponder.current == nil { becomeFirstResponder() }
        typingChanged()
        letFit()
        documentChanged()
    }

    /// Ends typing when the text isn't what is shown anymore, and starts it when a menu asked to.
    func followTyping() {
        if let typing = editor?.typing {
            let isShown = typing.target.place == model.editPlace && typing.node == model.selection && typing.locale == model.viewLocale
                && model.tool == .select && allScreens == nil && model.selectedNode != nil
            if !isShown { DispatchQueue.main.async { [weak self] in self?.finishTyping() } }
        } else if model.typingRequest != nil {
            DispatchQueue.main.async { [weak self] in
                guard let self, let wanted = model.typingRequest else { return }
                model.typingRequest = nil
                if wanted == model.selection { startTyping() }
            }
        }
    }

    /// Keeps the editor over its layer as the text grows or the canvas moves.
    func placeEditor() {
        guard let editor, let node = model.reply?.screen.node(editor.typing.node) else { return }
        editor.place(over: viewRect(node.rect.cgRect), wraps: node.text?.wrap ?? false, zoom: zoom)
    }

    /// Keeps what is typed above the keyboard: all of the text, or the cursor in a long one.
    func revealTyping() {
        DispatchQueue.main.async { [self] in
            guard let editor else { return }
            layoutIfNeeded()
            if editor.frame.height <= free.height, editor.frame.width <= free.width { return revealQuietly(editor.frame) }
            guard let end = editor.selectedTextRange?.end else { return }
            revealQuietly(convert(editor.caretRect(for: end), from: editor).insetBy(dx: -8, dy: -8))
        }
    }

    private func typingChanged() {
        onTypingChange?(editor.map { Typing(node: $0.typing.node, hasWords: $0.selectedWords != nil) })
    }
}

/// A text being typed in, for the bar over the canvas.
struct Typing: Equatable {
    let node: String
    /// Whether any words are selected, to style.
    let hasWords: Bool
}

/// What can be done while typing on the canvas, in place of the tools and zoom buttons.
struct TypingBar: View {
    @ObservedObject var model: DocumentModel
    let canvas: CanvasRef
    let typing: Typing
    /// Above the keyboard it is over the design, which can be white while the app is dark.
    private let glass = Glass.regular.tint(Color(.systemBackground).opacity(0.8))

    var body: some View {
        VStack(spacing: 12) {
            if let refusal = model.refusal, refusal.pending, refusal.node == typing.node {
                RefusalLabel(refusal: refusal)
                    .padding(12)
                    .glassEffect(glass, in: .rect(cornerRadius: 16))
            }
            HStack(spacing: 0) {
                ForEach(SpanKind.allCases) { kind in
                    Button { canvas.view?.editor?.style(kind) } label: { barLabel(kind.action, kind.symbol) }
                        .disabled(!typing.hasWords)
                        .opacity(typing.hasWords ? 1 : 0.4)
                        .accessibilityHint(typing.hasWords ? "" : "Select words first")
                }
                Button { canvas.view?.editor?.addLine() } label: { barLabel("New Line", "arrow.turn.down.left") }
                Button("Done") { canvas.view?.finishTyping() }
                    .fontWeight(.semibold)
                    .padding(.horizontal, 12)
                    .frame(minHeight: 44)
                    .contentShape(.rect)
                    .accessibilityHint("Saves the text")
            }
            .foregroundStyle(.primary)
            .padding(.horizontal, 6)
            .glassEffect(glass, in: .capsule)
            .accessibilityElement(children: .contain)
            .accessibilityLabel("Typing")
        }
        .frame(maxWidth: .infinity)
    }
}
