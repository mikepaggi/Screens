import AppKit

/// Edits a text layer in place on the canvas: a native text view over the
/// layer (transparent, see `init`), so the cursor, selection, input methods and VoiceOver work as in
/// any Mac text field. Each keystroke previews on the canvas (auto layout
/// reflows around it); Return, Escape or clicking away saves it as one undo
/// step. Option-Return adds a line break.
final class CanvasTextEditor: NSTextView, NSTextViewDelegate {
    let nodeID: String
    private let original: String
    /// Called once with the final text, or nil when nothing changed.
    var onFinish: ((String?) -> Void)?
    var onChange: ((String) -> Void)?
    private var finished = false

    init(nodeID: String, text: String, name: String, fontSize: CGFloat) {
        self.nodeID = nodeID
        original = text
        let storage = NSTextStorage()
        let layout = NSLayoutManager()
        storage.addLayoutManager(layout)
        let container = NSTextContainer(size: NSSize(width: CGFloat.greatestFiniteMagnitude, height: CGFloat.greatestFiniteMagnitude))
        container.widthTracksTextView = true
        container.lineFragmentPadding = 0
        layout.addTextContainer(container)
        super.init(frame: .zero, textContainer: container)
        string = text
        font = .systemFont(ofSize: fontSize)
        isRichText = false
        allowsUndo = true
        isVerticallyResizable = false
        // Transparent, with invisible glyphs: the canvas already redraws the
        // layer with each keystroke (in its real font, color and size), so
        // the editor only adds the caret and the selection on top of it and
        // never hides what is behind the text.
        drawsBackground = false
        backgroundColor = .clear
        textColor = .clear
        insertionPointColor = .controlAccentColor
        selectedTextAttributes = [
            .backgroundColor: NSColor.controlAccentColor.withAlphaComponent(0.3),
            .foregroundColor: NSColor.clear,
        ]
        textContainerInset = NSSize(width: 0, height: 0)
        focusRingType = .exterior
        wantsLayer = true
        layer?.borderWidth = NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast ? 2 : 1
        layer?.borderColor = NSColor.controlAccentColor.cgColor
        delegate = self
        setAccessibilityLabel("Text of \(name)")
        selectAll(nil)
    }

    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    override init(frame frameRect: NSRect, textContainer container: NSTextContainer?) {
        nodeID = ""
        original = ""
        super.init(frame: frameRect, textContainer: container)
    }

    func textDidChange(_ notification: Notification) { onChange?(string) }

    func textView(_ textView: NSTextView, doCommandBy selector: Selector) -> Bool {
        switch selector {
        case #selector(insertNewline(_:)), #selector(cancelOperation(_:)):
            finish()
            return true
        case #selector(insertNewlineIgnoringFieldEditor(_:)):
            insertText("\n", replacementRange: selectedRange())
            return true
        default:
            return false
        }
    }

    override func resignFirstResponder() -> Bool {
        let ok = super.resignFirstResponder()
        if ok { DispatchQueue.main.async { [weak self] in self?.finish() } }
        return ok
    }

    /// Ends editing once, whichever way it ends.
    func finish() {
        guard !finished else { return }
        finished = true
        onFinish?(string == original ? nil : string)
    }
}
