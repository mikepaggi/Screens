import Foundation

/// The project folder's git state, from the core's `git_status`.
struct GitStatus: Decodable, Equatable {
    struct Change: Decodable, Identifiable, Hashable {
        enum State: String, Decodable { case modified, added, deleted, renamed, conflicted }
        enum Kind: String, Decodable { case project, screen, component, tokens, template, strings, section, other }
        let path: String
        let oldPath: String?
        let state: State
        let kind: Kind
        let staged: Bool
        let added: Int
        let removed: Int
        var id: String { path }

        /// "3 lines added, 1 removed", for VoiceOver.
        var linesTitle: String { GitStatus.linesTitle(added, removed) }

        /// The file's name without folder or `.json`, such as `home`.
        var name: String {
            let file = (path as NSString).lastPathComponent
            return file.replacingOccurrences(of: ".tokens.json", with: "").replacingOccurrences(of: ".json", with: "").replacingOccurrences(of: ".arb", with: "")
        }

        /// What the file is, for people: "Screen home", "Project settings".
        var title: String {
            switch kind {
            case .project: "Project settings"
            case .screen: "Screen \(name)"
            case .component: "Component \(name)"
            case .tokens: "Tokens \(name)"
            case .template: "Template \(name)"
            case .strings: "Strings \(name)"
            case .section: "Section \(name)"
            case .other: (path as NSString).lastPathComponent
            }
        }

        /// The change in words, which VoiceOver reads and the row shows
        /// beside its symbol, so the state never relies on color.
        var stateTitle: String {
            switch state {
            case .modified: "Modified"
            case .added: "New"
            case .deleted: "Deleted"
            case .renamed: "Renamed"
            case .conflicted: "Conflict"
            }
        }
    }

    let repo: Bool
    let error: String?
    /// Which repository it is.
    let history: GitHistory?
    let branch: String?
    let upstream: String?
    /// Without an upstream, where a first push goes; nil when there is no remote.
    let remote: String?
    let ahead: Int
    let behind: Int
    let initial: Bool
    /// Whether the project itself isn't in the last commit yet.
    let newProject: Bool
    let changes: [Change]
    /// Lines added and removed across every change.
    let added: Int
    let removed: Int

    private enum Keys: String, CodingKey { case repo, error, history, branch, upstream, remote, ahead, behind, initial, newProject, changes, added, removed }
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Keys.self)
        repo = try c.decode(Bool.self, forKey: .repo)
        error = try c.decodeIfPresent(String.self, forKey: .error)
        history = try c.decodeIfPresent(GitHistory.self, forKey: .history)
        branch = try c.decodeIfPresent(String.self, forKey: .branch)
        upstream = try c.decodeIfPresent(String.self, forKey: .upstream)
        remote = try c.decodeIfPresent(String.self, forKey: .remote)
        ahead = try c.decodeIfPresent(Int.self, forKey: .ahead) ?? 0
        behind = try c.decodeIfPresent(Int.self, forKey: .behind) ?? 0
        initial = try c.decodeIfPresent(Bool.self, forKey: .initial) ?? false
        newProject = try c.decodeIfPresent(Bool.self, forKey: .newProject) ?? false
        changes = try c.decodeIfPresent([Change].self, forKey: .changes) ?? []
        added = try c.decodeIfPresent(Int.self, forKey: .added) ?? 0
        removed = try c.decodeIfPresent(Int.self, forKey: .removed) ?? 0
    }

    /// When the state could not be read.
    init(unreadable error: String) {
        repo = false
        self.error = error
        (history, branch, upstream, remote) = (nil, nil, nil, nil)
        (ahead, behind, added, removed) = (0, 0, 0, 0)
        initial = false
        newProject = false
        changes = []
    }

    static func linesTitle(_ added: Int, _ removed: Int) -> String {
        func lines(_ n: Int) -> String { n == 1 ? "1 line" : "\(n) lines" }
        switch (added, removed) {
        case (0, 0): return "No line changes"
        case (_, 0): return "\(lines(added)) added"
        case (0, _): return "\(lines(removed)) removed"
        default: return "\(lines(added)) added, \(removed) removed"
        }
    }

    /// "main", or "No branch" when a commit is checked out on its own.
    var branchTitle: String { branch ?? "No branch" }

    /// "3 changed files", "No changes".
    var changesTitle: String {
        switch changes.count {
        case 0: "No changes"
        case 1: "1 changed file"
        default: "\(changes.count) changed files"
        }
    }

    /// "2 commits to push, 1 to pull". What there is to pull is as of the
    /// last time anything asked the remote.
    var syncTitle: String {
        guard upstream != nil else { return remote == nil ? "No remote to push to" : "Not pushed to \(remote!) yet" }
        func commits(_ n: Int) -> String { n == 1 ? "1 commit" : "\(n) commits" }
        switch (ahead, behind) {
        case (0, 0): return "Nothing to push"
        case (_, 0): return "\(commits(ahead)) to push"
        case (0, _): return "\(commits(behind)) to pull"
        default: return "\(commits(ahead)) to push, \(behind) to pull"
        }
    }
}

