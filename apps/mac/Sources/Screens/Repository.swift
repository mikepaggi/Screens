import AppKit
import SwiftUI

/// Which repository the project uses, from the core's `git_status`.
struct GitHistory: Decodable, Equatable {
    /// The repository around a project that has its own local one.
    struct Surrounding: Decodable, Equatable, Identifiable {
        enum Choice: String, Decodable { case keep, later }
        let root: String
        let name: String
        /// What the person said when asked; nil when they haven't been.
        let choice: Choice?
        /// What only the project's own history has.
        let commits: Int
        let branches: Int
        let stashes: Int
        var id: String { root }

        /// "4 commits, 2 branches and 1 stash"; nil when there is nothing.
        var onlyLocal: String? {
            guard commits + stashes > 0 else { return nil }
            func count(_ n: Int, _ one: String, _ many: String) -> String? { n == 0 ? nil : n == 1 ? "1 \(one)" : "\(n) \(many)" }
            return [count(commits, "commit", "commits"), count(branches, "branch", "branches"), count(stashes, "stash", "stashes")]
                .compactMap { $0 }.formatted(.list(type: .and))
        }
    }
    struct Backup: Decodable, Equatable { let folder: String }
    /// The sync service a local history is in.
    struct Synced: Decodable, Equatable {
        /// Such as "iCloud Drive".
        let service: String
        /// Whether the person has seen the alert.
        let told: Bool

        var title: String { "\(service) syncs this project" }
        var advice: String {
            "\(service) copies its git history file by file, which can damage it, most of all when two computers use the project. "
                + "Move the project to a folder that isn’t synced, or add a remote and push to it."
        }
    }

    let root: String
    /// Made by Screens for this project alone, with no remote.
    let local: Bool
    let surrounding: Surrounding?
    let backup: Backup?
    let synced: Synced?

    var name: String { (root as NSString).lastPathComponent }
}

private struct ChooseReply: Decodable { let backup: GitHistory.Backup? }

// MARK: - Model

extension DocumentModel {
    /// Called once a project outside any repository has been given a local one
    /// of its own (`created`), didn't need one, or couldn't get one.
    func historyPrepared(_ created: Result<Bool, Error>) {
        switch created {
        case .success(let created):
            historyError = nil
            guard created else { return }
            historyNote = "Screens started a local history for this project. Nothing is committed yet."
            announce(historyNote!)
        case .failure(let error):
            let first = historyError == nil
            historyError = error.localizedDescription
            if first { announce("Couldn’t start a local history. \(error.localizedDescription)") }
        }
    }

    /// Opens the sheet once for a project that was moved into a repository.
    func askAboutRepository() {
        guard let around = git?.history?.surrounding, around.choice == nil else { return }
        repositoryChosen = false
        choosingRepository = around
    }

    /// Says once that a sync service can damage the local history. The
    /// repository sheet goes first; this then waits for the next time.
    func warnAboutSync() {
        guard choosingRepository == nil, let synced = git?.history?.synced, !synced.told else { return }
        syncWarning = synced
    }

    func syncWarningClosed() {
        syncWarning = nil
        guard let core else { return }
        Task {
            // Best effort: at worst it is said again.
            _ = try? await Core.remoteCall("git_told_synced", at: core.root, as: DoneReply.self)
            if self.core === core { refreshGit() }
        }
    }

    /// Uses the surrounding repository, keeps the local history, or puts it
    /// back after a switch. Returns why not when nothing changed.
    @discardableResult
    func chooseRepository(_ choice: String) async -> String? {
        let name = git?.history?.surrounding?.name ?? ""
        do {
            _ = try await inGit(.choosing) { core in
                try await Core.remoteCall("git_choose", ["choice": choice], at: core.root, as: ChooseReply.self)
            }
            // The last commit it knows may be in the other one.
            gitReader = core.map { GitReader($0.root) }
            repositoryChosen = true
            switch choice {
            case "switch": historyNote = "Now using the “\(name)” repository. The local history is in a backup."
            case "keep": historyNote = "This project keeps its own history."
            case "restore": historyNote = "The local history is back."
            default: return nil
            }
            announce(historyNote!, afterSheet: true)
            return nil
        } catch is CancellationError {
            return nil
        } catch {
            announce("Couldn’t change the repository. \(error.localizedDescription)")
            return error.localizedDescription
        }
    }

    /// Closing the sheet without an answer, also with Escape, is Not Now. The
    /// popover opens when there is something to see there.
    func repositorySheetClosed() {
        if !repositoryChosen, let around = git?.history?.surrounding, around.choice == nil { Task { await chooseRepository("later") } }
        if historyNote != nil { showingGit = true }
    }
}

// MARK: - Views

/// Which repository the project uses, in the changes popover, with what can
/// be changed about it.
struct HistoryRow: View {
    @ObservedObject var model: DocumentModel
    let history: GitHistory
    @State private var confirmRestore = false

    private var title: String {
        history.local ? "Local history, for this project only" : "In the “\(history.name)” repository"
    }

