import SwiftUI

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

/// "1 token", "3 tokens".
func counted(_ n: Int, _ noun: String) -> String { "\(n) \(noun)\(n == 1 ? "" : "s")" }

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

/// The name of what is shown from the library, a line about it, and the way
/// back to the screen.
struct LibraryHeader<Icon: View>: View {
    @ObservedObject var model: DocumentModel
    let title: String
    let detail: String
    @ViewBuilder let icon: Icon

    var body: some View {
        // The button goes below in large text, where it would squeeze the name.
        let layout = TextSize.stacks ? AnyLayout(VStackLayout(alignment: .leading, spacing: 8)) : AnyLayout(HStackLayout(spacing: 12))
        layout {
            VStack(alignment: .leading, spacing: 2) {
                Label { Text(title) } icon: { icon }
                    .font(.ui(.headline))
                Text(detail).font(.ui(.subheadline)).foregroundStyle(.secondary)
            }
            .lineLimit(TextSize.stacks ? 3 : 1)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("\(title), \(detail.lowercasedFirst)")
            .accessibilityAddTraits(.isHeader)
            if !TextSize.stacks { Spacer(minLength: 0) }
            if let screen = model.reply?.screen.name {
                Button("Back to \(screen)") { model.closeLibraryItem() }
                    .sizedButtons()
                    .lineLimit(1)
                    .help("Show the screen that was open (Escape)")
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 16)
        .padding(.vertical, 10)
    }
}

/// A row of the lists below: its words, and what is beside them.
struct LibraryRow<Icon: View>: View {
    let title: String
    var detail: String?
    var trailing: String?
    /// What VoiceOver says for the title, when that needs the heading.
    var spoken: String?
    @ViewBuilder let icon: Icon

    var body: some View {
        // Large text puts the value below, where it has room.
        let layout = TextSize.stacks ? AnyLayout(VStackLayout(alignment: .leading, spacing: 1)) : AnyLayout(HStackLayout(alignment: .firstTextBaseline, spacing: 12))
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            icon
            layout {
                VStack(alignment: .leading, spacing: 1) {
                    Text(title).font(.ui())
                    if let detail { Text(detail).font(.ui(.caption1)).foregroundStyle(.secondary) }
                }
                if !TextSize.stacks { Spacer(minLength: 0) }
                if let trailing {
                    Text(trailing).font(.ui()).monospacedDigit().foregroundStyle(.secondary)
                        .multilineTextAlignment(TextSize.stacks ? .leading : .trailing)
                }
            }
        }
        .spokenRow(spoken ?? title, trailing, detail)
    }
}

@MainActor private func listHeading(_ title: String) -> some View {
    Text(title).font(.control(.subheadline).map { $0.weight(.semibold) }).accessibilityAddTraits(.isHeader)
}

/// The design system the project uses: its files, and what it varies. Its
/// tokens and components are in the sidebar.
struct DesignSystemView: View {
    @ObservedObject var model: DocumentModel
    let system: DesignSystemInfo

    private var summary: String {
        "\(counted(system.tokens, "token")), \(counted(model.project?.components.count ?? 0, "component"))"
    }

    var body: some View {
        VStack(spacing: 0) {
            LibraryHeader(model: model, title: system.title, detail: summary) {
                Image(systemName: "swatchpalette").foregroundStyle(.secondary)
            }
            Divider()
            if system.files.isEmpty, system.library == nil {
                SizedUnavailableView("No tokens yet", systemImage: "swatchpalette",
                                     text: "Add a DTCG token file to the project’s tokens folder, or make a token from a value in the inspector.") {
                    Button("Attach Design System…") { model.chooseLibrary() }.sizedButtons()
                }
            } else {
                list
            }
        }
        .followsTextSize()
        .background(Color(nsColor: .windowBackgroundColor), ignoresSafeAreaEdges: .all)
        .onExitCommand { model.closeLibraryItem() }
        .onAppear { model.announce("Showing \(system.fullTitle), \(summary)") }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(system.fullTitle)
    }