/// A push or pull in progress.
/// What the app is doing in git, one thing at a time.
enum GitSync {
    case pushing, pulling, committing, discarding, switching, merging, choosing

    var title: String {
        switch self {
        case .pushing: "Pushing…"
        case .pulling: "Pulling…"
        case .committing: "Committing…"
        case .discarding: "Discarding changes…"
        case .switching: "Switching branch…"
        case .merging: "Merging…"
        case .choosing: "Changing the repository…"
        }
    }

    var usesNetwork: Bool { self == .pushing || self == .pulling }
}

/// A branch the project can switch to, from the core's `git_branches`.
struct GitBranch: Decodable, Identifiable, Hashable {
    /// `main`, or `origin/main` for one that is only on a remote.
    let name: String
    let current: Bool
    let remote: Bool
    /// The other git worktree that has it checked out; git allows only one.
    let worktree: String?
    var id: String { name }
}

struct BranchesReply: Decodable { let branches: [GitBranch] }

private struct BranchReply: Decodable { let branch: String }

private struct PushReply: Decodable { let upstream: String; let commits: Int? }

private struct FetchReply: Decodable { let branch: String }

private struct PullReply: Decodable {
    let upstream: String
    let commits: Int
    /// Set when there is something to choose first; nothing was pulled then.
    let conflicts: GitConflicts?
    var title: String { "Pulled \(commits) commit\(commits == 1 ? "" : "s") from \(upstream)" }
}

private struct CommitReply: Decodable { let commit: String }

private struct DiscardReply: Decodable { let discarded: [String] }

// MARK: - Model

extension DocumentModel {
    /// A changed file's name as the sidebar shows it, such as "Home" for
    /// `screens/home.json`. A deleted screen keeps the name it had at the last
    /// commit; anything else that isn't loaded falls back to its file name.
    func gitTitle(_ change: GitStatus.Change) -> String {
        switch change.kind {
        case .screen:
            return project?.allScreens.first { $0.file == change.path }?.name
                ?? gitScreens.first { $0.path == change.path }?.name
                ?? change.name
        case .component:
            return project?.components.first { $0.file == change.path }?.name ?? change.name
        default:
            return change.title
        }
    }

    /// The name with what kind of file it is, for VoiceOver and dialogs:
    /// "Home screen", "Button component".
    func gitSpokenTitle(_ change: GitStatus.Change) -> String {
        switch change.kind {
        case .screen: "\(gitTitle(change)) screen"
        case .component: "\(gitTitle(change)) component"
        default: gitTitle(change)
        }
    }

    /// Reads the repo's state again, after the app changed something in git.
    /// `git` has it a moment later, or much later when git is slow.
    func refreshGit() { gitChecks.changed() }

    /// Whether anything open shows the branches and the screens that changed.
    var showsGitDetails: Bool { showingGit || showingPulls || comparing != nil }

