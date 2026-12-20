import AppKit
import SwiftUI

// MARK: - Replies

/// The project folder's git state, from the core's `git_status`.
struct GitStatus: Decodable, Equatable {
    struct Change: Decodable, Identifiable, Hashable {
        enum State: String, Decodable { case modified, added, deleted, renamed, conflicted }
        enum Kind: String, Decodable { case project, screen, component, tokens, template, other }
        let path: String
        let oldPath: String?
        let state: State
        let kind: Kind
        let staged: Bool
        var id: String { path }

        /// The file's name without folder or `.json`, such as `home`.
        var name: String {
            let file = (path as NSString).lastPathComponent
            return file.replacingOccurrences(of: ".tokens.json", with: "").replacingOccurrences(of: ".json", with: "")
        }

        /// What the file is, for people: "Screen home", "Project settings".
        var title: String {
            switch kind {
            case .project: "Project settings"
            case .screen: "Screen \(name)"
            case .component: "Component \(name)"
            case .tokens: "Tokens \(name)"
            case .template: "Template \(name)"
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
    let branch: String?
    let upstream: String?
    let ahead: Int
    let behind: Int
    let initial: Bool
    let changes: [Change]

    private enum Keys: String, CodingKey { case repo, error, branch, upstream, ahead, behind, initial, changes }
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Keys.self)
        repo = try c.decode(Bool.self, forKey: .repo)
        error = try c.decodeIfPresent(String.self, forKey: .error)
        branch = try c.decodeIfPresent(String.self, forKey: .branch)
        upstream = try c.decodeIfPresent(String.self, forKey: .upstream)
        ahead = try c.decodeIfPresent(Int.self, forKey: .ahead) ?? 0
        behind = try c.decodeIfPresent(Int.self, forKey: .behind) ?? 0
        initial = try c.decodeIfPresent(Bool.self, forKey: .initial) ?? false
        changes = try c.decodeIfPresent([Change].self, forKey: .changes) ?? []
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

    /// "2 to push, 1 to pull", or nil when in step with the upstream.
    var syncTitle: String? {
        guard upstream != nil else { return branch == nil ? nil : "Not pushed to a remote yet" }
        var parts: [String] = []
        if ahead > 0 { parts.append("\(ahead) commit\(ahead == 1 ? "" : "s") to push") }
        if behind > 0 { parts.append("\(behind) to pull") }
        return parts.isEmpty ? nil : parts.joined(separator: ", ")
    }
}

private struct DiffReply: Decodable { let diff: String }
private struct CommitReply: Decodable { let commit: String }
private struct DiscardReply: Decodable { let discarded: [String] }

// MARK: - Model

extension DocumentModel {
    /// Reads the repo's state again. Cheap enough to run on each outside
    /// change and when the changes popover opens.
    func refreshGit() {
        guard let core else { git = nil; return }
        let new = try? core.call(["cmd": "git_status"], as: GitStatus.self)
        if new != git { git = new }
    }

    func gitDiff(_ path: String) throws -> String {
        guard let core else { return "" }
        return try core.call(["cmd": "git_diff", "path": path], as: DiffReply.self).diff
    }

    /// Commits every change in the project folder. Returns false, with the
    /// reason in `gitError`, when git refuses.
    @discardableResult
    func gitCommit(_ message: String) -> Bool {
        guard let core else { return false }
        do {
            let r = try core.call(["cmd": "git_commit", "message": message], as: CommitReply.self)
            gitError = nil
            refreshGit()
            let subject = message.split(separator: "\n").first.map(String.init) ?? message
            announce("Committed \(r.commit): \(subject)")
            return true
        } catch {
            gitError = error.localizedDescription
            announce("Commit failed. \(error.localizedDescription)")
            return false
        }
    }

    /// Puts files back as they are in the last commit; nil discards every change.
    func gitDiscard(_ paths: [String]?) {
        guard let core else { return }
        do {
            var request: [String: Any] = ["cmd": "git_discard"]
            if let paths { request["paths"] = paths }
            let r = try core.call(request, as: DiscardReply.self)
            gitError = nil
            // Picked up like an agent's edit: shown, and one undo step.
            pollForChanges(quiet: true)
            refreshGit()
            let what = r.discarded.count == 1 ? "changes to \(r.discarded[0])" : "\(r.discarded.count) changes"
            announce("Discarded \(what). Undo to bring them back.")
        } catch {
            gitError = error.localizedDescription
            announce("Couldn’t discard. \(error.localizedDescription)")
        }
    }
}

// MARK: - Views

/// The window toolbar's git button: the branch, and how many files have
/// changed. Opens the changes popover.
struct GitToolbarButton: View {
    @ObservedObject var model: DocumentModel

    private var count: Int { model.git?.changes.count ?? 0 }

