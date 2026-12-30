import AppKit
import SwiftUI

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
        ScrollView {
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
            // On macOS 26, Tab passes over what a form that scrolls by itself has
            // out of view, once it has been around. This one is always whole.
            .scrollDisabled(true)
            .fixedSize(horizontal: false, vertical: true)
        }
        // Or Tab goes back and forth between the form and the buttons below.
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