    /// What the first look at a project's git state leads to. With a slow git
    /// that can be long after the project opened, so it waits for a moment
    /// when no key or click is meant for something else.
    func gitOpened() {
        guard let core else { return }
        Task {
            while self.core === core, isBusy { try? await Task.sleep(for: .milliseconds(500)) }
            guard self.core === core else { return }
            askAboutRepository()
            warnAboutSync()
        }
    }

    /// Whether a sheet, a popover, a text being typed or a drag has the
    /// person's attention.
    private var isBusy: Bool {
        gitSync != nil || showingGit || showingComments || Host.isInUse
    }

    /// "main, 2 changed files, 3 lines added", for VoiceOver.
    var gitSummary: String {
        guard let git else { return core == nil ? "Not in a git repository" : "Checking for changes" }
        guard git.repo else { return gitChecking ? "Checking for changes" : "Not in a git repository" }
        if let gitSync, gitSyncSlow { return "\(git.branchTitle), \(gitSync.title.dropLast().lowercased())" }
        if gitChecking { return "\(git.branchTitle), checking for changes" }
        guard !git.changes.isEmpty else { return "\(git.branchTitle), no changes" }
        return "\(git.branchTitle), \(git.changesTitle), \(GitStatus.linesTitle(git.added, git.removed))"
    }

    /// Whether the buttons for git wait for the last one. Not for one that is
    /// done in a moment, as that would take the keyboard focus from them.
    var gitBlocked: Bool { gitSync.map { $0.usesNetwork || gitSyncSlow } ?? false }

    /// Does one thing in git at a time, in the background. Throws a
    /// `CancellationError` when another project was opened in the meantime.
    func inGit<T>(_ kind: GitSync, _ work: @MainActor (Core) async throws -> T) async throws -> T {
        guard let core else { throw CancellationError() }
        if let gitSync {
            throw CoreError.message("git is still busy (\(gitSync.title.dropLast().lowercased())); try again in a moment")
        }
        gitSync = kind
        gitError = nil
        gitNote = nil
        if kind.usesNetwork { announce(kind.title) }
        let slow = Task {
            try await Task.sleep(for: .milliseconds(500))
            gitSyncSlow = true
            if !kind.usesNetwork { announce(kind.title) }
        }
        let result: Result<T, Error>
        do { result = .success(try await work(core)) } catch { result = .failure(error) }
        slow.cancel()
        guard self.core === core else { throw CancellationError() }
        gitSync = nil
        gitSyncSlow = false
        refreshGit()
        return try result.get()
    }

    /// Shows and says why something in git didn't work.
    private func gitFailed(_ what: String, _ error: Error) {
        guard !(error is CancellationError) else { return }
        gitError = error.localizedDescription
        announce("\(what). \(error.localizedDescription)")
    }

    /// Switches to a branch, with any uncommitted changes. When git refuses,
    /// nothing changes and the reason is in `gitError`.
    func gitSwitch(to branch: String) async {
        await changeBranch("git_switch", to: branch, done: "Switched to", failed: "Couldn’t switch branch")
    }

    /// Makes a branch from the current commit and switches to it. Returns
    /// false, with the reason in `gitError`, when git refuses.
    func gitCreateBranch(_ name: String) async -> Bool {
        await changeBranch("git_create_branch", to: name, done: "Created and switched to", failed: "Couldn’t create the branch")
    }

    @discardableResult
    private func changeBranch(_ command: String, to branch: String, done: String, failed: String) async -> Bool {
        do {
            let r = try await inGit(.switching) { core in
                try await changeFiles(core, command, ["branch": branch], as: BranchReply.self) { _ in "commit" }
            }
            announce("\(done) \(r.branch)")
            return true
        } catch {
            gitFailed(failed, error)
            return false
        }
    }

    /// Sends the branch's commits to its remote; a new branch is made there.
    func gitPush() {
        sync(.pushing, failed: "Couldn’t push") { core in
            let r = try await Core.remoteCall("git_push", at: core.root, as: PushReply.self)
            return switch r.commits {
            case nil: "Pushed to \(r.upstream)"
            case 0: "Nothing to push"
            case 1: "Pushed 1 commit to \(r.upstream)"
            case let n?: "Pushed \(n) commits to \(r.upstream)"
            }
        }
    }

