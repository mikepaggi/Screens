import AppKit
import SwiftUI

// MARK: - Replies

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

    func choosePanel() {
        let panel = Self.panel("Choose the folder your app is in, or any folder if there is no app yet", prompt: "Look Here")
        if panel.runModal() == .OK, let url = panel.url { look(in: url) }
    }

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

    func chooseParent() {
        let panel = Self.panel("Choose where to put the project’s folder", prompt: "Choose")
        panel.directoryURL = URL(fileURLWithPath: folder).deletingLastPathComponent()
        if panel.runModal() == .OK, let url = panel.url { put(in: url) }
    }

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

    private static func panel(_ message: String, prompt: String) -> NSOpenPanel {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.canCreateDirectories = true
        panel.message = message
        panel.prompt = prompt
        return panel
    }
}

extension DocumentModel {
    /// File > Open Project (Cmd-O).
    func openPanel() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.message = "Choose a Screens project folder (it contains screens.json)"
        panel.prompt = "Open"
        if panel.runModal() == .OK, let url = panel.url { open(url) }
    }
}

// MARK: - Views

/// Fills the window while there is no project, such as on first launch.
struct WelcomeView: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        VStack(spacing: 24) {
            Image(nsImage: NSApp.applicationIconImage)
                .resizable()
                .frame(width: 96, height: 96)
                .accessibilityHidden(true)
            VStack(spacing: 8) {
                Text("Welcome to Screens").font(.ui(.largeTitle).weight(.bold)).accessibilityAddTraits(.isHeader)
                Text("Start a design project for your app, or open one you have.")
                    .font(.ui(.title3))
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.center)
            }
            HStack(spacing: 12) {
                Button("New Project…") { model.newProject = NewProject() }.sizedButtons(prominent: true)
                Button("Open Project…") { model.openPanel() }.sizedButtons()
            }
        }
        .padding(40)
        .followsTextSize()
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .navigationTitle("Screens")
    }
}

/// File > New Project (Shift-Cmd-N): choose the app's folder, then look over
/// what was found and what is suggested for it.
struct NewProjectSheet: View {
    @ObservedObject var model: DocumentModel
    @ObservedObject var setup: NewProject
    @Environment(\.dismiss) private var dismiss
    @AccessibilityFocusState private var atHeading: Bool
    @FocusState private var naming: Bool

    var body: some View {
        VStack(spacing: 0) {
            switch setup.step {
            case .folder: folderStep
            case .looking: lookingStep
            case .settings, .creating: settingsStep.disabled(setup.step == .creating)
            }
        }
        .followsTextSize()
        .frame(width: TextSize.panel(540, growth: 0.6))
        .toolbar {
            if setup.step == .settings || setup.step == .creating {
                ToolbarItem(placement: .automatic) {
                    Button("Back") { setup.back() }.sizedButtons().disabled(setup.step == .creating)
                }
            }
            ToolbarItem(placement: .cancellationAction) {
                Button("Cancel") { dismiss() }.sizedButtons().disabled(setup.step == .creating)
            }
            ToolbarItem(placement: .confirmationAction) {
                switch setup.step {
                case .folder, .looking:
                    Button("Choose Folder…") { setup.choosePanel() }.sizedButtons(prominent: true).disabled(setup.step == .looking)
                case .settings, .creating:
                    Button("Create", action: create).sizedButtons(prominent: true).disabled(!setup.ready)
                }
            }
        }
        .interactiveDismissDisabled(setup.step == .creating)
        .onChange(of: setup.step) { old, step in
            switch step {
            case .looking: model.announce("Looking in \(setup.root?.lastPathComponent ?? "the folder")")
            case .settings where old == .looking: startSettings()
            case .creating: model.announce("Creating \(setup.name)")
            default: break
            }
            guard step != .creating, old != .creating else { return }
            // The keyboard goes to the name instead, once there is one.
            if step != .settings {
                naming = false
                atHeading = true
            }
        }
        .onChange(of: setup.problem?.text) { _, text in
            if let text { model.announce(text) }
        }
        .onDisappear { setup.stop() }
    }

    /// Puts the keyboard at the first thing to fill in, not at Cancel, and then
    /// says what was found. Each waits: VoiceOver takes the keyboard to Cancel
    /// when "Choose Folder…" goes, and a new focus cuts off what is being said.
    private func startSettings() {
        Task {
            try? await Task.sleep(for: .milliseconds(300))
            guard setup.step == .settings else { return }
            naming = true
            try? await Task.sleep(for: .milliseconds(1200))
            guard setup.step == .settings else { return }
            model.announce(setup.summary, priority: .medium)
        }
    }

