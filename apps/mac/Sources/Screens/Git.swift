import AppKit
import SwiftUI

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
                    Text(git.branchTitle).font(.control(upTo: 1.3)).lineLimit(1)
                    if count > 0, !model.gitChecking, !model.gitSyncSlow { LineCounts(added: git.added, removed: git.removed, upTo: 1.3) }
                }
                if let sync = model.gitSync, model.gitSyncSlow {
                    Text(sync.title).font(.control(upTo: 1.3)).foregroundStyle(.secondary)
                } else if model.gitChecking { Text("Checking…").font(.control(upTo: 1.3)).foregroundStyle(.secondary) }
            }
            .padding(.horizontal, 4)
        }
        .help("Changes (Option-Cmd-G): review, commit, push and pull changes, or switch branch")
        .accessibilityLabel("Changes")
        .accessibilityValue(model.gitSummary)
        .popover(isPresented: $model.showingGit, arrowEdge: .bottom) {
            GitPopover(model: model)
        }
        .disabled(model.project == nil)
    }
}

/// The branch, with a menu to switch or make one, push and pull, and changes in the project
/// folder since the last commit, with a commit message field and discard
/// buttons.
struct GitPopover: View {
    @ObservedObject var model: DocumentModel
    @State private var confirmDiscard: DiscardTarget?
    /// The new branch's name while its field is shown, else nil.
    @State private var newBranch: String?
    @FocusState private var messageFocused: Bool
    @FocusState private var branchFocused: Bool

