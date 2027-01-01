import Foundation

/// A token's path as people read it. DTCG names a group's own token `$root`, so
/// `color.text.$root` is "color.text", which no other token can be.
func tokenName(_ path: String) -> String {
    path.hasSuffix(".$root") ? String(path.dropLast(6)) : path
}

/// Tokens that share a path prefix, such as `color.surface`.
struct TokenGroup: Identifiable {
    let name: String
    let tokens: [TokenInfo]
    /// The library lists a group of the project's own apart from the shared one
    /// of the same name, and a list needs to tell them apart.
    var id: String { tokens.allSatisfy(\.isShared) ? "\(name) (shared)" : name }

    /// Groups in path order. With `scopedFirst`, groups holding tokens their
    /// file scopes (to the field a picker is for) come before unscoped ones;
    /// group names never decide it.
    static func make(_ tokens: [TokenInfo], scopedFirst: Bool = false) -> [TokenGroup] {
        let groups = Dictionary(grouping: tokens, by: \.group)
            .map { TokenGroup(name: $0.key, tokens: $0.value.sorted { $0.path.localizedStandardCompare($1.path) == .orderedAscending }) }
            .sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
        guard scopedFirst else { return groups }
        let first = groups.filter { g in g.tokens.contains { $0.scopes != nil } }
        return first + groups.filter { g in !first.contains { $0.id == g.id } }
    }
}

/// The tokens a picker lists for a field, and what it says about the others.
struct TokenChoices {
    /// What the field is called.
    let title: String
    let type: String
    let query: String
    let listed: [TokenInfo]
    /// Whether the project has tokens of the type at all.
    let hasAny: Bool
    /// How many that match are meant for other fields, and so left out.
    let hidden: Int

    /// `showOther` also lists tokens that are meant for other fields.
    init(_ tokens: [TokenInfo], for field: String, title: String, type: String, query: String, showOther: Bool) {
        self.title = title
        self.type = type
        self.query = query
        hasAny = tokens.contains { $0.type == type }
        let found = tokens.filter { query.isEmpty || $0.name.localizedCaseInsensitiveContains(query) }
        let others = found.filter { $0.type == type && !$0.fields.contains(field) }
        listed = found.filter { $0.fields.contains(field) } + (showOther ? others : [])
        hidden = showOther ? 0 : others.count
    }

    var groups: [TokenGroup] { TokenGroup.make(listed, scopedFirst: true) }

    /// Says so when there is none to list.
    var nothing: String? {
        guard listed.isEmpty else { return nil }
        return !hasAny ? "No \(type) tokens in this project"
            : query.isEmpty ? "No tokens are meant for \(title.lowercased())" : "No matching tokens"
    }

    /// Lists those for other fields too.
    var showHidden: String? {
        hidden == 0 ? nil : hidden == 1 ? "Show 1 Token Meant for Other Fields" : "Show \(hidden) Tokens Meant for Other Fields"
    }
}

/// A name for a new token: in the first group listed for a field (such as
/// `color.surface`), else under the type.
func newTokenName(for field: String, type: String, among tokens: [TokenInfo]) -> String {
    let groups = TokenGroup.make(tokens.filter { $0.fields.contains(field) }, scopedFirst: true)
    let group = groups.first?.name ?? (type == "color" ? "color" : "size")
    let base = group.isEmpty ? type : group
    var name = "\(base).new"
    var n = 2
    while tokens.contains(where: { $0.path == name }) {
        name = "\(base).new-\(n)"
        n += 1
    }
    return name
}

/// A CSS color worth previewing: a full hex, or a function or name that has
/// been closed off. Half-typed values would flash as errors.
func isWholeColor(_ text: String) -> Bool {
    let t = text.trimmingCharacters(in: .whitespaces)
    if t.hasPrefix("#") {
        return [4, 5, 7, 9].contains(t.count) && t.dropFirst().allSatisfy(\.isHexDigit)
    }
    return t.hasSuffix(")") && t.contains("(")
}

extension DocumentModel {
    /// The project's tokens, for a field of a kind of layer. Those for text
    /// suit a path's paint too, as icons are often the color of the text beside
    /// them, and an outline can be any size away.
    func tokens(for field: String, on kind: String) -> [TokenInfo] {
        // Part of a text takes what the whole does, and one side of the padding
        // what all of it does.
        let whole = if field.hasPrefix("spans."), let part = field.components(separatedBy: ".style.").last {
            "style.\(part)"
        } else {
            field.hasPrefix("layout.padding.") ? "layout.padding" : field
        }
        let isPaint = kind == "path" && ["fill", "stroke"].contains(field)
        return tokens.map { token in
            // Text styles have no scopes, so the core lists no fields for them.
            let suits = token.fields.contains(whole) || whole == "style.typography" && token.type == "typography"
                || isPaint && token.fields.contains("style.color") || field == "outline.offset" && token.type == "dimension"
            guard suits, !token.fields.contains(field) else { return token }
            var token = token
            token.fields.append(field)
            return token
        }
    }

    /// Whether the project refuses raw values for a field. A path's line is part
    /// of its drawing, so its width can be raw. So can how far an outline is
    /// from its layer.
    func needsToken(_ field: String, on kind: String) -> Bool {
        strictTokens && field != "outline.offset" && !(kind == "path" && field == "strokeWidth")
    }

    /// Saves a token for a field, or none.
    func setToken(_ field: String, _ reference: String?, on node: String, at place: EditPlace? = nil) {
        // An outline can't do without its color.
        set(field == "outline.color" && reference == nil ? "outline" : field, reference, on: node, at: place)
    }
}
