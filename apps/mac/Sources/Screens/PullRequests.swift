import AppKit
import SwiftUI

// MARK: - Replies

/// An open pull request, from the core's `pr_list` and `pr_fetch`.
struct PullRequest: Decodable, Identifiable, Equatable {
    enum Decision: String, Decodable { case approved, changesRequested, reviewRequired }
    struct Checks: Decodable, Equatable { let passing: Int, failing: Int, pending: Int }
    let number: Int
    let title: String
    let body: String
    let url: String
    let author: String
    /// GitHub doesn't let people approve their own.
    let mine: Bool
    let branch: String
    let base: String
    /// From the branch checked out now.
    let current: Bool
    let fork: Bool
    let draft: Bool
    let decision: Decision?
    let checks: Checks
    /// Nil while GitHub works it out.
    let conflicts: Bool?
    let head: String
    var id: Int { number }

    struct Fact: Hashable { let text: String, symbol: String }

    /// Where it stands, worst first. Each has a symbol and words, not only a
    /// color.
    var facts: [Fact] {
        var facts: [Fact] = []
        if draft { facts.append(Fact(text: "Draft", symbol: "pencil.circle")) }
        if conflicts == true { facts.append(Fact(text: "Conflicts with \(base)", symbol: "exclamationmark.triangle")) }
        if checks.failing > 0 {
            facts.append(Fact(text: "\(checks.failing) check\(checks.failing == 1 ? "" : "s") failed", symbol: "xmark.circle"))
        } else if checks.pending > 0 {
            facts.append(Fact(text: "\(checks.pending) check\(checks.pending == 1 ? "" : "s") running", symbol: "clock"))
        } else if checks.passing > 0 {
            facts.append(Fact(text: "Checks passed", symbol: "checkmark.circle"))
        }
        switch decision {
        case .approved: facts.append(Fact(text: "Approved", symbol: "person.crop.circle.badge.checkmark"))
        case .changesRequested: facts.append(Fact(text: "Changes requested", symbol: "person.crop.circle.badge.exclamationmark"))
        case .reviewRequired: facts.append(Fact(text: "Needs review", symbol: "person.crop.circle.badge.questionmark"))
        case nil: break
        }
        return facts
    }
}

enum MergeMethod: String, Decodable {
    case merge, squash, rebase
    var title: String {
        switch self {
        case .merge: "Merge Commit"
        case .squash: "Squash and Merge"
        case .rebase: "Rebase and Merge"
        }
    }
}

private struct PullList: Decodable {
    enum Unavailable: String, Decodable { case noGh, signedOut, notGithub, noRemote }
    let unavailable: Unavailable?
    /// A page to go to instead.
    let web: String?
    let open: [PullRequest]
    let defaultBranch: String?
    let methods: [MergeMethod]
    let canMerge: Bool
}

private struct FetchedPull: Decodable { let pull: PullRequest; let before: String; let after: String }
private struct CreatedPull: Decodable { let url: String }
struct DoneReply: Decodable {}
private struct MergeReply: Decodable {
    enum Result: String, Decodable { case merged, queued }
    let result: Result
}

extension DocumentModel {
    func openPulls() {
        showingGit = false
        showingPulls = true
        gitChecks.start()
    }
}

// MARK: - Sheet

/// The repo's open pull requests: look at what one changes and review or
/// merge it, or open one from the current branch. GitHub is asked only while
/// this is open.
struct PullRequestsSheet: View {
    @ObservedObject var model: DocumentModel
    @Environment(\.dismiss) private var dismiss
    @State private var list: PullList?
    @State private var failure: String?
    @State private var loading = false
    /// How the last review or merge went.
    @State private var note: String?
    @State private var selection: Item?
    /// Moving through the list shows each pull request without taking the
    /// keyboard away from it.
    @FocusState private var listFocused: Bool