    var body: some View {
        Button { model.showingGit.toggle() } label: {
            HStack(spacing: 4) {
                Image(systemName: "arrow.triangle.branch")
                if let git = model.git, git.repo {
                    Text(git.branchTitle).lineLimit(1)
                    if count > 0 {
                        Text("\(count)")
                            .monospacedDigit()
                            .font(.caption.weight(.semibold))
                            .padding(.horizontal, 5)
                            .background(.quaternary, in: .capsule)
                    }
                }
            }
            .padding(.horizontal, 4)
        }
        .help("Changes (Option-Cmd-G): review, commit or discard changes in git")
        .accessibilityLabel("Changes")
        .accessibilityValue(accessibilityValue)
        .popover(isPresented: $model.showingGit, arrowEdge: .bottom) {
            GitPopover(model: model)
        }
        .disabled(model.project == nil)
    }

    private var accessibilityValue: String {
        guard let git = model.git, git.repo else { return "Not in a git repository" }
        return "\(git.branchTitle), \(git.changesTitle)"
    }
}

/// Changes in the project folder since the last commit, with a commit
/// message field and discard buttons.
struct GitPopover: View {
    @ObservedObject var model: DocumentModel
    @State private var message = ""
    @State private var expanded: String?
    @State private var confirmDiscard: DiscardTarget?
    @FocusState private var messageFocused: Bool

    /// One file, or every change.
    private struct DiscardTarget: Identifiable {
        let change: GitStatus.Change?
        var id: String { change?.path ?? "*" }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if let git = model.git, git.repo {
                header(git)
                Divider()
                if git.changes.isEmpty {
                    Text(git.initial ? "No files yet." : "No changes. Everything is committed.")
                        .foregroundStyle(.secondary)
                        .frame(maxWidth: .infinity, minHeight: 60)
                } else {
                    changeList(git)
                    commitBox(git)
                }
            } else {
                notARepo
            }
            if let error = model.gitError {
                Label(error, systemImage: "exclamationmark.triangle")
                    .foregroundStyle(.red)
                    .font(.callout)
                    .textSelection(.enabled)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(14)
        .frame(width: 400)
        .onAppear {
            model.gitError = nil
            model.refreshGit()
            messageFocused = !(model.git?.changes.isEmpty ?? true)
        }
        .confirmationDialog(confirmTitle, isPresented: Binding(get: { confirmDiscard != nil }, set: { if !$0 { confirmDiscard = nil } }),
                            presenting: confirmDiscard) { target in
            Button(target.change == nil ? "Discard All" : "Discard", role: .destructive) {
                model.gitDiscard(target.change.map { [$0.path] })
                if model.git?.changes.isEmpty ?? true { message = "" }
            }
            Button("Cancel", role: .cancel) {}
        } message: { target in
            Text(target.change?.state == .added
                 ? "The new file is deleted. Undo (⌘Z) brings it back."
                 : target.change == nil
                 ? "Every file goes back to how it was in the last commit, and new files are deleted. Undo (⌘Z) brings the changes back."
                 : "The file goes back to how it was in the last commit. Undo (⌘Z) brings the changes back.")
        }
    }

    private var confirmTitle: String {
        guard let target = confirmDiscard else { return "" }
        if let change = target.change { return "Discard changes to \(change.title)?" }
        return "Discard all \(model.git?.changes.count ?? 0) changes?"
    }

    private func header(_ git: GitStatus) -> some View {
        HStack(alignment: .firstTextBaseline) {
            Label(git.branchTitle, systemImage: "arrow.triangle.branch")
                .font(.headline)
            Spacer()
            if let sync = git.syncTitle {
                Text(sync).font(.caption).foregroundStyle(.secondary)
            }
        }
        .accessibilityElement(children: .combine)
    }

    private func changeList(_ git: GitStatus) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text(git.changesTitle).font(.subheadline.weight(.semibold))
                Spacer()
                Button("Discard All…") { confirmDiscard = DiscardTarget(change: nil) }
                    .controlSize(.small)
                    .help("Put every file back as it was in the last commit")
            }
            ScrollView {
                VStack(alignment: .leading, spacing: 2) {
                    ForEach(git.changes) { change in
                        ChangeRow(model: model, change: change, expanded: $expanded) {
                            confirmDiscard = DiscardTarget(change: change)
                        }
                    }
                }
            }
            .frame(maxHeight: expanded == nil ? 220 : 420)
            .accessibilityElement(children: .contain)
            .accessibilityLabel("Changed files")
        }
    }

    private func commitBox(_ git: GitStatus) -> some View {
        VStack(alignment: .trailing, spacing: 8) {
            TextField("Commit message", text: $message, prompt: Text("Describe the change"), axis: .vertical)
                .lineLimit(2...6)
                .textFieldStyle(.roundedBorder)
                .focused($messageFocused)
                .accessibilityLabel("Commit message")
            Button {
                if model.gitCommit(message) { message = "" }
            } label: {
                Text(git.changes.count == 1 ? "Commit 1 File" : "Commit \(git.changes.count) Files")
            }
            .keyboardShortcut(.return, modifiers: .command)
            .buttonStyle(.borderedProminent)
            .disabled(message.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            .help("Commit every change in this project (Cmd-Return)")
        }
    }

    private var notARepo: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("Not in a git repository").font(.headline)
            Text(model.git?.error ?? "Put the project folder in a git repository to review, commit and discard changes here.")
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
        .accessibilityElement(children: .combine)
    }
}

