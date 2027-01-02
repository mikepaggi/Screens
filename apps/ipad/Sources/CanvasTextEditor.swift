import UIKit

/// Edits a text layer in place on the canvas, as the Mac app's does: the system's text view
/// over the layer, so the cursor, selection, keyboards and VoiceOver work as in any other
/// text. Its letters are clear, as the canvas draws the text itself with every key. Return,
/// Escape, Done or a tap elsewhere saves it as one undo step. Option-Return adds a line.
final class CanvasTextEditor: UITextView, UITextViewDelegate {
    let typing: CanvasTyping
    /// Called once with the final text, or nil when nothing changed.
    var onFinish: ((String?) -> Void)?
    var onChange: ((String) -> Void)?
    /// Called when other words are selected.
    var onSelect: (() -> Void)?
    /// Called to give the selected words a look.
    var onStyle: ((SelectedWords, SpanKind) -> Void)?

    private let storage = NSTextStorage()
    private var zoom: CGFloat = 0
    private var attributes: [NSAttributedString.Key: Any] = [:]
    private var isFinishing = false
    /// A new line that was asked for, rather than Return, which saves.
    private var addsLine = false

    init(_ typing: CanvasTyping) {
        self.typing = typing
        let layout = NSLayoutManager()
        storage.addLayoutManager(layout)
        let container = NSTextContainer(size: CGSize(width: CGFloat.greatestFiniteMagnitude, height: .greatestFiniteMagnitude))
        // `place` sets its width, as whether the text wraps changes with typing.
        container.widthTracksTextView = false
        container.lineFragmentPadding = 0
        layout.addTextContainer(container)
        super.init(frame: .zero, textContainer: container)
        text = typing.text
        isScrollEnabled = false
        textContainerInset = .zero
        backgroundColor = typing.drawsText ? .systemBackground : .clear
        layer.borderWidth = traitCollection.accessibilityContrast == .high ? 2 : 1
        returnKeyType = .done
        // These draw letters of their own, which would be over the canvas's.
        inlinePredictionType = .no
        writingToolsBehavior = .limited
        delegate = self
        accessibilityLabel = typing.label
        accessibilityIdentifier = "text-editor"
    }

    required init?(coder: NSCoder) { fatalError() }

    override func tintColorDidChange() {
        super.tintColorDidChange()
        layer.borderColor = tintColor.resolvedColor(with: traitCollection).cgColor.onDesign
    }

    /// The cursor and the selection's handles are on the design, unless this draws the text
    /// on a background of its own.
    override func didMoveToSuperview() {
        super.didMoveToSuperview()
        guard !typing.drawsText, let tint = superview?.tintColor else { return }
        tintColor = UIColor { UIColor(cgColor: tint.resolvedColor(with: $0).cgColor.onDesign) }
    }

    // MARK: Where it is

    /// Puts the editor over its layer, at `box` in the canvas.
    func place(over box: CGRect, wraps: Bool, zoom: CGFloat) {
        if zoom != self.zoom { match(zoom) }
        let font = attributes[.font] as? UIFont ?? .systemFont(ofSize: 16)
        var frame = typing.frame(over: box, wraps: wraps, needs: CanvasTyping.width(of: text, in: font as CTFont), height: font.pointSize)
        textContainer.size = CGSize(width: frame.width, height: .greatestFiniteMagnitude)
        // Its words can take more lines than the ones the canvas shows.
        if typing.drawsText {
            layoutManager.ensureLayout(for: textContainer)
            frame.size.height = max(frame.height, layoutManager.usedRect(for: textContainer).height)
        }
        if self.frame != frame { self.frame = frame }
    }