    private enum Item: Hashable { case new, pull(Int) }

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                Text("Pull Requests").font(.ui(.headline)).accessibilityAddTraits(.isHeader)
                if loading { ProgressView().controlSize(TextSize.control(.small)).accessibilityLabel("Loading") }
                if let note { Text(note).foregroundStyle(.secondary).lineLimit(1) }
                Spacer()
                Button { Task { await load() } } label: { Label("Refresh", systemImage: "arrow.clockwise") }
                    .labelStyle(.iconOnly)
                    .keyboardShortcut("r")
                    .help("Ask GitHub again (⌘R)")
                    .disabled(loading)
                    .sizedButtons()
                Button("Done") { dismiss() }.keyboardShortcut(.cancelAction).sizedButtons()
            }
            .padding(12)
            Divider()
            content.frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .wideSheet()
        .task { await load() }
    }

    @ViewBuilder
    private var content: some View {
        if let failure {
            SizedUnavailableView("Can’t read pull requests", systemImage: "exclamationmark.triangle", text: failure)
        } else if let list {
            if let why = list.unavailable {
                unavailable(why, web: list.web)
            } else if list.open.isEmpty, !canOpen(list) {
                SizedUnavailableView("No open pull requests", systemImage: "arrow.triangle.pull",
                                     text: "Switch to a branch of its own to open one from here.")
            } else {
                HStack(spacing: 0) {
                    sidebar(list).frame(width: TextSize.panel(230))
                    Divider()
                    detail(list).frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            }
        } else {
            ProgressView("Asking GitHub…")
        }
    }

    private func sidebar(_ list: PullList) -> some View {
        List(selection: $selection) {
            if let branch = model.git?.branch, canOpen(list) {
                SizedSection("This branch") {
                    Label { Text("New from \(branch)").font(.ui()) } icon: { Image(systemName: "plus").font(.ui()) }.tag(Item.new)
                }
            }
            SizedSection("Open") {
                ForEach(list.open) { pull in
                    VStack(alignment: .leading, spacing: 2) {
                        Text(pull.title).font(.ui()).lineLimit(2)
                        Text("#\(String(pull.number)) by \(pull.author)\(pull.current ? ", this branch" : "")")
                            .font(.ui(.caption1)).foregroundStyle(.secondary)
                        if let fact = pull.facts.first {
                            Label(fact.text, systemImage: fact.symbol).font(.ui(.caption1)).foregroundStyle(.secondary)
                        }
                    }
                    .padding(.vertical, 2)
                    .accessibilityElement(children: .combine)
                    .tag(Item.pull(pull.number))
                }
            }
        }
        .listStyle(.inset)
        .focused($listFocused)
        // The new pull request form takes it for its title.
        .onAppear { if selection != .new { listFocused = true } }
        .accessibilityLabel("Pull requests")
    }

    @ViewBuilder
    private func detail(_ list: PullList) -> some View {
        switch selection {
        case .new:
            NewPullForm(model: model, base: list.defaultBranch ?? "main", takesFocus: !listFocused) { url in
                note = "Opened the pull request"
                await load(select: url)
                // The form it was in is gone.
                listFocused = true
                model.announce("Opened the pull request", movesFocus: true)
            }
        case .pull(let number):
            if let pull = list.open.first(where: { $0.number == number }) {
                PullDetail(model: model, summary: pull, methods: list.canMerge ? list.methods : []) { said in
                    note = said
                    // The question before a merge closes.
                    model.announce(said, movesFocus: true)
                    await load()
                }
                .id(number)
            }
        case nil:
            SizedUnavailableView("Choose a pull request", systemImage: "arrow.triangle.pull")
        }
    }

    /// A branch of its own, with no pull request yet.
    private func canOpen(_ list: PullList) -> Bool {
        guard let git = model.git, let branch = git.branch, !git.initial else { return false }
        return branch != list.defaultBranch && !list.open.contains(where: \.current)
    }

    private func unavailable(_ why: PullList.Unavailable, web: String?) -> some View {
        let (title, text): (String, String) = switch why {
        case .noGh: ("GitHub’s command line tool isn’t installed",
                     "Install gh from cli.github.com and sign in with “gh auth login” to review pull requests here.")
        case .signedOut: ("Not signed in to GitHub", "Run “gh auth login” in a terminal, then refresh.")
        case .notGithub: ("This repository isn’t on GitHub", "Pull requests here work with GitHub only.")
        case .noRemote: ("No remote", "Add a remote to this repository to share your work.")
        }
        return SizedUnavailableView(title, systemImage: "arrow.triangle.pull", text: text) {
            if let url = web.flatMap(URL.init(string:)) { Link("Continue in Browser", destination: url) }
        }
    }

    /// `select` is the page of a pull request just opened.
    private func load(select url: String? = nil) async {
        guard let core = model.core, !loading else { return }
        loading = true
        defer { loading = false }
        do {
            let new = try await Core.remoteCall("pr_list", at: core.root, as: PullList.self)
            // The list depends on the branch.
            await model.gitChecks.fresh()
            guard model.core === core else { return }
            list = new
            failure = nil
            if let opened = new.open.first(where: { $0.url == url }) { selection = .pull(opened.number) }
            let valid = switch selection {
            case .new: canOpen(new)
            case .pull(let number): new.open.contains { $0.number == number }
            case nil: false
            }
            if !valid {
                selection = new.open.first(where: \.current).map { .pull($0.number) }
                    ?? (canOpen(new) ? .new : new.open.first.map { .pull($0.number) })
            }
        } catch {
            failure = error.localizedDescription
        }
    }
}

