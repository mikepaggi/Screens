import Foundation

/// Reads the project's git state in the background and hands it to the model,
/// so the window never waits for git. A check can take long, such as when the
/// files of a synced folder have to be downloaded first.
///
/// There is one check at a time. An answer is dropped when another project was
/// opened meanwhile, or when the app has changed something in git since the
/// check began, such as with a commit; then it checks again.
@MainActor
final class GitChecks {
    private unowned let model: DocumentModel
    private(set) var running = false
    /// Counts what makes answers from before it out of date.
    private var changes = 0
    /// What the next check has to do first, and after.
    private var prepares = false, opens = false
    private var waiting: [CheckedContinuation<Void, Never>] = []
    private var slow: Task<Void, Never>?

    init(_ model: DocumentModel) { self.model = model }

    /// Starts over for a project that was just opened: gives it a history if
    /// it needs one, reads the state, then does what `gitOpened` does.
    func open() {
        // The check for the last project ends by itself; see `check`.
        running = false
        prepares = true
        opens = true
        // Those who wait for the last project's state wait for nothing.
        resume()
        changed()
    }

    /// Reads the state again after the app changed something in git.
    func changed() {
        changes += 1
        showWhenSlow()
        start()
    }

    /// Reads the state again. A check already under way will do.
    func start(preparing: Bool = false) {
        if preparing { prepares = true }
        // Git may be halfway through a switch; it is asked again after that.
        guard !running, !model.filesHeld, let core = model.core else { return }
        running = true
        Task {
            while await !check(core) {}
        }
    }

    /// Waits for a state read from now on, or for another project.
    func fresh() async {
        guard model.core != nil else { return }
        changed()
        await withCheckedContinuation { waiting.append($0) }
    }

    /// One check. False when it has to be done again.
    private func check(_ core: Core) async -> Bool {
        let began = changes
        if prepares {
            prepares = false
            let result = await Self.result { try await Core.localCall("git_prepare", at: core.root, as: PrepareReply.self) }
            guard model.core === core else { return true }
            model.historyPrepared(result.map(\.created))
        }
        let status = await Self.result { try await Core.localCall("git_status", at: core.root, as: GitStatus.self) }
        guard model.core === core else { return true }
        if model.filesHeld { return stop() }
        guard began == changes else { return false }
        show(status)
        if model.showsGitDetails, model.git?.repo == true {
            let branches = await Self.result { try await Core.localCall("git_branches", at: core.root, as: BranchesReply.self) }
            guard model.core === core else { return true }
            if model.filesHeld { return stop() }
            guard began == changes else { return false }
            if case .success(let r) = branches, r.branches != model.gitBranches { model.gitBranches = r.branches }
            let screens = await Self.result { try await Core.localCall("git_screens", at: core.root, as: ScreensReply.self) }
            guard model.core === core else { return true }
            if model.filesHeld { return stop() }
            guard began == changes else { return false }
            if case .success(let r) = screens, r.screens != model.gitScreens { model.gitScreens = r.screens }
        }
        guard !prepares else { return false }
        running = false
        return true
    }

    private func stop() -> Bool {
        running = false
        return true
    }

    private func show(_ result: Result<GitStatus, Error>) {
        let new = switch result {
        case .success(let status): status
        case .failure(let error): GitStatus(unreadable: error.localizedDescription)
        }
        slow?.cancel()
        slow = nil
        if new != model.git { model.git = new }
        if model.gitChecking {
            model.gitChecking = false
            // Its words were in the popover, so say what they became.
            if model.showingGit { model.announce("Changes: \(model.gitSummary)", priority: .medium) }
        }
        resume()
        if opens {
            opens = false
            model.gitOpened()
        }
    }

    /// Says that it is checking only when that takes a while, so the button
    /// doesn't flicker after every commit.
    private func showWhenSlow() {
        guard slow == nil else { return }
        slow = Task {
            try? await Task.sleep(for: .milliseconds(500))
            if !Task.isCancelled { model.gitChecking = true }
        }
    }

    private func resume() {
        let done = waiting
        waiting = []
        done.forEach { $0.resume() }
    }

    private static func result<T>(_ work: () async throws -> T) async -> Result<T, Error> {
        do { return .success(try await work()) } catch { return .failure(error) }
    }
}

struct PrepareReply: Decodable { let created: Bool }