    private var list: some View {
        List {
            if let about = system.description { Text(about).font(.ui()) }
            LibrarySection(model: model, library: system.library)
            if !system.files.isEmpty {
                Section {
                    if let resolver = system.resolver {
                        LibraryRow(title: resolver, detail: "Says which token files to use") { file }
                    }
                    ForEach(system.files) { row in
                        LibraryRow(title: row.file, trailing: counted(row.tokens, "token")) { file }
                    }
                } header: { listHeading("Files") }
            }
            let collections = model.project?.collections ?? []
            if !collections.isEmpty {
                Section {
                    ForEach(collections) { c in
                        LibraryRow(title: c.title, detail: c.description,
                                   trailing: c.modes.map { modeTitle($0) + ($0 == c.default ? " (default)" : "") }.joined(separator: ", ")) {
                            Image(systemName: "circle.lefthalf.filled").foregroundStyle(.secondary).font(.ui(upTo: 1.5))
                        }
                    }
                } header: { listHeading("Modes") }
            }
        }
        .listStyle(.inset)
        .accessibilityLabel("Files and modes")
    }

    private var file: some View { Image(systemName: "doc").foregroundStyle(.secondary).font(.ui(upTo: 1.5)) }
}

/// What the canvas shows while a token is picked in the library: its value in
/// each mode, and what uses it. Opening a use goes to its layer.
struct TokenView: View {
    @ObservedObject var model: DocumentModel
    let token: TokenInfo
    let canvas: CanvasRef

    private enum Item: Hashable {
        case value(collection: String, mode: String)
        case current
        case token(String)
        case use(place: String, TokenReply.Place.Use)
    }

    private struct Row: Hashable { let place: String, use: TokenReply.Place.Use }

    @State private var reply: TokenReply?
    @State private var problem: String?
    @State private var picked: Item?
    @AppStorage("colorFormat") private var format: ColorFormat = .authored

    var body: some View {
        VStack(spacing: 0) {
            LibraryHeader(model: model, title: token.name, detail: reply?.summary ?? "") {
                if token.hex != nil { Swatch(token: token) } else { Image(systemName: "swatchpalette").foregroundStyle(.secondary) }
            }
            Divider()
            if let reply { list(reply) } else if let problem {
                SizedUnavailableView("Can’t show this", systemImage: "exclamationmark.triangle", text: problem)
            }
            Spacer(minLength: 0)
        }
        .followsTextSize()
        .background(Color(nsColor: .windowBackgroundColor), ignoresSafeAreaEdges: .all)
        .onExitCommand { model.closeLibraryItem() }
        .onAppear {
            load()
            if let reply { model.announce("Showing \(token.name) token, \(reply.summary.lowercasedFirst)") }
        }
        .onChange(of: model.revision) { load() }
        // Values in another mode, or changed in the file.
        .onChange(of: model.tokens) { load() }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("\(token.name) token")
    }

    private var isOverridden: Bool { model.project?.designSystem.library?.overrides.contains(token.path) == true }

    private func list(_ reply: TokenReply) -> some View {
        List(selection: $picked) {
            Section {
                value(reply.token, title: "Value").tag(Item.current)
                if let how = reply.token.info.inferred {
                    Text("This value was inferred, not read from the design system: \(how). Check it, as contrast checks can only be as right as the colors.")
                        .font(.ui()).fixedSize(horizontal: false, vertical: true).selectionDisabled()
                }
                if let about = reply.token.description { Text(about).font(.ui()).selectionDisabled() }
                if isOverridden {
                    Text("The project’s own value, used in place of the shared design system’s.").font(.ui()).selectionDisabled()
                }
            } header: { listHeading("In view") }
            ForEach(reply.collections) { collection in
                Section {
                    ForEach(collection.values, id: \.mode) { row in
                        Group {
                            if let at = row.token {
                                value(at, title: modeTitle(row.mode))
                            } else {
                                LibraryRow(title: modeTitle(row.mode), trailing: "Not set") { EmptyView() }
                            }
                        }
                        .tag(Item.value(collection: collection.name, mode: row.mode))
                    }
                } header: { listHeading(modeTitle(collection.name)) }
            }
            if !reply.tokens.isEmpty {
                Section {
                    ForEach(reply.tokens, id: \.self) { path in
                        LibraryRow(title: tokenName(path)) {
                            if let info = model.tokens.first(where: { $0.path == path }), info.hex != nil { Swatch(token: info) }
                        }
                        .accessibilityHint("Press Return to open it")
                        .accessibilityActions { Button("Open") { open(.token(path)) } }
                        .tag(Item.token(path))
                    }
                } header: { listHeading("Tokens that refer to it") }
            }
            ForEach(reply.uses) { place in
                Section {
                    // By place too: layers in two places can have the same id
                    // and field, and the list would show one for the other.
                    ForEach(place.layers.map { Row(place: place.id, use: $0) }, id: \.self) { row in
                        let use = row.use, item = Item.use(place: place.id, use)
                        let title = use.name ?? use.id ?? "Screen background"
                        LibraryRow(title: title, detail: detail(use), spoken: "\(title), in \(place.title)") { EmptyView() }
                            .accessibilityHint(place.kind == .template ? "" : "Press Return to open it")
                            .accessibilityActions { if place.kind != .template { Button("Open") { open(item) } } }
                            .tag(item)
                    }
                } header: { listHeading(place.title) }
            }
        }
        .listStyle(.inset)
        .contextMenu(forSelectionType: Item.self) { items in
            if let item = items.first, let name = destination(item) { Button("Open \(name)") { open(item) } }
        } primaryAction: { items in
            open(items.first)
        }
        .accessibilityLabel("Values and uses of \(token.name)")
    }