// MARK: - New

private struct NewPullForm: View {
    @ObservedObject var model: DocumentModel
    @State var base: String
    let takesFocus: Bool
    /// Called with the new pull request's page.
    let opened: (String) async -> Void
    @State private var title = ""
    @State private var text = ""
    @State private var draft = false
    @State private var busy = false
    @State private var failure: String?
    @FocusState private var titleFocused: Bool

    /// Branches on the remote, which is where a pull request goes.
    private var bases: [String] {
        let names = model.gitBranches.map { $0.remote ? $0.name.split(separator: "/").dropFirst().joined(separator: "/") : $0.name }
        return Array(Set(names + [base])).filter { $0 != model.git?.branch }.sorted()
    }

    var body: some View {
        Form {
            Section {
                TextField("Title", text: $title, prompt: Text("What this changes"))
                    .focused($titleFocused)
                TextField("Description", text: $text, prompt: Text("Why, and anything to look at"), axis: .vertical)
                    .lineLimit((TextSize.stacks ? 1 : 5)...12)
                SizedPicker("Into", selection: $base, value: base) { ForEach(bases, id: \.self) { Text($0) } }
                Toggle("Draft, not ready for review", isOn: $draft)
            } footer: {
                VStack(alignment: .leading, spacing: 6) {
                    Text("Pushes \(model.git?.branch ?? "this branch") and opens a pull request on GitHub, where everyone with access can see it.")
                    if let count = model.git?.changes.count, count > 0 {
                        Label("\(count == 1 ? "1 uncommitted change is" : "\(count) uncommitted changes are") not included. Commit first to add \(count == 1 ? "it" : "them").",
                              systemImage: "exclamationmark.triangle")
                    }
                    if let failure { FailureLabel(text: failure) }
                    HStack {
                        Spacer()
                        if busy { ProgressView().controlSize(TextSize.control(.small)) }
                        Button("Open Pull Request") { Task { await open() } }
                            .keyboardShortcut(.return, modifiers: .command)
                            .sizedButtons(prominent: true)
                            .disabled(busy || title.trimmingCharacters(in: .whitespaces).isEmpty)
                            .help("Push and open the pull request (Cmd-Return)")
                    }
                }
                .font(.ui(.callout))
                .foregroundStyle(.secondary)
            }
        }
        .formStyle(.grouped)
        .disabled(busy)
        .onAppear { if takesFocus { titleFocused = true } }
    }

    private func open() async {
        guard let core = model.core else { return }
        busy = true
        defer { busy = false }
        do {
            let new: [String: Any] = ["title": title, "body": text, "base": base, "draft": draft]
            let r = try await Core.remoteCall("pr_create", new, at: core.root, as: CreatedPull.self)
            failure = nil
            await opened(r.url)
        } catch {
            failure = error.localizedDescription
            model.refreshGit()
            model.announce("Couldn’t open the pull request. \(error.localizedDescription)")
        }
    }
}

private struct FailureLabel: View {
    let text: String
    var body: some View {
        Label(text.prefix(1).uppercased() + text.dropFirst(), systemImage: "exclamationmark.triangle")
            .foregroundStyle(.red)
            .font(.ui(.callout))
            .textSelection(.enabled)
            .fixedSize(horizontal: false, vertical: true)
    }
}

// MARK: - Review

/// A pull request's description. It takes the keyboard, so the arrow keys
/// scroll it and Escape closes it rather than the sheet behind it.
private struct DescriptionPopover: View {
    let text: String
    @FocusState private var focused: Bool

