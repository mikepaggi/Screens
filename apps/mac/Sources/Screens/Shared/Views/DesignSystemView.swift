import SwiftUI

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
                    #if os(macOS)
                    Button("Attach Design System…") { model.chooseLibrary() }.sizedButtons()
                    #endif
                }
            } else {
                list
            }
        }
        .onAppear { model.announce("Showing \(system.fullTitle), \(summary)") }
        .libraryPage(model, name: system.fullTitle)
    }

    private var list: some View {
        List {
            if let about = system.description { Text(about).font(.ui()) }
            #if os(macOS)
            LibrarySection(model: model, library: system.library)
            #else
            if let library = system.library {
                Section {
                    LibraryRow(title: library.path, detail: library.about) {
                        Image(systemName: library.isMissing ? "exclamationmark.triangle" : "folder").foregroundStyle(.secondary)
                    }
                } header: { listHeading("Shared folder") }
            }
            #endif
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
        .libraryList()
        .accessibilityLabel("Files and modes")
    }

    private var file: some View { Image(systemName: "doc").foregroundStyle(.secondary).font(.ui(upTo: 1.5)) }
}

/// What the canvas shows while a token is picked in the library: its value in
/// each mode, and what uses it. Opening a use goes to its layer.
struct TokenView<Holder: CanvasHolder>: View {
    @ObservedObject var model: DocumentModel
    let token: TokenInfo
    let canvas: Holder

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
                if token.hex != nil || token.curve != nil { TokenPicture(token: token) } else { Image(systemName: "swatchpalette").foregroundStyle(.secondary) }
            }
            Divider()
            if let reply { list(reply) } else if let problem {
                SizedUnavailableView("Can’t show this", systemImage: "exclamationmark.triangle", text: problem)
            }
            Spacer(minLength: 0)
        }
        .onAppear {
            load()
            if let reply { model.announce("Showing \(token.name) token, \(reply.summary.lowercasedFirst)") }
        }
        .onChange(of: model.revision) { load() }
        // Values in another mode, or changed in the file.
        .onChange(of: model.tokens) { load() }
        .libraryPage(model, name: "\(token.name) token")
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
            if !reply.tokens.isEmpty { referring(reply.tokens) }
            ForEach(reply.uses) { uses(in: $0) }
        }
        .libraryList()
        .contextMenu(forSelectionType: Item.self) { items in
            if let item = items.first, let name = destination(item) { Button("Open \(name)") { open(item) } }
        } primaryAction: { items in
            open(items.first)
        }
        .accessibilityLabel("Values and uses of \(token.name)")
    }

    private func referring(_ paths: [String]) -> some View {
        Section {
            ForEach(paths, id: \.self) { path in
                LibraryRow(title: tokenName(path), opens: true) {
                    if let info = model.tokens.first(where: { $0.path == path }) { TokenPicture(token: info) }
                }
                .accessibilityHint(opensHint)
                .accessibilityActions { Button("Open") { open(.token(path)) } }
                .tag(Item.token(path))
            }
        } header: { listHeading("Tokens that refer to it") }
    }

    private func uses(in place: TokenReply.Place) -> some View {
        Section {
            // By place too: layers in two places can have the same id
            // and field, and the list would show one for the other.
            ForEach(place.layers.map { Row(place: place.id, use: $0) }, id: \.self) { use($0.use, in: place) }
        } header: { listHeading(place.title) }
    }

    private func use(_ use: TokenReply.Place.Use, in place: TokenReply.Place) -> some View {
        let item = Item.use(place: place.id, use), opens = place.kind != .template
        let title = use.name ?? use.id ?? "Screen background"
        return LibraryRow(title: title, detail: detail(use), spoken: "\(title), in \(place.title)", opens: opens) { EmptyView() }
            .accessibilityHint(opens ? opensHint : "")
            .accessibilityActions { if opens { Button("Open") { open(item) } } }
            .tag(item)
    }

    private func value(_ at: TokenReply.At, title: String) -> some View {
        LibraryRow(title: title, detail: [at.alias.map { "From \(tokenName($0))" }, at.file].compactMap { $0 }.joined(separator: ", in "),
                   trailing: at.value(in: format), opens: at.alias != nil) {
            TokenPicture(token: at.info)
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
        guard let item, let destination = destination(item) else { return Host.beep() }
        guard case .use(let id, let use) = item, let place = place(id) else {
            model.libraryItem = .token(destination)
            return
        }
        if place.kind == .component {
            model.componentID = place.placeID
            return
        }
        model.show(layer: use.id, named: use.name ?? use.id ?? place.name, on: place.placeID, at: use.at?.first)
        canvas.takeOver()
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