    /// One file, or every change.
    private struct DiscardTarget: Identifiable {
        let change: GitStatus.Change?
        var id: String { change?.path ?? "*" }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if let git = model.git, git.repo {
                branchMenu(git)
                    .disabled(model.gitBlocked)
                if git.branch != nil, !git.initial { syncRow(git) }
                if git.upstream != nil || git.remote != nil {
                    Button("Pull Requests…", systemImage: "arrow.triangle.pull") { model.openPulls() }
                        .controlSize(TextSize.control(.small))
                        .sizedButtons()
                        .disabled(model.gitBlocked)
                        .help("Open a pull request from this branch, or review one")
                }
                if newBranch != nil { newBranchForm(git) }
                if let history = git.history { HistoryRow(model: model, history: history) }
                if let sync = model.gitSync, model.gitSyncSlow, !sync.usesNetwork {
                    progress(sync.title + (sync == .choosing ? "" : " You can look around, and edit again when it’s done."))
                } else if model.gitChecking { checking }
                Divider()
                if git.changes.isEmpty {
                    Text(git.initial ? "No files yet." : "No changes. Everything is committed.")
                        .foregroundStyle(.secondary)
                        .frame(maxWidth: .infinity, minHeight: 60)
                } else {
                    changeList(git)
                    commitBox(git)
                }
            } else if model.git == nil || model.gitChecking {
                checking
            } else {
                notARepo
            }
            if let error = model.gitError {
                Label(error.prefix(1).uppercased() + error.dropFirst(), systemImage: "exclamationmark.triangle")
                    .foregroundStyle(.red)
                    .font(.ui(.callout))
                    .textSelection(.enabled)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(14)
        .followsTextSize()
        .frame(width: TextSize.panel(400, growth: 0.6))
        .onAppear {
            // Git may have been installed since.
            model.gitChecks.start(preparing: model.git?.repo == false)
            messageFocused = !(model.git?.changes.isEmpty ?? true)
        }
        // There was nothing else to focus before the first answer.
        .onChange(of: model.git == nil) { messageFocused = !(model.git?.changes.isEmpty ?? true) }
        .sheetName("Changes")
        .confirmationDialog(confirmTitle, isPresented: Binding(get: { confirmDiscard != nil }, set: { if !$0 { confirmDiscard = nil } }),
                            presenting: confirmDiscard) { target in
            Button(target.change == nil ? "Discard All" : "Discard", role: .destructive) {
                Task { await model.gitDiscard(target.change.map { [$0.path] }) }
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
        if let change = target.change { return "Discard changes to \(model.gitSpokenTitle(change))?" }
        return "Discard all \(model.git?.changes.count ?? 0) changes?"
    }

    /// What there is to push and pull, and the buttons to do it. Pull is
    /// always on offer, since only asking the remote says what is new.
    private func syncRow(_ git: GitStatus) -> some View {
        HStack(spacing: 8) {
            if model.gitSync?.usesNetwork == true { ProgressView().controlSize(TextSize.control(.small)).accessibilityHidden(true) }
            Text(model.gitSync.flatMap { $0.usesNetwork ? $0.title : nil } ?? (git.ahead + git.behind == 0 ? model.gitNote : nil) ?? git.syncTitle)
                .font(.ui(.callout))
                .foregroundStyle(.secondary)
                .lineLimit(1)
                .truncationMode(.middle)
            Spacer(minLength: 0)
            Group {
                if let upstream = git.upstream {
                    Button { model.gitPull() } label: { Label("Pull", systemImage: "arrow.down") }
                        .help("Get new commits from \(upstream)")
                    Button { model.gitPush() } label: { Label("Push", systemImage: "arrow.up") }
                        .disabled(git.ahead == 0)
                        .help("Send your commits to \(upstream)")
                } else if let remote = git.remote {
                    Button { model.gitPush() } label: { Label("Push Branch", systemImage: "arrow.up") }
                        .help("Make this branch on \(remote) and send its commits there")
                }
            }
            .labelStyle(.titleAndIcon)
            .sizedButtons()
            .controlSize(TextSize.control(.small))
            .disabled(model.gitBlocked)
        }
    }

    /// The current branch, as a menu of branches to switch to.
    private func branchMenu(_ git: GitStatus) -> some View {
        let local = model.gitBranches.filter { !$0.remote }
        let remote = model.gitBranches.filter(\.remote)
        return Menu {
            Button("New Branch…", systemImage: "plus") {
                model.gitError = nil
                newBranch = ""
            }
            if !local.isEmpty {
                Section("Switch Branch") {
                    ForEach(local) { branch in
                        Toggle(isOn: Binding(get: { branch.current }, set: { _ in
                            if !branch.current { switchBranch(branch) }
                        })) {
                            Text(branch.name)
                            if branch.worktree != nil { Text("Open in another worktree") }
                        }
                        .disabled(branch.worktree != nil)
                    }
                }
            }
            if !remote.isEmpty {
                Menu("Remote Branches") {
                    ForEach(remote) { branch in
                        Button(branch.name) { switchBranch(branch) }
                    }
                }
            }
        } label: {
            Label { Text(git.branchTitle).font(.ui(.headline)) } icon: { Image(systemName: "arrow.triangle.branch") }
                .labelStyle(.titleAndIcon)
                .lineLimit(1)
                .truncationMode(.middle)
        }
        .font(.ui(.headline))
        .fixedSize(horizontal: git.branchTitle.count < 30, vertical: true)
        .help("Switch to another branch, or make a new one")
        .accessibilityLabel("Branch")
        .accessibilityValue(git.branchTitle)
    }

    private func switchBranch(_ branch: GitBranch) {
        newBranch = nil
        Task { await model.gitSwitch(to: branch.name) }
    }

    private func newBranchForm(_ git: GitStatus) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                TextField("New branch name", text: Binding(
                    get: { newBranch ?? "" },
                    set: { if newBranch != nil { newBranch = $0 } }
                ), prompt: Text("New branch name"))
                .textFieldStyle(.roundedBorder)
                .focused($branchFocused)
                .onSubmit(createBranch)
                // Escape closes the field, not the whole popover.
                .onExitCommand { newBranch = nil }
                .accessibilityLabel("New branch name")
                Button("Cancel") { newBranch = nil }
                    .sizedButtons()
                    .keyboardShortcut(.cancelAction)
                Button("Create", action: createBranch)
                    .sizedButtons(prominent: true)
                    .disabled(newBranchName.isEmpty || model.gitBlocked)
                    .help("Create the branch and switch to it")
            }
            Text(newBranchNote(git))
                .font(.ui(.caption1))
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
        .onAppear { branchFocused = true }
    }

    /// The name typed, with dashes for spaces, which branch names can't have.
    private var newBranchName: String {
        (newBranch ?? "").split(whereSeparator: \.isWhitespace).joined(separator: "-")
    }

