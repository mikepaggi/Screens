import SwiftUI

/// The screens of the app a project is for; `AppScreens` in the core.
struct AppScreens: Decodable, Sendable {
    struct App: Decodable, Identifiable, Sendable {
        let file: String
        let name: String?
        let madeWith: String
        /// They were worked out from the source.
        let guessed: Bool?
        /// It runs in a browser, so its pages can be captured.
        let web: Bool?
        /// Why there are none.
        let note: String?
        let screens: [Screen]
        var id: String { file }
        var title: String { name.map { "\($0) (\(madeWith))" } ?? madeWith }
        var missing: [Screen] { screens.filter { $0.screen == nil } }
    }

    struct Screen: Decodable, Identifiable, Sendable {
        struct ID: Hashable { let source, route: String }
        let name: String
        let route: String
        let source: String
        /// The project's screen for it.
        let screen: String?
        var id: ID { ID(source: source, route: route) }
    }

    let apps: [App]
    let truncated: Bool

    /// What was found, for VoiceOver.
    var summary: String {
        let all = apps.flatMap(\.screens)
        let drawn = all.filter { $0.screen != nil }.count
        let found = all.isEmpty ? "No screens found" : all.count == 1 ? "Found 1 screen" : "Found \(all.count) screens"
        return drawn == 0 ? found : "\(found), \(drawn) in the project already"
    }
}

/// File > Import Screens from App: pick some of the app's screens, and capture
/// them from the running app, if it is a web app, or copy a request for an agent
/// to draw them. The core finds them and writes the request.
struct ImportScreensSheet: View {
    @ObservedObject var model: DocumentModel
    @Environment(\.dismiss) private var dismiss
    @State private var found: Result<AppScreens, any Error>?
    @State private var chosen: Set<AppScreens.Screen.ID> = []
    /// How the last copy went, until the choice changes.
    @State private var status: Status?
    @AppStorage("captureAddress") private var address = "http://localhost:3000"
    /// The app in a browser, once it is opened.
    @State private var capture: PageCapture?

    private enum Status {
        case copied, failed(String)
    }

    var body: some View {
        Group {
            if let capture { capturing(capture) } else { list }
        }
        .followsTextSize()
        .sheetName("Import Screens from App")
        .onExitCommand { dismiss() }
        .onDisappear { capture?.stop() }
        .task { await look() }
    }

