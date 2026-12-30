import Combine
import Foundation

/// What the core found in a folder, and the project it suggests for it.
struct SetupReply: Decodable, Sendable {
    let found: Found
    let suggestion: Suggestion

    struct Found: Decodable, Sendable {
        let root: String
        let apps: [App]
        let tokens: [Tokens]
        let projects: [String]
        let skipped: [Skipped]
        let truncated: Bool
    }

    struct App: Decodable, Sendable, Identifiable {
        let file: String
        let name: String?
        let madeWith: String
        let platforms: [Platform]
        let library: Bool
        var id: String { file }
    }

    struct Tokens: Decodable, Sendable, Identifiable {
        let file: String
        let count: Int
        let skipped: [String]
        /// The file whose dark theme this is.
        let darkFor: String?
        var id: String { file }
    }

    struct Skipped: Decodable, Sendable {
        let path: String
        let reason: String
    }

    struct Suggestion: Decodable, Sendable {
        let setup: ProjectSetup
        let recognized: Bool
        let inTheWay: [String]
        let codeRoot: String?
        let tokenHelp: TokenHelp?
    }

    /// What to say when the app's tokens look like they are in files that can't be imported.
    struct TokenHelp: Decodable, Sendable {
        let text: String
        let link: String
    }
}

enum Platform: String, Codable, Sendable, CaseIterable, Identifiable {
    case ios, ipados, android, macos, web
    var id: String { rawValue }

    var label: String {
        switch self {
        case .ios: "iOS"
        case .ipados: "iPadOS"
        case .android: "Android"
        case .macos: "macOS"
        case .web: "Web"
        }
    }
}

/// Everything the core needs to create a project; `Setup` in the core.
struct ProjectSetup: Codable, Sendable {
    var name: String
    var folder: String
    var platforms: [Platform]
    let screen: Size
    let breakpoints: [Breakpoint]
    let minTouchTarget: Double
    var tokens: Tokens
    var content: Content
    var codeRoot: String?

    struct Size: Codable, Sendable { let width: Double, height: Double }
    struct Breakpoint: Codable, Sendable { let name: String, minWidth: Double }

    struct Tokens: Codable, Sendable {
        enum Kind: String, Codable { case `import`, starter, none }
        var kind: Kind
        var files: [String]?
    }

    struct Content: Codable, Hashable, Sendable {
        let kind: String
        var id: String?
        static let starter = Content(kind: "starter"), blank = Content(kind: "blank")
        static let form = Content(kind: "template", id: "form"), list = Content(kind: "template", id: "list")
    }
}

private struct PlaceReply: Decodable, Sendable {
    let folder: String
    let inTheWay: [String]
    let codeRoot: String?
}

private struct CreatedReply: Decodable, Sendable { let folder: String }

// MARK: - State

/// A project being set up. The core looks at a folder and suggests every value;
/// what the person chooses is kept apart, so it stays when the suggestion
/// changes. Nothing is written before `create`.
@MainActor
final class NewProject: ObservableObject, Identifiable {
    enum Step: Equatable { case folder, looking, settings, creating }

    @Published private(set) var step = Step.folder
    /// The folder looked at.
    @Published private(set) var root: URL?
    @Published private(set) var reply: SetupReply?
    @Published private var place: PlaceReply?
    /// Whether a value is being worked out again.
    @Published private(set) var updating = false
    /// What went wrong, by field; "" for the rest.
    @Published private(set) var problem: (field: String, text: String)?

    // What the person chose, or nil for what is suggested.
    @Published private var chosenName: String?
    @Published private var chosenTokens: ProjectSetup.Tokens.Kind?
    @Published private var chosenFiles: Set<String>?
    @Published private var chosenContent: ProjectSetup.Content?
    @Published private var chosenLink: Bool?
    @Published private var chosenParent: URL?
    private var apps: [String] = []
    private var platforms: [Platform] = []

    private(set) var work: Task<Void, Never>?
    private var placing: Task<Void, Never>?

    // MARK: Looking

    /// Looks at another folder, starting over.
    func look(in url: URL) {
        root = url
        reply = nil
        place = nil
        (chosenName, chosenTokens, chosenFiles, chosenContent, chosenLink, chosenParent) = (nil, nil, nil, nil, nil, nil)
        (apps, platforms) = ([], [])
        step = .looking
        suggest()
    }

