import AppKit

/// Edits a text layer in place on the canvas: a native text view over the
/// layer (transparent, see `init`), so the cursor, selection, input methods and VoiceOver work as in
/// any Mac text field. Each keystroke previews on the canvas (auto layout
/// reflows around it); Return, Escape or clicking away saves it as one undo
/// step. Option-Return adds a line break.
final class CanvasTextEditor: NSTextView, NSTextViewDelegate {
    let typing: CanvasTyping
    var nodeID: String { typing.node }
    /// Called once with the final text, or nil when nothing changed.
    var onFinish: ((String?) -> Void)?
    var onChange: ((String) -> Void)?
    /// Called to give the selected words a look.
    var onStyle: ((SelectedWords, SpanKind) -> Void)?
    private var finished = false

    init(_ typing: CanvasTyping, zoom: CGFloat) {
        self.typing = typing
        let style = typing.style
        let storage = NSTextStorage()
        let layout = NSLayoutManager()
        storage.addLayoutManager(layout)
        let container = NSTextContainer(size: NSSize(width: CGFloat.greatestFiniteMagnitude, height: CGFloat.greatestFiniteMagnitude))
        // `place` sets its width, as whether the text wraps changes with typing.
        container.widthTracksTextView = false
        container.lineFragmentPadding = 0
        layout.addTextContainer(container)
        super.init(frame: .zero, textContainer: container)
        string = typing.text
        isRichText = false
        isHorizontallyResizable = false
        // Match the canvas's font, size, weight, line height and alignment so
        // the caret and selection land on the glyphs the canvas draws.
        let size = CGFloat(style?.fontSize ?? 16) * zoom
        font = typing.font(size: size).map { $0 as NSFont } ?? .systemFont(ofSize: size, weight: NSFont.Weight(typing.weight))
        let paragraph = NSMutableParagraphStyle()
        paragraph.alignment = switch typing.startsLeft {
        case nil: .center
        case true?: .left
        case false?: .right
        }
        paragraph.baseWritingDirection = style?.rightToLeft == true ? .rightToLeft : .leftToRight
        if let lineHeight = style?.lineHeight {
            paragraph.minimumLineHeight = size * CGFloat(lineHeight)
            paragraph.maximumLineHeight = size * CGFloat(lineHeight)
        }
        defaultParagraphStyle = paragraph
        textStorage?.addAttribute(.paragraphStyle, value: paragraph, range: NSRange(location: 0, length: (typing.text as NSString).length))
        typingAttributes[.paragraphStyle] = paragraph
        alignment = paragraph.alignment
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
        if typing.drawsText {
            drawsBackground = true
            backgroundColor = .textBackgroundColor
            textColor = .textColor
            selectedTextAttributes = [.backgroundColor: NSColor.selectedTextBackgroundColor, .foregroundColor: NSColor.selectedTextColor]
        }
        textContainerInset = NSSize(width: 0, height: 0)
        focusRingType = .exterior
        wantsLayer = true
        layer?.borderWidth = NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast ? 2 : 1
        layer?.borderColor = NSColor.controlAccentColor.cgColor.onDesign
        delegate = self
        setAccessibilityLabel(typing.label)
        selectAll(nil)
    }

    /// Puts the editor over its layer, at `box` in the canvas.
    func place(over box: CGRect, wraps: Bool) {
        let font = font ?? .systemFont(ofSize: 16)
        var frame = typing.frame(over: box, wraps: wraps, needs: CanvasTyping.width(of: string, in: font as CTFont), height: font.pointSize)
        textContainer?.size = NSSize(width: frame.width, height: .greatestFiniteMagnitude)
        // Its words can take more lines than the ones the canvas shows.
        if typing.drawsText, let textContainer, let layoutManager {
            layoutManager.ensureLayout(for: textContainer)
            frame.size.height = max(frame.height, layoutManager.usedRect(for: textContainer).height)
        }
        self.frame = frame
    }

    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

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

    // MARK: Styling the selected words

    private var selectedWords: SelectedWords? { SelectedWords(selectedRange(), in: string) }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        let modifiers = event.modifierFlags.intersection([.command, .option, .control, .shift])
        guard window?.firstResponder === self, modifiers == .command,
              let kind = SpanKind.allCases.first(where: { $0.key == event.charactersIgnoringModifiers }) else {
            return super.performKeyEquivalent(with: event)
        }
        style(kind)
        return true
    }

    private func style(_ kind: SpanKind) {
        guard let words = selectedWords else { return NSSound.beep() }
        onStyle?(words, kind)
    }

    override func menu(for event: NSEvent) -> NSMenu? {
        let menu = super.menu(for: event)
        guard let menu, selectedWords != nil else { return menu }
        let items = SpanKind.allCases.map { kind in
            let item = NSMenuItem(title: kind.action, action: #selector(styleWords(_:)), keyEquivalent: kind.key)
            item.target = self
            item.representedObject = kind.rawValue
            return item
        }
        for (i, item) in (items + [.separator()]).enumerated() { menu.insertItem(item, at: i) }
        return menu
    }

    @objc private func styleWords(_ item: NSMenuItem) {
        if let kind = (item.representedObject as? String).flatMap(SpanKind.init(rawValue:)) { style(kind) }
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
        onFinish?(string == typing.text ? nil : string)
    }
}