    private func capturing(_ capture: PageCapture) -> some View {
        CapturePagesView(capture: capture)
            .frame(height: Self.captureHeight)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Done") { dismiss() }.sizedButtons() }
                // Neither is the default: Return belongs to the page's own forms.
                ToolbarItem { CaptureButtons(capture: capture) }
            }
    }

    /// As much of a phone's height as there is room for below the window's title bar.
    private static var captureHeight: CGFloat {
        guard let window = NSApp.mainWindow, let screen = window.screen else { return 640 }
        let room = window.frame.maxY - screen.visibleFrame.minY - 140
        return min(844, max(480, room))
    }

    private var list: some View {
        VStack(spacing: 0) {
            Form {
                Section {
                    note("Choose screens below, then capture them from the running app or have an agent draw them. They go in a section named Imported, for you to look over.")
                } header: {
                    Text("Import Screens from App")
                }
                if capturable { browserSection }
                Section("With an Agent") {
                    note("Copy the request, then paste it to an agent that is connected to this project. If none is, choose File > Connect an Agent first. The agent reads the app’s code. Each screen uses some of its plan or credits, so try one first.")
                }
                switch found {
                case .success(let found):
                    if found.apps.isEmpty { Section { Text("No app was found in the code this project is linked to.").font(.ui()) } }
                    ForEach(found.apps) { section($0) }
                    if found.truncated { Section { note("The app has more files than Screens looks through, so some screens can be missing.") } }
                case .failure(let error):
                    Section { Text(sentence(error)).font(.ui()).textSelection(.enabled).fixedSize(horizontal: false, vertical: true) }
                case nil:
                    Section { ProgressView("Looking for the app’s screens").controlSize(.small).font(.ui()) }
                }
            }
            .formStyle(.grouped)
            .focusSection()
            if let status { line(status).padding(.horizontal, 20).padding(.vertical, 8) }
        }
        .frame(width: TextSize.panel(560, growth: 0.6), height: 620)
        .toolbar {
            ToolbarItem(placement: .cancellationAction) { Button("Done") { dismiss() }.sizedButtons() }
            ToolbarItem(placement: .confirmationAction) {
                Button("Copy for Agent") { Task { await copy() } }.sizedButtons(prominent: true).disabled(chosen.isEmpty)
            }
        }
        .onChange(of: chosen) { status = nil }
    }

    /// Unless the project is only for apps that don't run in a browser.
    private var capturable: Bool {
        switch found {
        case .success(let found): found.apps.isEmpty || found.apps.contains { $0.web == true }
        case .failure: true
        case nil: false
        }
    }

    private var browserSection: some View {
        Section("From the Running App") {
            note("Start the app yourself, and give its address. Screens opens it here, where you can sign in, and captures the pages as they look then.")
            Label("What a page shows goes in the project’s files and to git, with any real names and numbers on it. Use made-up data where you can. Passwords you type are never captured.", systemImage: "hand.raised")
                .font(.ui(.callout)).fixedSize(horizontal: false, vertical: true)
            TextField("Address", text: $address, prompt: Text("http://localhost:3000")).onSubmit(openApp)
            Button("Open App", action: openApp).sizedButtons().disabled(PageCapture.url(address) == nil)
        }
    }

    private func openApp() {
        guard let url = PageCapture.url(address) else { return }
        var screens: [AppScreens.Screen] = []
        if case .success(let found) = found {
            screens = found.apps.filter { $0.web == true }.flatMap(\.screens).filter { chosen.contains($0.id) }
        }
        capture = PageCapture(model, address: url, screens: screens)
        model.announce("Opening the app", priority: .medium, movesFocus: true)
    }

    private func section(_ app: AppScreens.App) -> some View {
        Section {
            if let text = app.note { note(text) }
            if app.guessed == true {
                note("Worked out from the source, so some can be missing, and some can be only a part of a screen.")
            }
            if app.missing.count > 1 {
                let ids = Set(app.missing.map(\.id))
                let all = ids.isSubset(of: chosen)
                Button(all ? "Deselect All" : "Select All") {
                    if all { chosen.subtract(ids) } else { chosen.formUnion(ids) }
                }
                .sizedButtons()
                .accessibilityLabel("\(all ? "Deselect" : "Select") all of \(app.title)")
            }
            ForEach(app.screens) { row($0) }
        } header: {
            Text(app.title)
        }
    }

    @ViewBuilder private func row(_ screen: AppScreens.Screen) -> some View {
        let place = screen.source.hasSuffix(".swift") ? "\(screen.route) in \(screen.source)" : screen.source
        if screen.screen != nil {
            HStack(alignment: .firstTextBaseline) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(screen.name).font(.ui())
                    note(place)
                }
                Spacer()
                Label("In the project", systemImage: "checkmark").font(.ui(.callout)).foregroundStyle(.secondary)
            }
            .spokenRow(screen.name, "in the project", place)
        } else {
            Toggle(isOn: Binding(get: { chosen.contains(screen.id) }, set: { on in
                if on { chosen.insert(screen.id) } else { chosen.remove(screen.id) }
            })) {
                Text(screen.name)
                note(place)
            }
            .toggleStyle(.checkbox)
        }
    }

    @ViewBuilder private func line(_ status: Status) -> some View {
        switch status {
        case .copied:
            Label("Copied. Paste it to your agent.", systemImage: "checkmark").font(.ui(.callout)).foregroundStyle(.secondary)
        case .failed(let why):
            Label(why, systemImage: "exclamationmark.triangle").font(.ui(.callout)).fixedSize(horizontal: false, vertical: true)
        }
    }

    private func note(_ text: String) -> some View {
        Text(text).font(.ui(.callout)).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
    }

    /// The core's errors start in lower case, to follow what failed.
    private func sentence(_ error: any Error) -> String {
        let text = error.localizedDescription
        return text.prefix(1).uppercased() + text.dropFirst()
    }

    private func look() async {
        guard let root = model.core?.root else { return }
        do {
            let screens = try await Core.remoteCall("app_screens", at: root, as: AppScreens.self)
            found = .success(screens)
            announceFound(screens.summary)
        } catch {
            found = .failure(error)
            announceFound(sentence(error))
        }
    }

    /// Starts with the sheet's name: this comes as the sheet opens, and
    /// VoiceOver would drop the name to say it. New Project may still have to
    /// say what it made, so it follows that.
    private func announceFound(_ message: String) {
        model.announce("Import Screens from App. \(message)", priority: .medium, follows: true, movesFocus: true)
    }

    private struct Request: Decodable, Sendable { let text: String }

    /// Copies what the core asks for, or says why it can't, such as when a
    /// screen was drawn in the meantime.
    private func copy() async {
        guard let root = model.core?.root, case .success(let found) = found else { return }
        let wanted = chosen
        // In the order of the list.
        let screens = found.apps.flatMap(\.screens).filter { wanted.contains($0.id) }
        do {
            let list = screens.map { ["source": $0.source, "route": $0.route] }
            let request = try await Core.remoteCall("import_request", ["screens": list], at: root, as: Request.self)
            // Another choice was made in the meantime.
            guard wanted == chosen else { return }
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(request.text, forType: .string)
            status = .copied
            model.announce(screens.count == 1 ? "Copied a request for 1 screen" : "Copied a request for \(screens.count) screens")
        } catch {
            guard wanted == chosen else { return }
            status = .failed(sentence(error))
            model.announce(sentence(error))
        }
    }
}

/// Captures the open page, or each one that was chosen.
private struct CaptureButtons: View {
    @ObservedObject var capture: PageCapture

    var body: some View {
        HStack {
            if !capture.remaining.isEmpty {
                Button("Capture \(capture.remaining.count) Chosen", action: capture.captureChosen).sizedButtons()
            }
            Button("Capture This Page", action: capture.captureThisPage).sizedButtons(prominent: true)
                .disabled(capture.page.url == nil || capture.page.isLoading)
        }
        .disabled(capture.isCapturing)
    }
}