    private func newBranchNote(_ git: GitStatus) -> String {
        let name = newBranchName
        let start = git.branch ?? "the current commit"
        // Say the name when it is not what was typed.
        let note = name == newBranch || name.isEmpty ? "Starts from \(start)." : "Creates \(name), starting from \(start)."
        return git.changes.isEmpty ? note : "\(note) Your uncommitted changes come along."
    }

    private func createBranch() {
        guard !newBranchName.isEmpty else { return }
        let name = newBranch
        // Unless another one is being typed by then.
        Task { if await model.gitCreateBranch(newBranchName), newBranch == name { newBranch = nil } }
    }

    private func changeList(_ git: GitStatus) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text(git.changesTitle).font(.ui(.subheadline).weight(.semibold))
                Spacer()
                Button("Discard All…") { confirmDiscard = DiscardTarget(change: nil) }
                    .disabled(model.gitBlocked || git.newProject)
                    .controlSize(TextSize.control(.small))
                    .sizedButtons()
                    .help("Put every file back as it was in the last commit")
            }
            if git.newProject {
                Text("This project has never been committed, so discarding everything would delete it. Commit it first.")
                    .font(.ui(.callout))
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            ScrollView {
                VStack(alignment: .leading, spacing: 2) {
                    ForEach(git.changes) { change in
                        ChangeRow(model: model, change: change) {
                            confirmDiscard = DiscardTarget(change: change)
                        }
                    }
                    if !model.affectedScreens.isEmpty {
                        Text("Also look different")
                            .font(.ui(.subheadline).weight(.semibold))
                            .padding(.top, 8)
                            .accessibilityAddTraits(.isHeader)
                        ForEach(model.affectedScreens) { AffectedRow(model: model, screen: $0) }
                    }
                }
            }
            .frame(maxHeight: 260)
            // A scroll view gives up its height to fit the popover, so without
            // this the popover keeps its size as files are added.
            .fixedSize(horizontal: false, vertical: true)
            .accessibilityElement(children: .contain)
            .accessibilityLabel("Changed files")
        }
    }

    private func commitBox(_ git: GitStatus) -> some View {
        VStack(alignment: .trailing, spacing: 8) {
            TextField("Commit message", text: $model.gitMessage, prompt: Text("Describe the change"), axis: .vertical)
                .lineLimit(2...6)
                .textFieldStyle(.roundedBorder)
                .focused($messageFocused)
                .accessibilityLabel("Commit message")
            Button {
                Task { await model.gitCommit(model.gitMessage) }
            } label: {
                Text(git.changes.count == 1 ? "Commit 1 File" : "Commit \(git.changes.count) Files")
            }
            .keyboardShortcut(.return, modifiers: .command)
            .sizedButtons(prominent: true)
            .disabled(model.gitBlocked || model.gitMessage.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            .help("Commit every change in this project (Cmd-Return)")
        }
    }

    private var checking: some View { progress("Checking for changes… You can go on working.") }

    private func progress(_ text: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            ProgressView().controlSize(TextSize.control(.small)).accessibilityHidden(true)
            Text(text)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
        .accessibilityElement(children: .combine)
    }

    private var notARepo: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("Not in a git repository").font(.ui(.headline))
            Text(model.git?.error ?? model.historyError.map { "Screens couldn’t start a local history: \($0)" } ?? "Put the project folder in a git repository to review, commit and discard changes here.")
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
        .accessibilityElement(children: .combine)
    }
}

/// One changed file: what changed, how many lines, and discard. Opens the
/// comparison with the last commit.
private struct ChangeRow: View {
    @ObservedObject var model: DocumentModel
    let change: GitStatus.Change
    let discard: () -> Void