    func back() {
        stop()
        problem = nil
        step = .folder
    }

    func stop() {
        work?.cancel()
        placing?.cancel()
        updating = false
    }

    private func suggest() {
        guard let root else { return }
        stop()
        problem = nil
        updating = true
        let choices: [String: Any] = ["apps": apps, "platforms": platforms.map(\.rawValue)]
        work = Task {
            let result: Result<SetupReply, Error>
            do {
                result = .success(try await Core.remoteCall("setup_suggest", ["choices": choices], at: root, as: SetupReply.self))
            } catch { result = .failure(error) }
            guard !Task.isCancelled else { return }
            updating = false
            switch result {
            case .success(let reply):
                self.reply = reply
                step = .settings
                findPlace()
            case .failure(let error):
                show(error)
                if step == .looking { step = .folder }
            }
        }
    }

    /// Works out the folder again, after the name or the place changed.
    private func findPlace() {
        guard let root else { return }
        placing?.cancel()
        place = nil
        if ["name", "folder"].contains(problem?.field) { problem = nil }
        var request: [String: Any] = ["name": name.trimmingCharacters(in: .whitespaces)]
        if let chosenParent { request["parent"] = chosenParent.path }
        placing = Task {
            do {
                let place = try await Core.remoteCall("setup_place", request, at: root, as: PlaceReply.self)
                if !Task.isCancelled { self.place = place }
            } catch {
                if !Task.isCancelled { show(error) }
            }
        }
    }

    private func show(_ error: Error) {
        if case CoreError.field(let field, let text) = error {
            problem = (field, text.prefix(1).uppercased() + text.dropFirst() + ".")
        } else {
            problem = ("", error.localizedDescription)
        }
    }

    // MARK: Values

    var name: String {
        get { chosenName ?? reply?.suggestion.setup.name ?? "" }
        set {
            // A field also sets its text when it only gets the focus.
            guard newValue != name else { return }
            chosenName = newValue
            findPlace()
        }
    }

    var folder: String { place?.folder ?? reply?.suggestion.setup.folder ?? "" }

    func put(in parent: URL) {
        chosenParent = parent
        findPlace()
    }

    /// The apps to choose from. A library counts only where there is no app.
    var foundApps: [SetupReply.App] {
        let all = reply?.found.apps ?? []
        let own = all.filter { !$0.library }
        return own.isEmpty ? all : own
    }

    func uses(_ app: SetupReply.App) -> Bool { apps.isEmpty || apps.contains(app.file) }

    func use(_ app: SetupReply.App, _ on: Bool) {
        let used = foundApps.filter { $0.file == app.file ? on : uses($0) }.map(\.file)
        guard !used.isEmpty else { return }
        apps = used.count == foundApps.count ? [] : used
        // Their platforms are suggested again.
        platforms = []
        suggest()
    }

    var chosenPlatforms: [Platform] { reply?.suggestion.setup.platforms ?? [] }

    func design(for platform: Platform, _ on: Bool) {
        platforms = on ? chosenPlatforms + [platform] : chosenPlatforms.filter { $0 != platform }
        suggest()
    }

    var first: Platform? {
        get { chosenPlatforms.first }
        set {
            guard let newValue, newValue != first else { return }
            platforms = [newValue] + chosenPlatforms.filter { $0 != newValue }
            suggest()
        }
    }

    /// The files that say a platform is used, among the apps chosen.
    func sources(of platform: Platform) -> [String] {
        foundApps.filter { uses($0) && $0.platforms.contains(platform) }.map(\.file)
    }

    var tokens: ProjectSetup.Tokens.Kind {
        get { chosenTokens ?? reply?.suggestion.setup.tokens.kind ?? .starter }
        set { chosenTokens = newValue }
    }

    func imports(_ file: SetupReply.Tokens) -> Bool { files.contains(file.file) }

    func `import`(_ file: SetupReply.Tokens, _ on: Bool) {
        chosenFiles = on ? files.union([file.file]) : files.subtracting([file.file])
    }