    /// Takes the canvas's font, size, weight, line height and alignment, so that the cursor
    /// and selection are on the letters it draws.
    private func match(_ zoom: CGFloat) {
        self.zoom = zoom
        let size = CGFloat(typing.style?.fontSize ?? 16) * zoom
        let paragraph = NSMutableParagraphStyle()
        paragraph.alignment = switch typing.startsLeft {
        case nil: .center
        case true?: .left
        case false?: .right
        }
        paragraph.baseWritingDirection = typing.style?.rightToLeft == true ? .rightToLeft : .leftToRight
        if let lineHeight = typing.style?.lineHeight {
            paragraph.minimumLineHeight = size * CGFloat(lineHeight)
            paragraph.maximumLineHeight = size * CGFloat(lineHeight)
        }
        attributes = [
            .font: typing.font(size: size).map { $0 as UIFont } ?? .systemFont(ofSize: size, weight: UIFont.Weight(typing.weight)),
            .paragraphStyle: paragraph,
            .foregroundColor: typing.drawsText ? UIColor.label : .clear,
        ]
        storage.addAttributes(attributes, range: NSRange(location: 0, length: storage.length))
        typingAttributes = attributes
    }

    /// The handles of a selection are partly outside the text.
    override func point(inside point: CGPoint, with event: UIEvent?) -> Bool {
        bounds.insetBy(dx: isFirstResponder ? -16 : 0, dy: isFirstResponder ? -16 : 0).contains(point)
    }

    // MARK: Typing

    func textViewDidChange(_ textView: UITextView) { onChange?(text) }

    func textViewDidChangeSelection(_ textView: UITextView) { onSelect?() }

    func textView(_ textView: UITextView, shouldChangeTextIn range: NSRange, replacementText new: String) -> Bool {
        // An emptied text forgets how it looked.
        typingAttributes = attributes
        guard new == "\n", !addsLine else { return true }
        DispatchQueue.main.async { [weak self] in self?.finish() }
        return false
    }

    @objc func addLine() {
        addsLine = true
        insertText("\n")
        addsLine = false
    }

    override var keyCommands: [UIKeyCommand]? {
        typealias Key = (String, UIKeyModifierFlags, Selector)
        let ends: [Key] = [(UIKeyCommand.inputEscape, [], #selector(finish)), ("\r", .alternate, #selector(addLine))]
        let keys = ends + SpanKind.allCases.map { ($0.key, .command, #selector(styleWords)) as Key }
        return keys.map { input, modifiers, action in
            let key = UIKeyCommand(input: input, modifierFlags: modifiers, action: action)
            key.wantsPriorityOverSystemBehavior = true
            return key
        }
    }

    // MARK: Styling the selected words

    var selectedWords: SelectedWords? { SelectedWords(selectedRange, in: text) }

    @objc private func styleWords(_ key: UIKeyCommand) {
        if let kind = SpanKind.allCases.first(where: { $0.key == key.input }) { style(kind) }
    }

    func style(_ kind: SpanKind) {
        if let words = selectedWords { onStyle?(words, kind) }
    }

    func textView(_ textView: UITextView, editMenuForTextIn range: NSRange, suggestedActions: [UIMenuElement]) -> UIMenu? {
        guard selectedWords != nil else { return nil }
        let styles = SpanKind.allCases.map { kind in
            UIAction(title: kind.action, image: UIImage(systemName: kind.symbol)) { [weak self] _ in self?.style(kind) }
        }
        return UIMenu(children: suggestedActions + [UIMenu(options: .displayInline, children: styles)])
    }

    // MARK: Ending

    override func accessibilityPerformEscape() -> Bool {
        finish()
        return true
    }

    override func resignFirstResponder() -> Bool {
        let ok = super.resignFirstResponder()
        if ok, !isFinishing { DispatchQueue.main.async { [weak self] in self?.finish() } }
        return ok
    }

    /// Ends editing once, whichever way it ends.
    @objc func finish() {
        guard !isFinishing else { return }
        isFinishing = true
        // Takes in a correction or a word that is still being composed.
        if isFirstResponder { _ = resignFirstResponder() }
        onFinish?(text == typing.text ? nil : text)
    }
}