    var body: some View {
        HStack(spacing: 8) {
            Button { model.compare(model.screenChange(for: change.path)?.path ?? change.path) } label: {
                HStack(spacing: 8) {
                    StateBadge(state: change.state)
                    VStack(alignment: .leading, spacing: 1) {
                        Text(model.gitTitle(change)).lineLimit(1)
                        Text(change.oldPath.map { "\($0) → \(change.path)" } ?? change.path)
                            .font(.ui(.caption1))
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                            .truncationMode(.middle)
                    }
                    Spacer(minLength: 0)
                    LineCounts(added: change.added, removed: change.removed)
                    OpenChevron()
                }
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .help(compareTitle)
            .accessibilityLabel("\(model.gitSpokenTitle(change)), \(change.stateTitle)")
            .accessibilityValue(change.linesTitle)
            .accessibilityHint(compareTitle)
            Button(action: discard) {
                Image(systemName: "arrow.uturn.backward")
            }
            .buttonStyle(.borderless)
            .disabled(blocked)
            .help("Discard changes to \(model.gitSpokenTitle(change))")
            .accessibilityLabel("Discard changes to \(model.gitSpokenTitle(change))")
        }
        .padding(.vertical, 3)
        .contextMenu {
            Button("Compare with Last Commit") { model.compare(model.screenChange(for: change.path)?.path ?? change.path) }
            Button("Discard Changes…", action: discard).disabled(blocked)
            Divider()
            Button("Reveal in Finder") {
                model.core.map { NSWorkspace.shared.activateFileViewerSelecting([$0.root.appendingPathComponent(change.path)]) }
            }
            .disabled(change.state == .deleted)
        }
    }
}

private extension ChangeRow {
    /// The settings file of a new project can't be discarded: it is the project.
    var blocked: Bool { model.gitBlocked || (model.git?.newProject == true && change.path == "screens.json") }

    var compareTitle: String {
        change.kind == .screen ? "Shows it before and after" : "Shows what changed in the file"
    }
}

/// A screen that looks different because of a token, component or image.
private struct AffectedRow: View {
    @ObservedObject var model: DocumentModel
    let screen: ScreenChange

    var body: some View {
        Button { model.compare(screen.path) } label: {
            HStack(spacing: 8) {
                Image(systemName: "circle.lefthalf.filled")
                    .foregroundStyle(.secondary)
                VStack(alignment: .leading, spacing: 1) {
                    Text(screen.name).lineLimit(1)
                    Text("Uses \(model.causesTitle(screen))")
                        .font(.ui(.caption1))
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                        .truncationMode(.tail)
                }
                Spacer(minLength: 0)
                OpenChevron()
            }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .padding(.vertical, 3)
        .help("Its file didn’t change, but it uses \(model.causesTitle(screen)), which did")
        .accessibilityLabel("\(screen.name) screen, looks different")
        .accessibilityValue("Uses \(model.causesTitle(screen))")
        .accessibilityHint("Shows it before and after")
    }
}

/// Says that a row opens something.
private struct OpenChevron: View {
    var body: some View {
        Image(systemName: "chevron.right")
            .font(.ui(.caption1).weight(.semibold))
            .foregroundStyle(.secondary)
            .accessibilityHidden(true)
    }
}

/// "+12 −3": lines added and removed, marked by sign as well as color.
/// VoiceOver reads the counts from the row or button that holds them.
struct LineCounts: View {
    let added: Int
    let removed: Int
    /// The most it grows with the text size: the toolbar has little room.
    var upTo: CGFloat = .infinity

    private var font: Font { .ui(.caption1, upTo: upTo).monospacedDigit().weight(.semibold) }

    var body: some View {
        HStack(spacing: 4) {
            if added > 0 || removed == 0 { Text("+\(added)").font(font).foregroundStyle(Palette.added) }
            if removed > 0 { Text("−\(removed)").font(font).foregroundStyle(Palette.removed) }
        }
        // The toolbar can leave its button too little room, which cut "+2" to "…".
        .fixedSize()
        .accessibilityHidden(true)
    }
}

/// The change's symbol, in a color that only adds to it: the row's text
/// says what the change is.
private struct StateBadge: View {
    let state: GitStatus.Change.State

    var body: some View {
        let (symbol, color): (String, Color) = switch state {
        case .modified: ("pencil.circle.fill", .orange)
        case .added: ("plus.circle.fill", Palette.added)
        case .deleted: ("minus.circle.fill", Palette.removed)
        case .renamed: ("arrow.right.circle.fill", .blue)
        case .conflicted: ("exclamationmark.triangle.fill", .yellow)
        }
        Image(systemName: symbol)
            .foregroundStyle(color)
            .accessibilityHidden(true)
    }
}