    /// The token files found, the suggested ones first. A design system can have
    /// dozens. They don't move when one is turned on or off.
    var tokenFiles: [SetupReply.Tokens] {
        let found = reply?.found.tokens ?? []
        let suggested = (reply?.suggestion.setup.tokens.files ?? []).compactMap { file in
            found.first { path($0.file) == file }
        }
        let names = Set(suggested.map(\.file))
        return suggested + found.filter { !names.contains($0.file) }
    }

    /// The token files to import, relative to the folder looked at.
    private var files: Set<String> {
        if let chosenFiles { return chosenFiles }
        let suggested = Set(reply?.suggestion.setup.tokens.files ?? [])
        return Set((reply?.found.tokens ?? []).map(\.file).filter { suggested.contains(path($0)) })
    }

    /// The file whose dark theme this one becomes, when both are imported.
    func light(for file: SetupReply.Tokens) -> String? {
        file.darkFor.flatMap { files.contains($0) ? $0 : nil }
    }

    private func path(_ file: String) -> String { "\(reply?.found.root ?? "")/\(file)" }

    /// The starter screens and templates are drawn with the starter tokens.
    var content: ProjectSetup.Content {
        get { tokens == .starter ? chosenContent ?? .starter : .blank }
        set { chosenContent = newValue }
    }

    /// Where the app's code is, from the project. Nil when it can't be linked.
    var codeRoot: String? { place?.codeRoot }

    /// Shows the app's screens to import once the project is made.
    @Published var importsScreens = false
    var linksCode: Bool {
        get { chosenLink ?? !foundApps.isEmpty }
        set { chosenLink = newValue }
    }

    var nameProblem: String? {
        if name.trimmingCharacters(in: .whitespaces).isEmpty { return "Give the project a name." }
        return problem?.field == "name" ? problem?.text : nil
    }

    var folderProblem: String? {
        if let names = place?.inTheWay, !names.isEmpty {
            let what = names == ["."] ? "A file with this name is already there." : "This folder already has \(names.formatted())."
            return "\(what) Change the name or the folder."
        }
        return problem?.field == "folder" ? problem?.text : nil
    }

    var tokensProblem: String? {
        if tokens == .import, files.isEmpty { return "Choose at least one file to import." }
        return problem?.field == "tokens" ? problem?.text : nil
    }

    /// A problem with no field of its own in the sheet.
    var otherProblem: String? {
        problem.flatMap { ["name", "folder", "tokens"].contains($0.field) ? nil : $0.text }
    }

    var ready: Bool {
        step == .settings && !updating && place?.inTheWay.isEmpty == true
            && !name.trimmingCharacters(in: .whitespaces).isEmpty && !(tokens == .import && files.isEmpty)
    }

    /// What was found, in one sentence, for VoiceOver.
    var summary: String {
        guard let reply else { return "" }
        var parts = foundApps.map { app in
            ([app.name ?? app.file, app.madeWith] + app.platforms.map(\.label)).joined(separator: ", ")
        }
        let count = reply.found.tokens.filter { $0.darkFor == nil }.reduce(0) { $0 + $1.count }
        if count > 0 { parts.append(count == 1 ? "1 design token" : "\(count) design tokens") }
        let found = parts.isEmpty ? "No app or tokens found" : "Found " + parts.joined(separator: "; ")
        return reply.suggestion.tokenHelp == nil ? found : found + ". Some files look like design tokens, but can’t be imported"
    }

    // MARK: Creating

    /// Writes the project. Gives its folder, or nil when that failed.
    func create() async -> URL? {
        guard ready, let root, let place, var setup = reply?.suggestion.setup else { return nil }
        setup.name = name.trimmingCharacters(in: .whitespaces)
        setup.folder = place.folder
        setup.tokens = .init(kind: tokens, files: tokens == .import ? files.sorted().map(path) : nil)
        setup.content = content
        setup.codeRoot = linksCode ? place.codeRoot : nil
        problem = nil
        step = .creating
        do {
            let json = try JSONSerialization.jsonObject(with: JSONEncoder().encode(setup))
            let made = try await Core.remoteCall("setup_create", ["setup": json], at: root, as: CreatedReply.self)
            return URL(fileURLWithPath: made.folder)
        } catch {
            show(error)
            step = .settings
            return nil
        }
    }
}