    private func value(_ at: TokenReply.At, title: String) -> some View {
        LibraryRow(title: title, detail: [at.alias.map { "From \(tokenName($0))" }, at.file].compactMap { $0 }.joined(separator: ", in "),
                   trailing: at.value(in: format)) {
            if at.info.hex != nil { Swatch(token: at.info) }
        }
    }

    /// "Padding top, at md".
    private func detail(_ use: TokenReply.Place.Use) -> String {
        let field = fieldTitle(use.field)
        guard let at = use.at, !at.isEmpty else { return field }
        return "\(field), only set at \(at.map { $0.replacingOccurrences(of: "=", with: ": ") }.joined(separator: ", "))"
    }

    /// What Return opens, if anything.
    private func destination(_ item: Item) -> String? {
        switch item {
        case .current: reply?.token.alias
        case .value(let collection, let mode): alias(collection, mode)
        case .token(let path): path
        case .use(let id, _): place(id).flatMap { $0.kind == .template ? nil : $0.title }
        }
    }

    private func alias(_ collection: String, _ mode: String) -> String? {
        reply?.collections.first { $0.name == collection }?.values.first { $0.mode == mode }?.token?.alias
    }

    private func place(_ id: String) -> TokenReply.Place? { reply?.uses.first { $0.id == id } }

    private func open(_ item: Item?) {
        guard let item, let destination = destination(item) else { return NSSound.beep() }
        guard case .use(let id, let use) = item, let place = place(id) else {
            model.libraryItem = .token(destination)
            return
        }
        if place.kind == .component {
            model.componentID = place.placeID
            return
        }
        model.show(layer: use.id, named: use.name ?? use.id ?? place.name, on: place.placeID, at: use.at?.first)
        // The canvas is hidden until SwiftUI has taken this view away.
        DispatchQueue.main.async { [canvas] in
            if let view = canvas.view { view.window?.makeFirstResponder(view) }
        }
    }

    private func load() {
        guard let core = model.core else { return }
        do {
            reply = try core.call(["cmd": "token", "token": token.path, "modes": model.tokenModes], as: TokenReply.self)
            problem = nil
        } catch {
            reply = nil
            problem = error.localizedDescription
        }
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

/// The inspector for a token picked in the library.
struct TokenSection: View {
    let token: TokenInfo

    var body: some View {
        Section(token.name) {
            LabeledContent("Type", value: token.type.map(fieldTitle) ?? "Not given")
            LabeledContent("Reference") { Text(token.reference).textSelection(.enabled) }
            Button("Copy Reference") { token.copyReference() }.sizedButtons()
        }
        Section("Meant for") {
            if token.fields.isEmpty {
                Text(token.scopes?.isEmpty == true ? "Other tokens only" : "No field in particular").foregroundStyle(.secondary)
            }
            ForEach(token.fields, id: \.self) { Text(fieldTitle($0)) }
        }
    }
}

/// The inspector for the design system.
struct DesignSystemSection: View {
    let project: ProjectInfo

    var body: some View {
        Section(project.designSystem.title) {
            LabeledContent("Source", value: project.designSystem.source)
            LabeledContent("Tokens", value: "\(project.designSystem.tokens)")
            LabeledContent("Components", value: "\(project.components.count)")
            LabeledContent("Raw colors and sizes", value: project.strictTokens == true ? "Not allowed" : "Allowed")
        }
    }
}

extension TokenInfo {
    func copyReference() {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(reference, forType: .string)
    }
}