    /// Brings in the remote's new commits. Uncommitted changes stay. When both
    /// sides changed the same things, nothing changes and the conflicts open.
    func gitPull() {
        sync(.pulling, failed: "Couldn’t pull") { [weak self] core in
            let fetched = try await Core.remoteCall("git_fetch", at: core.root, as: FetchReply.self)
            guard let self, self.core === core else { return nil }
            await gitChecks.fresh()
            guard self.core === core else { return nil }
            guard git?.branch == fetched.branch else {
                throw CoreError.message("the branch changed while pulling; pull again")
            }
            let r = try await changeFiles(core, "git_pull", as: PullReply.self) { $0.conflicts == nil ? "commit" : nil }
            if let conflicts = r.conflicts {
                showingGit = false
                self.conflicts = conflicts
                return conflicts.title
            }
            guard r.commits > 0 else { return "Up to date with \(r.upstream)" }
            return r.title
        }
    }

    /// Finishes a pull with a side picked for every conflict, by file and by
    /// clash. Returns why not when nothing was pulled.
    func gitResolve(_ conflicts: GitConflicts, _ choices: [String: [String: ConflictSide]]) async -> String? {
        let resolve: [String: Any] = ["mine": conflicts.mine, "theirs": conflicts.theirs,
                                      "choices": choices.mapValues { $0.mapValues(\.rawValue) }]
        do {
            let r = try await inGit(.merging) { core in
                try await changeFiles(core, "git_pull", ["resolve": resolve], as: PullReply.self) { $0.conflicts == nil ? "commit" : nil }
            }
            gitNote = r.title
            announce(r.title, afterSheet: true)
            return nil
        } catch is CancellationError {
            return nil
        } catch {
            announce("Couldn’t merge. \(error.localizedDescription)")
            return error.localizedDescription
        }
    }

    /// Runs a push or pull, and says how it went.
    private func sync(_ kind: GitSync, failed: String, _ work: @escaping @MainActor (Core) async throws -> String?) {
        guard gitSync == nil else { return }
        Task {
            do {
                gitNote = try await inGit(kind, work)
                // The sheet with the conflicts opens, and its list takes the keyboard.
                if let gitNote { announce(gitNote, movesFocus: conflicts != nil) }
            } catch {
                gitFailed(failed, error)
            }
        }
    }

    /// Commits every change in the project folder. Returns false, with the
    /// reason in `gitError`, when git refuses.
    @discardableResult
    func gitCommit(_ message: String) async -> Bool {
        do {
            let r = try await inGit(.committing) { core in
                try await changeFiles(core, "git_commit", ["message": message], as: CommitReply.self) { _ in nil }
            }
            // Unless the next one is being written already.
            if gitMessage == message { gitMessage = "" }
            let subject = message.split(separator: "\n").first.map(String.init) ?? message
            announce("Committed \(r.commit): \(subject)")
            return true
        } catch {
            gitFailed("Commit failed", error)
            return false
        }
    }

    /// Puts files back as they are in the last commit; nil discards every
    /// change. Shown like an agent's edit, and one undo step, but with no note
    /// about it.
    func gitDiscard(_ paths: [String]?) async {
        // Named before the discard, while the screen is still listed.
        let names = Dictionary(uniqueKeysWithValues: (git?.changes ?? []).map { ($0.path, gitSpokenTitle($0)) })
        do {
            let r = try await inGit(.discarding) { core in
                try await changeFiles(core, "git_discard", paths.map { ["paths": $0] } ?? [:], as: DiscardReply.self) { _ in "edit" }
            }
            let what = r.discarded.count == 1 ? "changes to \(names[r.discarded[0]] ?? r.discarded[0])" : "\(r.discarded.count) changes"
            announce("Discarded \(what). Undo to bring them back.")
            let message = gitMessage, core = core
            await gitChecks.fresh()
            // Nothing is left for the message to be about.
            if self.core === core, git?.changes.isEmpty ?? true, gitMessage == message { gitMessage = "" }
        } catch {
            gitFailed("Couldn’t discard", error)
        }
    }
}
