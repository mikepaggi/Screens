import Foundation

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
