import Foundation

/// What the sidebar's Library tab can show in place of the screen.
enum LibraryItem: Hashable {
    case designSystem
    case component(String)
    /// By path, such as `color.text.primary`.
    case token(String)
}

/// Where the project's tokens come from, from `project`.
struct DesignSystemInfo: Decodable, Equatable {
    struct File: Decodable, Equatable, Identifiable {
        let file: String
        let tokens: Int
        var id: String { file }
    }
    /// The folder it comes from, when the project shares it with others.
    struct Library: Decodable, Equatable {
        let path: String
        let missing: Bool?
        /// The tokens the project has its own value for.
        let overrides: [String]

        var isMissing: Bool { missing == true }
        var about: String {
            if isMissing { return "This folder can’t be found, so what comes from it is missing on your screens" }
            guard !overrides.isEmpty else { return "Read-only, and shared with other projects" }
            return "Read-only. The project has its own value for \(counted(overrides.count, "token"))"
        }
    }
    let name: String?
    let description: String?
    let resolver: String?
    let library: Library?
    let files: [File]
    let tokens: Int

    /// Its own name, which it only has with a resolver file that gives one.
    var title: String { name ?? "Design system" }

    /// The same where nothing around it says what it is.
    var fullTitle: String { name.map { "\($0) design system" } ?? title }

    /// The file that stands for it: the resolver, or the only token file.
    var source: String {
        if let library { return library.isMissing ? "Can’t find \(library.path)" : library.path }
        if let resolver { return resolver }
        return files.count == 1 ? files[0].file : files.isEmpty ? "No token files" : "\(files.count) token files"
    }
}

/// Everything about one token, from `token`.
struct TokenReply: Decodable {
    /// What the token is in the modes in view.
    struct At: Decodable {
        /// As the library lists it, for its swatch and color format.
        let info: TokenInfo
        let alias: String?
        let file: String
        let text: String?
        let problem: String?
        let description: String?

        private enum Keys: String, CodingKey { case alias, file, text, problem, description }
        init(from decoder: Decoder) throws {
            info = try TokenInfo(from: decoder)
            let c = try decoder.container(keyedBy: Keys.self)
            alias = try c.decodeIfPresent(String.self, forKey: .alias)
            file = try c.decode(String.self, forKey: .file)
            text = try c.decodeIfPresent(String.self, forKey: .text)
            problem = try c.decodeIfPresent(String.self, forKey: .problem)
            description = try c.decodeIfPresent(String.self, forKey: .description)
        }

        func value(in format: ColorFormat) -> String { info.detail(in: format) ?? text ?? problem ?? "No value" }
    }
    struct Collection: Decodable, Identifiable {
        struct Value: Decodable {
            let mode: String
            /// Nil when this mode doesn't have the token.
            let token: At?
        }
        let name: String
        let values: [Value]
        var id: String { name }
    }
    struct Place: Decodable, Identifiable {
        /// A field of a layer, or of the screen itself when `id` is nil.
        struct Use: Decodable, Hashable {
            let id: String?
            let name: String?
            let field: String
            /// Breakpoints or prop values; nil for the base design.
            let at: [String]?
        }
        let kind: ComponentPlace.Kind
        let placeID: String
        let name: String
        let layers: [Use]
        var id: String { "\(kind.rawValue)/\(placeID)" }
        var title: String { kind == .screen ? name : "\(name) \(kind.rawValue)" }
        private enum CodingKeys: String, CodingKey { case kind = "in", placeID = "id", name, layers }
    }

    let token: At
    let collections: [Collection]
    let uses: [Place]
    let tokens: [String]
    let breakpoint: String?

    /// "Used in 3 screens, 1 component, 2 tokens".
    var summary: String {
        var parts = [ComponentPlace.Kind.screen, .component, .template].compactMap { kind -> String? in
            let n = uses.filter { $0.kind == kind }.count
            return n == 0 ? nil : counted(n, kind.rawValue)
        }
        if !tokens.isEmpty { parts.append(counted(tokens.count, "token")) }
        if !parts.isEmpty { return "Used in \(parts.joined(separator: ", "))" }
        return breakpoint.map { "Sets the \($0) breakpoint" } ?? "Not used anywhere"
    }
}

/// "layout.padding.top" as people read it: "Padding top".
func fieldTitle(_ field: String) -> String {
    let parts = field.split(separator: ".").filter { !["layout", "style"].contains($0) }
    let words = parts.joined(separator: " ").reduce(into: "") { out, c in
        out += c.isUppercase ? " \(c.lowercased())" : String(c)
    }
    if words == "src" { return "Image" }
    return words.prefix(1).uppercased() + words.dropFirst()
}

extension DocumentModel {
    /// The token picked in the library, if the modes in view have it.
    var selectedToken: TokenInfo? {
        guard case .token(let path)? = libraryItem else { return nil }
        return tokens.first { $0.path == path }
    }

    /// Whether something from the library covers the canvas. False for a
    /// component or token that is gone, as the screen shows again then.
    var showsLibraryItem: Bool {
        switch libraryItem {
        case .designSystem?: project != nil
        case .component?: selectedComponent != nil
        case .token?: selectedToken != nil
        case nil: false
        }
    }

    /// The name of what is shown from the library.
    var libraryTitle: String? {
        switch libraryItem {
        case .designSystem?: project?.designSystem.fullTitle
        case .component?: selectedComponent?.name
        case .token?: selectedToken?.name
        case nil: nil
        }
    }
}

extension TokenInfo {
    @MainActor func copyReference() {
        Host.copy(reference)
    }
}
