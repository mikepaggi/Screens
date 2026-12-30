import AppKit

/// A section note's text, with the Markdown a short note needs: bold, italics,
/// inline code, links and lists. Anything else shows as it was written.
@MainActor
struct NoteText {
    /// With bullets in place of the marks of a list.
    let styled: AttributedString
    /// The words alone, for VoiceOver.
    let spoken: String
    /// Only those that open a web page or start an email, as anyone who can
    /// change the project's files can write one.
    let links: [URL]

    private static var made: [String: NoteText] = [:]

    /// Kept, as the canvas asks for every note each time it moves.
    static func of(_ markdown: String) -> NoteText {
        if let text = made[markdown] { return text }
        if made.count > 500 { made = [:] }
        let text = NoteText(markdown)
        made[markdown] = text
        return text
    }

    private init(_ markdown: String) {
        let options = AttributedString.MarkdownParsingOptions(interpretedSyntax: .inlineOnlyPreservingWhitespace)
        var styled = AttributedString(), spoken: [String] = [], links: [URL] = []
        for (n, line) in markdown.components(separatedBy: .newlines).enumerated() {
            var words = line[...], bullet = ""
            if let mark = line.prefixMatch(of: #/(\s*)[-*+]\s+/#) {
                bullet = "\(mark.1)• "
                words = line[mark.range.upperBound...]
            }
            var part = (try? AttributedString(markdown: String(words), options: options)) ?? AttributedString(String(words))
            for run in part.runs {
                guard let url = run.link else { continue }
                // Opened from the note's menu, so that a click can pick it.
                part[run.range].link = nil
                guard ["http", "https", "mailto"].contains(url.scheme?.lowercased()) else { continue }
                part[run.range].underlineStyle = .single
                if !links.contains(url) { links.append(url) }
            }
            spoken.append(String(part.characters))
            styled += AttributedString((n == 0 ? "" : "\n") + bullet) + part
        }
        self.styled = styled
        self.spoken = spoken.joined(separator: "\n")
        self.links = links
    }

    /// For drawing on the canvas.
    func drawn(size: CGFloat, color: NSColor) -> NSAttributedString {
        let out = NSMutableAttributedString()
        for run in styled.runs {
            let intent = run.inlinePresentationIntent ?? []
            let weight: NSFont.Weight = intent.contains(.stronglyEmphasized) ? .bold : .regular
            var font = intent.contains(.code) ? NSFont.monospacedSystemFont(ofSize: size, weight: weight) : .systemFont(ofSize: size, weight: weight)
            if intent.contains(.emphasized) { font = NSFontManager.shared.convert(font, toHaveTrait: .italicFontMask) }
            var attributes: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: color]
            if run.underlineStyle != nil { attributes[.underlineStyle] = NSUnderlineStyle.single.rawValue }
            if intent.contains(.strikethrough) { attributes[.strikethroughStyle] = NSUnderlineStyle.single.rawValue }
            out.append(NSAttributedString(string: String(styled[run.range].characters), attributes: attributes))
        }
        return out
    }
}

/// Draws a note's text, with "…" where there is no room for all of it.
/// `CATextLayer` leaves out the lines that don't fit without saying so.
final class NoteTextLayer: CALayer {
    var text = NSAttributedString()

    override init() { super.init() }

    override init(layer: Any) {
        super.init(layer: layer)
        if let other = layer as? NoteTextLayer { text = other.text }
    }

    required init?(coder: NSCoder) { fatalError() }

    override func draw(in context: CGContext) {
        NSGraphicsContext.saveGraphicsState()
        defer { NSGraphicsContext.restoreGraphicsState() }
        // Text is drawn from the top down.
        if !contentsAreFlipped() {
            context.translateBy(x: 0, y: bounds.height)
            context.scaleBy(x: 1, y: -1)
        }
        NSGraphicsContext.current = NSGraphicsContext(cgContext: context, flipped: true)
        text.draw(with: bounds, options: [.usesLineFragmentOrigin, .usesFontLeading, .truncatesLastVisibleLine])
    }
}

/// How a note is drawn in its place on the All Screens canvas, in view points.
/// Its text keeps its size at any zoom, and follows the text size in Settings,
/// as the names of screens do.
@MainActor
struct NoteCard {
    let frame: CGRect
    /// None where the canvas is zoomed out too far to read it.
    let text: NSAttributedString?
    let padding: CGFloat
    /// Whether all of the text shows.
    private let isWhole: Bool

    init(_ note: NoteText, in slot: CGRect, picked: Bool, color: NSColor = .labelColor) {
        let small = NoteCard(note, in: slot, larger: false, color: color)
        // The picked one can always be read, over what is beside it. It only
        // grows if some of it is missing.
        self = picked && !small.isWhole ? NoteCard(note, in: slot, larger: true, color: color) : small
    }

    private init(_ note: NoteText, in slot: CGRect, larger picked: Bool, color: NSColor) {
        let width = picked ? max(slot.width, TextSize.canvas(220)) : slot.width
        let size = TextSize.canvas(width < 80 ? 10 : width < 120 ? 11 : 13)
        padding = width < 80 ? 4 : width < 120 ? 6 : 10
        let text = note.drawn(size: size, color: color)
        let room = CGSize(width: max(1, width - 2 * padding), height: .greatestFiniteMagnitude)
        let needed = text.boundingRect(with: room, options: [.usesLineFragmentOrigin, .usesFontLeading]).height.rounded(.up) + 2 + 2 * padding
        let height = min(needed, picked ? max(slot.height, TextSize.canvas(320)) : slot.height)
        let fits = width >= TextSize.canvas(44) && height >= size * 1.2 + 2 * padding
        self.text = fits ? text : nil
        isWhole = fits && height >= needed
        frame = CGRect(x: slot.minX, y: slot.minY, width: width, height: fits ? height : min(slot.height, slot.width))
    }
}

extension DocumentModel {
    func noteText(_ n: AllScreensReply.Note) -> NoteText { .of(noteMarkdown(n)) }
}