/// One changed file: what changed, a disclosure for its diff, and discard.
private struct ChangeRow: View {
    @ObservedObject var model: DocumentModel
    let change: GitStatus.Change
    @Binding var expanded: String?
    let discard: () -> Void
    @State private var diff: String?

    private var isExpanded: Bool { expanded == change.path }

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 8) {
                Button { toggle() } label: {
                    HStack(spacing: 8) {
                        Image(systemName: "chevron.right")
                            .rotationEffect(.degrees(isExpanded ? 90 : 0))
                            .font(.caption2.weight(.semibold))
                            .foregroundStyle(.secondary)
                            .frame(width: 10)
                        StateBadge(state: change.state)
                        VStack(alignment: .leading, spacing: 1) {
                            Text(change.title).lineLimit(1)
                            Text(change.oldPath.map { "\($0) → \(change.path)" } ?? change.path)
                                .font(.caption)
                                .foregroundStyle(.secondary)
                                .lineLimit(1)
                                .truncationMode(.middle)
                        }
                        Spacer(minLength: 0)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("\(change.title), \(change.stateTitle)")
                .accessibilityValue(isExpanded ? "Showing changes" : "")
                .accessibilityHint(isExpanded ? "Hides the changes" : "Shows the changes")
                Button(action: discard) {
                    Image(systemName: "arrow.uturn.backward")
                }
                .buttonStyle(.borderless)
                .help("Discard changes to \(change.title)")
                .accessibilityLabel("Discard changes to \(change.title)")
            }
            .padding(.vertical, 3)
            .contextMenu {
                Button(isExpanded ? "Hide Changes" : "Show Changes") { toggle() }
                Button("Discard Changes…", action: discard)
                Divider()
                Button("Reveal in Finder") {
                    model.core.map { NSWorkspace.shared.activateFileViewerSelecting([$0.root.appendingPathComponent(change.path)]) }
                }
                .disabled(change.state == .deleted)
            }
            if isExpanded {
                DiffText(diff: diff ?? "")
                    .task(id: change) { load() }
            }
        }
        .accessibilityElement(children: .contain)
    }

    private func toggle() {
        expanded = isExpanded ? nil : change.path
    }

    private func load() {
        do { diff = try model.gitDiff(change.path) } catch { diff = error.localizedDescription }
    }
}

/// The change's symbol and letter, in a color that only adds to them.
private struct StateBadge: View {
    let state: GitStatus.Change.State

    var body: some View {
        let (symbol, color): (String, Color) = switch state {
        case .modified: ("pencil.circle.fill", .orange)
        case .added: ("plus.circle.fill", .green)
        case .deleted: ("minus.circle.fill", .red)
        case .renamed: ("arrow.right.circle.fill", .blue)
        case .conflicted: ("exclamationmark.triangle.fill", .yellow)
        }
        Image(systemName: symbol)
            .foregroundStyle(color)
            .accessibilityHidden(true)
    }
}

/// A unified diff, with added and removed lines marked by their `+` and `-`
/// as well as color. Long diffs are cut short.
private struct DiffText: View {
    let diff: String
    private static let maxLines = 400

    private var lines: [Substring] {
        diff.split(separator: "\n", omittingEmptySubsequences: false)
            .drop { !$0.hasPrefix("@@") }
            .prefix(Self.maxLines)
            .map { $0 }
    }

    var body: some View {
        ScrollView(.horizontal) {
            VStack(alignment: .leading, spacing: 0) {
                if lines.isEmpty {
                    Text(diff.isEmpty ? "No changes to show." : diff)
                        .foregroundStyle(.secondary)
                }
                ForEach(Array(lines.enumerated()), id: \.offset) { _, line in
                    Text(line.isEmpty ? " " : String(line))
                        .foregroundStyle(color(line))
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(background(line))
                }
            }
            .font(.system(.caption, design: .monospaced))
            .textSelection(.enabled)
            .padding(6)
        }
        .background(.background.secondary, in: .rect(cornerRadius: 6))
        .accessibilityElement(children: .combine)
        .accessibilityLabel("Changes")
    }

    private func color(_ line: Substring) -> Color {
        if line.hasPrefix("@@") { return .secondary }
        return .primary
    }

    private func background(_ line: Substring) -> Color {
        if line.hasPrefix("+") { return .green.opacity(0.18) }
        if line.hasPrefix("-") { return .red.opacity(0.18) }
        return .clear
    }
}
