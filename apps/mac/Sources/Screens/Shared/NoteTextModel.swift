import Foundation

/// A section note's text, with the Markdown a short note needs: bold, italics,
/// inline code, links and lists. Anything else shows as it was written.
@MainActor
struct NoteText {
    /// With bullets in place of the marks of a list. Links are only those in `links`.
    let text: AttributedString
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
        var text = AttributedString(), spoken: [String] = [], links: [URL] = []
        for (n, line) in markdown.components(separatedBy: .newlines).enumerated() {
            var words = line[...], bullet = ""
            if let mark = line.prefixMatch(of: #/(\s*)[-*+]\s+/#) {
                bullet = "\(mark.1)• "
                words = line[mark.range.upperBound...]
            }
            var part = (try? AttributedString(markdown: String(words), options: options)) ?? AttributedString(String(words))
            for run in part.runs {
                guard let url = run.link else { continue }
                guard ["http", "https", "mailto"].contains(url.scheme?.lowercased()) else {
                    part[run.range].link = nil
                    continue
                }
                if !links.contains(url) { links.append(url) }
            }
            spoken.append(String(part.characters))
            text += AttributedString((n == 0 ? "" : "\n") + bullet) + part
        }
        self.text = text
        self.spoken = spoken.joined(separator: "\n")
        self.links = links
    }
}