    var body: some View {
        ScrollView { Text(text).textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading).padding(14) }
            .modifier(KeyboardScrolling(always: true))
            .focused($focused)
            .focusEffectDisabled()
            .followsTextSize()
            .frame(width: TextSize.panel(460), height: TextSize.panel(320))
            .onAppear { focused = true }
    }
}

/// What one pull request changes, and what to do about it.
private struct PullDetail: View {
    @ObservedObject var model: DocumentModel
    let summary: PullRequest
    /// Empty when the person can't merge.
    let methods: [MergeMethod]
    /// Called with what was done.
    let finished: (String) async -> Void

    @State private var fetched: FetchedPull?
    @State private var changes: RangeChanges?
    @State private var failure: String?
    @State private var showingBody = false
    @State private var comment = ""
    @State private var busy = false
    @State private var actionFailure: String?
    @State private var confirmMerge: MergeMethod?

    /// The list is read again after each action, so it is the newer one.
    private var pull: PullRequest { summary }

    var body: some View {
        VStack(spacing: 0) {
            if TextSize.stacks {
                // What large text leaves of the sheet is too low for a design,
                // so this scrolls and the design keeps some height.
                GeometryReader { geo in
                    ScrollView {
                        VStack(spacing: 0) {
                            about.padding(12)
                            Divider()
                            design.frame(maxWidth: .infinity).frame(height: max(geo.size.height * 0.9, 340))
                        }
                    }
                    .modifier(KeyboardScrolling())
                }
            } else {
                about.padding(12)
                Divider()
                design.frame(maxWidth: .infinity, maxHeight: .infinity)
            }
            Divider()
            actions.padding(12)
        }
        // Again when a refresh finds new commits.
        .task(id: summary.head) { await load() }
        .confirmationDialog("Merge #\(String(pull.number)) into \(pull.base)?",
                            isPresented: Binding(get: { confirmMerge != nil }, set: { if !$0 { confirmMerge = nil } }),
                            presenting: confirmMerge) { method in
            Button(method.title) { act("pr_merge", ["method": method.rawValue]) }
            Button("Cancel", role: .cancel) {}
        } message: { _ in
            Text(mergeWarning)
        }
    }

