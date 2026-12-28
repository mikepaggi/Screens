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
    /// Called to give the selected words a look.
    var onStyle: ((SelectedWords, SpanKind) -> Void)?
    private var finished = false

    /// The editor shows the text itself; see `init`.
    private let drawsText: Bool

    /// `drawsText` is for words the canvas shows differently, such as with
    /// examples in place of placeholders, so the cursor has nothing to match.
    init(nodeID: String, text: String, name: String, language: String?, drawsText: Bool, style: TextInfo?, fontFiles: [URL], zoom: CGFloat) {
        self.nodeID = nodeID
        original = text
        self.drawsText = drawsText
        let storage = NSTextStorage()
        let layout = NSLayoutManager()
        storage.addLayoutManager(layout)
        let container = NSTextContainer(size: NSSize(width: CGFloat.greatestFiniteMagnitude, height: CGFloat.greatestFiniteMagnitude))
        // `place` sets its width, as whether the text wraps changes with typing.
        container.widthTracksTextView = false
        container.lineFragmentPadding = 0
        layout.addTextContainer(container)
        super.init(frame: .zero, textContainer: container)
        string = text
        isRichText = false
        isHorizontallyResizable = false
        // Match the canvas's font, size, weight, line height and alignment so
        // the caret and selection land on the glyphs the canvas draws.
        let size = CGFloat(style?.fontSize ?? 16) * zoom
        let editorFont = Self.font(family: style?.fontFamily, weight: style?.fontWeight, italic: style?.fontStyle == "italic", size: size, files: fontFiles)
        font = editorFont
        let paragraph = NSMutableParagraphStyle()
        paragraph.alignment = switch style?.align ?? "start" {
        case "center": .center
        case "end": style?.rightToLeft == true ? .left : .right
        default: style?.rightToLeft == true ? .right : .left
        }
        paragraph.baseWritingDirection = style?.rightToLeft == true ? .rightToLeft : .leftToRight
        if let lineHeight = style?.lineHeight {
            paragraph.minimumLineHeight = size * CGFloat(lineHeight)
            paragraph.maximumLineHeight = size * CGFloat(lineHeight)
        }
        defaultParagraphStyle = paragraph
        textStorage?.addAttribute(.paragraphStyle, value: paragraph, range: NSRange(location: 0, length: (text as NSString).length))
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
        if drawsText {
            drawsBackground = true
            backgroundColor = .textBackgroundColor
            textColor = .textColor
            selectedTextAttributes = [.backgroundColor: NSColor.selectedTextBackgroundColor, .foregroundColor: NSColor.selectedTextColor]
        }
        textContainerInset = NSSize(width: 0, height: 0)
        focusRingType = .exterior
        wantsLayer = true
        layer?.borderWidth = NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast ? 2 : 1
        layer?.borderColor = NSColor.controlAccentColor.cgColor
        delegate = self
        setAccessibilityLabel("\(language.map { "\($0) text" } ?? "Text") of \(name)")
        selectAll(nil)
    }

    /// The project's own font (`files`) when it has the family, else the
    /// installed one, else the system font, at the CSS weight (100–900) the
    /// layer uses.
    static func font(family: String?, weight: Double?, italic: Bool, size: CGFloat, files: [URL]) -> NSFont {
        let cssWeight = weight ?? 400
        let nsWeight: NSFont.Weight = switch cssWeight {
        case ..<150: .ultraLight
        case ..<250: .thin
        case ..<350: .light
        case ..<450: .regular
        case ..<550: .medium
        case ..<650: .semibold
        case ..<750: .bold
        case ..<850: .heavy
        default: .black
        }
        if let family, let font = projectFont(family: family, weight: nsWeight, cssWeight: cssWeight, italic: italic, size: size, files: files) { return font }
        if let family, NSFontManager.shared.availableFontFamilies.contains(family) {
            let descriptor = NSFontDescriptor(fontAttributes: [
                .family: family,
                .traits: [NSFontDescriptor.TraitKey.weight: nsWeight],
            ])
            if italic, let font = NSFont(descriptor: descriptor.withSymbolicTraits(.italic), size: size) { return font }
            if let font = NSFont(descriptor: descriptor, size: size) { return font }
        }
        return .systemFont(ofSize: size, weight: nsWeight)
    }

    /// The font in `files` closest to a weight, italic or upright as asked if
    /// there is one. The files are read
    /// without registering them, so one project's fonts never show up in
    /// another project's window.
    private static func projectFont(family: String, weight: NSFont.Weight, cssWeight: Double, italic: Bool, size: CGFloat, files: [URL]) -> NSFont? {
        func distance(_ font: NSFontDescriptor) -> CGFloat {
            let traits = font.object(forKey: .traits) as? [NSFontDescriptor.TraitKey: Any]
            let own = (traits?[.weight] as? NSNumber).map { CGFloat($0.doubleValue) } ?? 0
            return abs(own - weight.rawValue) + (font.symbolicTraits.contains(.italic) == italic ? 0 : 10)
        }
        let closest = files
            .flatMap { CTFontManagerCreateFontDescriptorsFromURL($0 as CFURL) as? [NSFontDescriptor] ?? [] }
            .filter { ($0.object(forKey: .family) as? String)?.caseInsensitiveCompare(family) == .orderedSame }
            .min { distance($0) < distance($1) }
        guard let closest, let font = NSFont(descriptor: closest, size: size) else { return nil }
        // The weights a variable font has names for are only some of them.
        let weightAxis = 0x7767_6874 // "wght"
        let axes = CTFontCopyVariationAxes(font) as? [[String: Any]] ?? []
        guard axes.contains(where: { $0[kCTFontVariationAxisIdentifierKey as String] as? Int == weightAxis }) else { return font }
        let exact = font.fontDescriptor.addingAttributes([.variation: [weightAxis: cssWeight]])
        return NSFont(descriptor: exact, size: size) ?? font
    }

    /// Puts the editor over its layer, at `box` in the canvas. A text that
    /// `wraps` there does so in the editor too. Any other gets the width it
    /// needs, so that no character hides on a second line.
    func place(over box: CGRect, wraps: Bool) {
        let width = wraps ? max(box.width, 40) : max(box.width, neededWidth, 40)
        // Extra width grows away from the text's alignment edge, as the layer does.
        let x = switch alignment {
        case .center: box.midX - width / 2
        case .right: box.maxX - width
        default: box.minX
        }
        textContainer?.size = NSSize(width: width, height: .greatestFiniteMagnitude)
        var height = max(box.height, font?.pointSize ?? 16)
        // Its words can take more lines than the ones the canvas shows.
        if drawsText, let textContainer, let layoutManager {
            layoutManager.ensureLayout(for: textContainer)
            height = max(height, layoutManager.usedRect(for: textContainer).height)
        }
        frame = CGRect(x: x, y: box.minY, width: width, height: height)
    }

    /// Width the text needs on one line, plus room for the caret.
    private var neededWidth: CGFloat {
        let attributes: [NSAttributedString.Key: Any] = [.font: font ?? NSFont.systemFont(ofSize: 16)]
        let widest = string.components(separatedBy: "\n")
            .map { ($0 as NSString).size(withAttributes: attributes).width }
            .max() ?? 0
        return ceil(widest) + 2
    }

    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    override init(frame frameRect: NSRect, textContainer container: NSTextContainer?) {
        nodeID = ""
        original = ""
        drawsText = false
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
        onFinish?(string == original ? nil : string)
    }
}