    private func create() {
        Task {
            guard let folder = await setup.create() else { return }
            let name = setup.name
            let imports = setup.linksCode && setup.codeRoot != nil && setup.importsScreens
            dismiss()
            model.announce("Created \(name)", afterSheet: true)
            model.open(folder)
            guard imports else { return }
            await model.opening?.value
            // Something else may have been opened instead.
            if model.core?.root.standardizedFileURL.path == folder.standardizedFileURL.path { model.importingScreens = true }
        }
    }

    private func open(_ project: String) {
        guard let root = setup.root else { return }
        dismiss()
        model.open(project.isEmpty ? root : root.appendingPathComponent(project))
    }

    private func heading(_ text: String) -> some View {
        Text(text)
            .font(.ui(.title2).weight(.semibold))
            .accessibilityAddTraits(.isHeader)
            .accessibilityFocused($atHeading)
    }

    private func note(_ text: String) -> some View {
        Text(text).font(.ui(.callout)).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
    }

    private func problem(_ text: String) -> some View {
        Label(text, systemImage: "exclamationmark.triangle.fill")
            .font(.ui(.callout))
            .foregroundStyle(.red)
            .fixedSize(horizontal: false, vertical: true)
    }

    // MARK: Folder

    private var folderStep: some View {
        VStack(alignment: .leading, spacing: 12) {
            heading("New Project")
            Text("Choose the folder your app is in. Screens looks there for the platforms it is made for and its design tokens, to suggest how to start.")
                .fixedSize(horizontal: false, vertical: true)
            note("Nothing is changed until you create the project. No app yet? Choose any folder.")
            if let text = setup.problem?.text { problem(text) }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(24)
    }

    private var lookingStep: some View {
        VStack(alignment: .leading, spacing: 12) {
            heading("New Project")
            HStack(spacing: 10) {
                ProgressView().controlSize(TextSize.control(.small)).accessibilityHidden(true)
                Text("Looking in “\(setup.root?.lastPathComponent ?? "")”…")
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(24)
    }

    // MARK: Settings

    private var settingsStep: some View {
        Form {
            Section {
                found
            } header: {
                heading("Found in “\(setup.root?.lastPathComponent ?? "")”")
            }
            Section("Project") { place }
            Section("Platforms") { platforms }
            Section("Design System") { designSystem }
            Section("Start With") { content }
        }
        .formStyle(.grouped)
        // Or Tab goes back and forth between the form, once it scrolls, and the buttons below.
        .focusSection()
        .frame(height: 480)
    }

    @ViewBuilder private var found: some View {
        if let text = setup.otherProblem { problem(text) }
        if let reply = setup.reply {
            ForEach(reply.found.projects, id: \.self) { project in
                LabeledContent {
                    Button("Open") { open(project) }.sizedButtons()
                        .accessibilityLabel("Open \(project.isEmpty ? "the project in this folder" : project)")
                } label: {
                    Text("There is already a Screens project here")
                    note(project.isEmpty ? "screens.json" : "\(project)/screens.json")
                }
            }
            if setup.foundApps.isEmpty {
                Text("No app was recognized in “\(setup.root?.lastPathComponent ?? "")”, so these are general defaults.")
                    .fixedSize(horizontal: false, vertical: true)
            }
            ForEach(setup.foundApps) { app in
                if setup.foundApps.count > 1 {
                    Toggle(isOn: Binding(get: { setup.uses(app) }, set: { setup.use(app, $0) })) { about(app) }
                        .toggleStyle(.checkbox)
                        // One has to stay.
                        .disabled(setup.uses(app) && setup.foundApps.filter(setup.uses).count == 1)
                } else {
                    VStack(alignment: .leading, spacing: 2) { about(app) }.accessibilityElement(children: .combine)
                }
            }
            if reply.found.truncated {
                note("This folder is large, so not all of it was looked at. Choose the app’s own folder to find more.")
            }
            if !reply.found.skipped.isEmpty {
                DisclosureGroup(reply.found.skipped.count == 1 ? "1 file couldn’t be read" : "\(reply.found.skipped.count) files couldn’t be read") {
                    ForEach(reply.found.skipped, id: \.path) { note("\($0.path): \($0.reason)") }
                }
            }
        }
    }

    @ViewBuilder private func about(_ app: SetupReply.App) -> some View {
        let platforms = app.platforms.isEmpty ? "doesn’t say its platforms" : app.platforms.map(\.label).formatted()
        Text("\(app.name.map { "\($0): " } ?? "")\(app.madeWith), \(platforms)")
        note("Found in \(app.file)")
    }

    @ViewBuilder private var place: some View {
        TextField("Name", text: $setup.name)
            .focused($naming)
            .accessibilityHint(setup.nameProblem ?? "")
        if let text = setup.nameProblem { problem(text) }
        LabeledContent("Folder") {
            HStack {
                Text((setup.folder as NSString).abbreviatingWithTildeInPath)
                    .lineLimit(2)
                    .truncationMode(.middle)
                    .textSelection(.enabled)
                    .help(setup.folder)
                Button("Change…") { setup.chooseParent() }.sizedButtons()
                    .accessibilityLabel("Change folder")
                    .accessibilityHint(setup.folderProblem ?? "")
            }
        }
        if let text = setup.folderProblem { problem(text) }
        if let codeRoot = setup.codeRoot {
            Toggle(isOn: $setup.linksCode) {
                Text("Link to the app’s code")
                note("Lets Screens check the source files that components name. Saved as codeRoot, “\(codeRoot)”.")
            }
            if setup.linksCode {
                Toggle(isOn: $setup.importsScreens) {
                    Text("Then choose screens to import")
                    note("Shows the app’s screens once the project is made, to have an agent draw the ones you pick.")
                }
            }
        }
    }

    @ViewBuilder private var platforms: some View {
        ForEach(Platform.allCases) { platform in
            let on = setup.chosenPlatforms.contains(platform)
            Toggle(isOn: Binding(get: { on }, set: { setup.design(for: platform, $0) })) {
                Text(platform.label)
                let sources = setup.sources(of: platform)
                if !sources.isEmpty { note("Found in \(sources.formatted())") }
            }
            .toggleStyle(.checkbox)
            // With an app, one has to stay.
            .disabled(on && setup.chosenPlatforms.count == 1 && !setup.foundApps.isEmpty)
        }
        if let first = setup.first, setup.chosenPlatforms.count > 1 {
            SizedPicker("Design first", selection: Binding(get: { first }, set: { setup.first = $0 }), value: first.label) {
                ForEach(setup.chosenPlatforms) { Text($0.label).tag($0) }
            }
        }
        if let suggested = setup.reply?.suggestion.setup {
            LabeledContent("First screen", value: "\(formatted(suggested.screen.width)) × \(formatted(suggested.screen.height)) points")
            LabeledContent("Breakpoints", value: suggested.breakpoints.isEmpty
                ? "Defaults" : suggested.breakpoints.map { "\($0.name) from \(formatted($0.minWidth))" }.formatted())
            LabeledContent("Smallest target", value: "\(formatted(suggested.minTouchTarget)) points")
        }
    }

    @ViewBuilder private var designSystem: some View {
        let files = setup.tokenFiles
        Picker("Tokens", selection: $setup.tokens) {
            if !files.isEmpty { Text("Import the app’s tokens").tag(ProjectSetup.Tokens.Kind.import) }
            Text("Use the starter tokens").tag(ProjectSetup.Tokens.Kind.starter)
            Text("Start without tokens").tag(ProjectSetup.Tokens.Kind.none)
        }
        .pickerStyle(.radioGroup)
        .labelsHidden()
        .accessibilityLabel("Tokens")
        if setup.tokens == .import {
            ForEach(files) { file in
                Toggle(isOn: Binding(get: { setup.imports(file) }, set: { setup.import(file, $0) })) {
                    Text(file.file)
                    if let light = setup.light(for: file) { note("The dark theme of \(light)") }
                    note((file.count == 1 ? "1 token" : "\(file.count) tokens")
                        + (file.skipped.isEmpty ? "" : ", and \(file.skipped.count) that can’t be imported"))
                }
                .toggleStyle(.checkbox)
                .help(file.skipped.joined(separator: "\n"))
            }
        }
        if let text = setup.tokensProblem { problem(text) }
        if let help = setup.reply?.suggestion.tokenHelp {
            note(help.text)
            if let url = URL(string: help.link) {
                Link("Bring In a Design System’s Tokens", destination: url)
                    .help("Opens the documentation in your browser")
            }
        }
    }

    @ViewBuilder private var content: some View {
        Picker("Screens", selection: $setup.content) {
            if setup.tokens == .starter {
                Text("Starter screens").tag(ProjectSetup.Content.starter)
                Text("A form").tag(ProjectSetup.Content.form)
                Text("A list").tag(ProjectSetup.Content.list)
            }
            Text("A blank screen").tag(ProjectSetup.Content.blank)
        }
        .pickerStyle(.radioGroup)
        .labelsHidden()
        .accessibilityLabel("Start with")
        if setup.tokens != .starter {
            note("The starter screens and templates need the starter tokens.")
        }
    }
}