    private var detail: String? {
        if let note = model.historyNote { return note }
        guard let around = history.surrounding, around.choice != .keep else { return nil }
        return "The project is inside the “\(around.name)” repository, but doesn’t use it."
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 8) {
                Label(title, systemImage: history.local ? "internaldrive" : "folder")
                    .font(.ui(.callout))
                    .foregroundStyle(.secondary)
                    .lineLimit(2)
                    .help(history.root)
                Spacer(minLength: 0)
                if let around = history.surrounding {
                    Button("Change…") {
                        model.showingGit = false
                        model.choosingRepository = around
                    }
                    .accessibilityLabel("Change repository")
                    .help("Use the “\(around.name)” repository instead")
                }
                if let backup = history.backup {
                    Menu("Local History") {
                        Button("Show Backup in Finder") {
                            NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: backup.folder)])
                        }
                        Button("Put Back…") { confirmRestore = true }
                    }
                    .fixedSize()
                    .help("The history this project had before it used this repository")
                }
            }
            .sizedButtons()
            .controlSize(TextSize.control(.small))
            .disabled(model.gitBlocked)
            if let detail {
                Text(detail).font(.ui(.callout)).fixedSize(horizontal: false, vertical: true)
            }
            if let synced = history.synced {
                Label("\(synced.title). \(synced.advice)", systemImage: "exclamationmark.triangle")
                    .font(.ui(.callout))
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityLabel("Warning: \(synced.title). \(synced.advice)")
            }
        }
        .confirmationDialog("Put the local history back?", isPresented: $confirmRestore) {
            Button("Put Back") { Task { if let error = await model.chooseRepository("restore") { model.gitError = error } } }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("The project uses its own history again. Its files stay as they are, and so do commits already made in “\(history.name)”.")
        }
    }
}

/// Asks which repository to use, after a project with local history was moved
/// into another one.
struct RepositorySheet: View {
    @ObservedObject var model: DocumentModel
    let around: GitHistory.Surrounding
    @Environment(\.dismiss) private var dismiss
    /// Why the last try failed.
    @State private var failure: String?
    private var choosing: Bool { model.gitSync == .choosing }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("Use the “\(around.name)” repository?")
                .font(.ui(.headline))
                .accessibilityAddTraits(.isHeader)
            text("This project has a local history of its own, and is now inside another repository. While it keeps its own, git leaves its files out of “\(around.name)”.")
            Text(around.root)
                .font(.ui(.callout))
                .foregroundStyle(.secondary)
                .lineLimit(2)
                .truncationMode(.middle)
                .accessibilityLabel("Repository folder: \(around.root)")
            option("Use “\(around.name)”", "folder",
                   "Your files stay as they are, and show up as new files to commit there. "
                   + (around.onlyLocal.map { "The local history (\($0)) moves to a backup, which you can put back." }
                      ?? "The local history has no commits yet."))
            option("Keep separate history", "internaldrive", "Nothing changes. You can switch later in Changes.")
            if let failure {
                Label(failure.prefix(1).uppercased() + failure.dropFirst(), systemImage: "exclamationmark.triangle")
                    .foregroundStyle(.red)
                    .font(.ui(.callout))
                    .textSelection(.enabled)
                    .fixedSize(horizontal: false, vertical: true)
            }
            if choosing, model.gitSyncSlow {
                HStack(spacing: 8) {
                    ProgressView().controlSize(TextSize.control(.small)).accessibilityHidden(true)
                    Text(GitSync.choosing.title).foregroundStyle(.secondary)
                }
            }
            // Side by side, or stacked when large text needs the room.
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 8) { notNow; Spacer(); keep; use }
                VStack(alignment: .trailing, spacing: 8) { use; keep; notNow }.frame(maxWidth: .infinity, alignment: .trailing)
            }
        }
        .padding(20)
        .followsTextSize()
        .frame(width: TextSize.panel(460, growth: 0.6))
        .disabled(choosing && model.gitSyncSlow)
        .interactiveDismissDisabled(choosing)
    }

    private var notNow: some View {
        Button("Not Now") { dismiss() }.sizedButtons().keyboardShortcut(.cancelAction)
    }
    private var keep: some View {
        Button("Keep Separate") { choose("keep") }.sizedButtons()
    }
    private var use: some View {
        Button("Use “\(around.name)”") { choose("switch") }.sizedButtons(prominent: true).keyboardShortcut(.defaultAction)
    }

    private func choose(_ choice: String) {
        Task {
            failure = await model.chooseRepository(choice)
            if failure == nil { dismiss() }
        }
    }

    private func text(_ words: String) -> some View {
        Text(words).fixedSize(horizontal: false, vertical: true)
    }

    private func option(_ title: String, _ symbol: String, _ detail: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Image(systemName: symbol).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(title).fontWeight(.semibold)
                text(detail).foregroundStyle(.secondary)
            }
        }
        .accessibilityElement(children: .combine)
    }
}
