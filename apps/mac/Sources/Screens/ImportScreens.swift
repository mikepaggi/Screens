import SwiftUI

/// The screens of the app a project is for; `AppScreens` in the core.
struct AppScreens: Decodable, Sendable {
    struct App: Decodable, Identifiable, Sendable {
        let file: String
        let name: String?
        let madeWith: String
        /// They were worked out from the source.
        let guessed: Bool?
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

/// File > Import Screens from App: pick some of the app's screens, and copy a
/// request for an agent to draw them. The core finds them and writes the
/// request; the sheet only shows and copies.
struct ImportScreensSheet: View {
    @ObservedObject var model: DocumentModel
    @Environment(\.dismiss) private var dismiss
    @State private var found: Result<AppScreens, any Error>?
    @State private var chosen: Set<AppScreens.Screen.ID> = []
    /// How the last copy went, until the choice changes.
    @State private var status: Status?

    private enum Status {
        case copied, failed(String)
    }

    var body: some View {
        VStack(spacing: 0) {
            Form {
                Section {
                    note("Choose screens, then paste the request to an agent that is connected to this project. If none is, choose File > Connect an Agent first. The agent reads the app’s code and draws each screen in a section named Imported, for you to look over.")
                    note("Each screen uses some of your agent’s plan or credits, so try one first.")
                } header: {
                    Text("Import Screens from App")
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
        .followsTextSize()
        .frame(width: TextSize.panel(560, growth: 0.6), height: 520)
        .sheetName("Import Screens from App")
        .toolbar {
            ToolbarItem(placement: .cancellationAction) { Button("Done") { dismiss() }.sizedButtons() }
            ToolbarItem(placement: .confirmationAction) {
                Button("Copy for Agent") { Task { await copy() } }.sizedButtons(prominent: true).disabled(chosen.isEmpty)
            }
        }
        .onExitCommand { dismiss() }
        .onChange(of: chosen) { status = nil }
        .task { await look() }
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