    private var about: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Text(pull.title).font(.ui(.title3).weight(.semibold)).lineLimit(2).accessibilityAddTraits(.isHeader)
                Spacer(minLength: 8)
                if !pull.body.isEmpty {
                    Button("Description") { showingBody = true }
                        .sizedButtons()
                        .popover(isPresented: $showingBody) {
                            DescriptionPopover(text: pull.body)
                        }
                }
                if let url = URL(string: pull.url) { Link("View on GitHub", destination: url) }
            }
            .controlSize(TextSize.control(.small))
            let facts = TextSize.stacks ? AnyLayout(VStackLayout(alignment: .leading, spacing: 4)) : AnyLayout(HStackLayout(spacing: 12))
            facts {
                Text("\(pull.author) wants to merge \(pull.branch) into \(pull.base)").lineLimit(1).truncationMode(.middle)
                HStack(spacing: 12) {
                    ForEach(pull.facts, id: \.self) { Label($0.text, systemImage: $0.symbol).fixedSize() }
                }
            }
            .font(.ui(.callout))
            .foregroundStyle(.secondary)
            if let changes, changes.others > 0 {
                Text("Also changes \(changes.others) file\(changes.others == 1 ? "" : "s") outside this design project. See \(changes.others == 1 ? "it" : "them") on GitHub.")
                    .font(.ui(.callout))
                    .foregroundStyle(.secondary)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    @ViewBuilder
    private var design: some View {
        if let failure {
            SizedUnavailableView("Can’t show the changes", systemImage: "exclamationmark.triangle", text: failure)
        } else if let fetched, let changes {
            if let first = changes.screens.first?.path ?? changes.files.first?.path {
                CompareBrowser(model: model, path: first,
                               range: CommitRange(before: fetched.before, after: fetched.after, captions: (pull.base, pull.branch)),
                               changes: changes, takesFocus: false)
                    .id(fetched.after)
            } else {
                SizedUnavailableView("No design changes", systemImage: "equal.circle",
                                     text: "This pull request doesn’t change anything in this design project.")
            }
        } else {
            ProgressView("Getting the changes…")
        }
    }

    private var actions: some View {
        VStack(alignment: .leading, spacing: 8) {
            if let actionFailure { FailureLabel(text: actionFailure) }
            HStack(spacing: 8) {
                TextField("Review comment", text: $comment, prompt: Text("Leave a comment"), axis: .vertical)
                    .lineLimit(1...4)
                    .textFieldStyle(.roundedBorder)
                    .accessibilityLabel("Review comment")
                if busy { ProgressView().controlSize(TextSize.control(.small)).accessibilityLabel("Sending") }
                if TextSize.scale >= 1.3, !pull.mine {
                    // Beside three buttons there is no room left to write.
                    Menu { reviewButtons } label: { Text("Review").font(.control()) }
                        .fixedSize()
                } else {
                    reviewButtons.sizedButtons()
                }
                if let usual = methods.first {
                    let choices = ForEach(methods, id: \.self) { method in Button("\(method.title)…") { confirmMerge = method } }
                    Group {
                        // A menu that is also a button has a title of one size.
                        if TextSize.scale > 1 {
                            Menu { choices } label: { Text("Merge…").font(.ui()) }
                        } else {
                            Menu("Merge…") { choices } primaryAction: { confirmMerge = usual }
                        }
                    }
                    .fixedSize()
                    .accessibilityLabel("Merge")
                    .disabled(pull.draft || pull.conflicts == true)
                    .help(pull.draft ? "A draft can’t be merged" : pull.conflicts == true ? "It conflicts with \(pull.base)" : "Merge into \(pull.base)")
                }
            }
            // Only what has been shown can be reviewed.
            .disabled(busy || fetched == nil || changes == nil)
        }
    }

    @ViewBuilder
    private var reviewButtons: some View {
        Button("Comment") { review("comment") }
            .disabled(noComment)
        if !pull.mine {
            Button("Request Changes") { review("requestChanges") }
                .disabled(noComment)
                .help("Ask for changes, with your comment")
            Button("Approve") { review("approve") }
                .help("Approve the changes shown, with your comment if you wrote one")
        }
    }

    private var noComment: Bool { comment.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }

    private var mergeWarning: String {
        var parts = [String]()
        if pull.checks.failing > 0 { parts.append("\(pull.checks.failing) check\(pull.checks.failing == 1 ? "" : "s") failed.") }
        if pull.checks.pending > 0 { parts.append("\(pull.checks.pending) check\(pull.checks.pending == 1 ? " is" : "s are") still running.") }
        if pull.decision == .changesRequested { parts.append("A reviewer asked for changes.") }
        parts.append("This happens on GitHub, for everyone, and can’t be undone here.")
        return parts.joined(separator: " ")
    }

    private func load() async {
        guard let core = model.core else { return }
        failure = nil
        do {
            let got = try await Core.remoteCall("pr_fetch", ["number": summary.number], at: core.root, as: FetchedPull.self)
            guard !Task.isCancelled, model.core === core else { return }
            let range = ["before": got.before, "after": got.after]
            guard let new = try await model.gitReader?.call(["cmd": "git_screens", "commits": range], as: RangeChanges.self),
                  !Task.isCancelled, model.core === core else { return }
            changes = new
            fetched = got
        } catch {
            if !Task.isCancelled { failure = error.localizedDescription }
        }
    }

    private func review(_ verdict: String) { act("pr_review", ["verdict": verdict, "body": comment]) }

    private func act(_ command: String, _ arguments: [String: Any]) {
        guard let core = model.core, let fetched, !busy else { return }
        busy = true
        actionFailure = nil
        let number = fetched.pull.number
        let request = arguments.merging(["number": number, "head": fetched.after]) { $1 }
        Task { @MainActor in
            defer { busy = false }
            do {
                let said: String
                if command == "pr_merge" {
                    let r = try await Core.remoteCall(command, request, at: core.root, as: MergeReply.self)
                    said = r.result == .merged ? "Merged #\(number). Pull on \(fetched.pull.base) to get it" : "GitHub will merge #\(number) when it’s ready"
                } else {
                    _ = try await Core.remoteCall(command, request, at: core.root, as: DoneReply.self)
                    said = switch arguments["verdict"] as? String {
                    case "approve": "Approved #\(number)"
                    case "requestChanges": "Asked for changes to #\(number)"
                    default: "Commented on #\(number)"
                    }
                    comment = ""
                }
                await finished(said)
            } catch {
                actionFailure = error.localizedDescription
                model.announce("That didn’t work. \(error.localizedDescription)")
            }
        }
    }
}
