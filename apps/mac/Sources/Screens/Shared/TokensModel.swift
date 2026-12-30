import Foundation

/// A token's path as people read it. DTCG names a group's own token `$root`, so
/// `color.text.$root` is "color.text", which no other token can be.
func tokenName(_ path: String) -> String {
    path.hasSuffix(".$root") ? String(path.dropLast(6)) : path
}

extension DocumentModel {
    /// The project's tokens, for a field of a kind of layer. Those for text
    /// suit a path's paint too, as icons are often the color of the text beside
    /// them, and an outline can be any size away.
    func tokens(for field: String, on kind: String) -> [TokenInfo] {
        // Part of a text takes what the whole does.
        if field.hasPrefix("spans."), let part = field.components(separatedBy: ".style.").last {
            return tokens.map { token in
                guard token.fields.contains("style.\(part)") else { return token }
                var token = token
                token.fields.append(field)
                return token
            }
        }
        let paint = kind == "path" && ["fill", "stroke"].contains(field)
        guard paint || field == "outline.offset" else { return tokens }
        return tokens.map { token in
            let suits = paint ? token.fields.contains("style.color") : token.type == "dimension"
            guard suits, !token.fields.contains(field) else { return token }
            var token = token
            token.fields.append(field)
            return token
        }
    }
}
