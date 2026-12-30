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
