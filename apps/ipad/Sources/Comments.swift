import SwiftUI

/// What the comments panel beside the canvas shows, and what is being written
/// in it. The text stays until it is sent or cancelled.
@MainActor
final class CommentPanel: ObservableObject {
    enum Page: Equatable {
        case thread(String)
        case new
    }

    /// The list for nil.
    @Published var page: Page?
    /// Where the comment being written goes; outlined on the canvas.
    @Published var target: CommentTarget?
    @Published var text = ""
    @Published var replies: [String: String] = [:]

    private unowned let model: DocumentModel
    init(_ model: DocumentModel) { self.model = model }

    /// Starts a comment there, or moves the one being written.
    func write(at target: CommentTarget) {
        if case .layer(let id, _) = target { model.selection = id }
        model.tool = .select
        self.target = target
        page = .new
        model.showingComments = true
        model.announce("\(model.words(for: target)). Write a comment.", movesFocus: true)
    }

    /// On the selected layer, or with none in the middle of the screen.
    func write(on layer: String?) {
        if let target = model.commentTarget(on: layer) { write(at: target) }
    }

    /// Has the next tap or drag on the canvas say where a comment goes.
    func choosePlace() {
        model.tool = .comment
        // It comes back to write in. Over a narrow canvas it would take the tap.
        model.showingComments = false
        model.announce("Tap where the comment goes, or drag over an area")
    }

    func open(_ id: String) {
        target = nil
        if let node = model.comments.first(where: { $0.id == id })?.node { model.selection = node }
        page = .thread(id)
        model.showingComments = true
    }

    func showList() {
        target = nil
        page = nil
    }

    func cancel() {
        text = ""
        target = nil
        page = nil
    }

    /// For another screen or project. What was typed stays, for the next comment.
    func reset() {
        target = nil
        page = nil
        replies = [:]
        if model.tool == .comment { model.tool = .select }
    }
}

/// The name put on comments. iPadOS doesn't tell apps who is using it.
enum PersonName {
    static let key = "personName"
    static var saved: String { UserDefaults.standard.string(forKey: key) ?? "" }
}

struct AddCommentMenu: View {
    @ObservedObject var model: DocumentModel
    let panel: CommentPanel

    var body: some View {
        Menu {
            if let node = model.selectedNode {
                Button("On \(node.displayName)", systemImage: "square.on.square.dashed") { panel.write(on: node.id) }
            }
            Button("On the Screen", systemImage: "iphone") { panel.write(on: nil) }
            Button("Choose a Place…", systemImage: "hand.tap") { panel.choosePlace() }
        } label: {
            // Made like the buttons beside it, or VoiceOver gets it before them.
            HStack { Image(systemName: "plus.bubble") }
        }
        .accessibilityLabel("Add Comment")
        .disabled(model.reply == nil || model.showAllScreens)
    }
}

/// Shows and hides the panel, with how many comments are open on this screen.
struct CommentsButton: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        let count = model.openComments.count
        Button { model.showingComments.toggle() } label: {
            HStack(spacing: 4) {
                Image(systemName: "text.bubble")
                if count > 0 { Text("\(count)").monospacedDigit() }
            }
        }
        .accessibilityLabel("Comments")
        .accessibilityValue(count == 0 ? "No open comments" : "\(count) open")
        .disabled(model.reply == nil)
    }
}

/// Over the canvas while the next tap says where a comment goes.
struct PlaceNote: View {
    let model: DocumentModel

    var body: some View {
        HStack(spacing: 12) {
            Text("Tap a place, or drag over an area")
            Button("Cancel") { model.tool = .select }.frame(minHeight: 44)
        }
        .padding(.horizontal, 16)
        .glassEffect(.regular, in: .capsule)
    }
}

/// The open screen's comments: the list, a thread, or a new one.
struct CommentsView: View {
    @ObservedObject var model: DocumentModel
    @ObservedObject var panel: CommentPanel
    @AppStorage(PersonName.key) private var name = ""
    @State private var showResolved = false
    @State private var renaming = false
    @State private var newName = ""
    @AccessibilityFocusState private var titleFocused: Bool
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        // Not a navigation stack: beside the canvas, its title and Back would go
        // in the canvas's bar.
        VStack(spacing: 0) {
            // One above the other when large text leaves no room beside.
            let row = textSize.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading)) : AnyLayout(HStackLayout())
            row {
                switch panel.page {
                case .new?: Button("Cancel") { panel.cancel() }
                case .thread?: Button("All Comments", systemImage: "chevron.left") { panel.showList() }
                case nil: EmptyView()
                }
                Text(title)
                    .font(.headline)
                    .frame(maxWidth: .infinity, alignment: panel.page == nil || textSize.isAccessibilitySize ? .leading : .trailing)
                    .accessibilityAddTraits(.isHeader)
                    .accessibilityFocused($titleFocused)
            }
            .frame(minHeight: 44)
            .padding(.horizontal, 20)
            switch panel.page {
            case .thread(let id)?: CommentThread(model: model, panel: panel, id: id).id(id)
            case .new?: NewComment(model: model, panel: panel)
            case nil: list
            }
        }
        // VoiceOver goes to what opened; a new comment's text field takes it itself.
        .onChange(of: panel.page) { if panel.page != .new { titleFocused = true } }
        .alert("Your Name", isPresented: $renaming) {
            TextField("Name", text: $newName).textContentType(.name)
            Button("Cancel", role: .cancel) {}
            Button("Save") { name = newName.trimmingCharacters(in: .whitespacesAndNewlines) }
        } message: {
            Text("It is put on the comments you write from now on.")
        }
    }

    private var title: String {
        switch panel.page {
        case .new?: "New Comment"
        case .thread(let id)?: model.comments.first { $0.id == id }?.resolved == true ? "Resolved" : "Comment"
        case nil: "Comments"
        }
    }

    private var list: some View {
        let open = model.openComments, resolved = model.comments.filter(\.resolved)
        return List {
            Section(open.isEmpty ? "No open comments" : counted(open.count, "open comment") + (model.showAllScreens ? " on \(model.currentScreen?.name ?? "")" : "")) {
                ForEach(open) { row($0) }
                if !model.showAllScreens {
                    Button("Add Comment", systemImage: "plus.bubble") { panel.write(on: model.selection) }
                        .accessibilityHint(model.selectedNode.map { "On \($0.displayName)" } ?? "On the screen")
                }
            }
            if !resolved.isEmpty {
                DisclosureGroup("Resolved (\(resolved.count))", isExpanded: $showResolved) {
                    ForEach(resolved) { row($0) }
                }
            }
            Section {
                if !open.isEmpty {
                    Button("Copy for Agent", systemImage: "doc.on.doc") {
                        Host.copy(model.agentPrompt)
                        model.announce("Copied \(counted(open.count, "comment")) for an agent")
                    }
                    .accessibilityHint("Copies the open comments as a request for an agent connected to Screens")
                }
                if !name.isEmpty {
                    Button {
                        newName = name
                        renaming = true
                    } label: {
                        LabeledContent("Your Name", value: name)
                    }
                    .accessibilityHint("Changes the name on new comments")
                }
            }
        }
    }

    private func row(_ c: DocComment) -> some View {
        HStack {
            Button { panel.open(c.id) } label: {
                VStack(alignment: .leading, spacing: 2) {
                    Text(c.text).foregroundStyle(c.resolved ? .secondary : .primary)
                    Text(model.details(of: c)).font(.caption).foregroundStyle(.secondary)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityHint("Opens the thread")
            ResolveButton(model: model, comment: c).labelStyle(.iconOnly)
        }
    }
}

private struct ResolveButton: View {
    let model: DocumentModel
    let comment: DocComment
    var done: () -> Void = {}

    var body: some View {
        Button {
            Task {
                await model.waitForFiles()
                if model.resolveComment(comment.id, !comment.resolved) { done() }
            }
        } label: {
            Label(comment.resolved ? "Reopen" : "Resolve", systemImage: comment.resolved ? "arrow.uturn.backward.circle" : "checkmark.circle")
                .frame(minWidth: 44, minHeight: 44)
                .contentShape(.rect)
        }
        .buttonStyle(.borderless)
        // The check mark in it would say that it is.
        .accessibilityRemoveTraits(.isSelected)
    }
}

/// Text to send, asking for the person's name the first time.
private struct Writing: View {
    let model: DocumentModel
    let label: String
    let prompt: String
    let action: String
    @Binding var text: String
    /// Saves it, or returns false and leaves the text as it is.
    let send: () -> Bool
    @AppStorage(PersonName.key) private var name = ""
    @State private var newName = ""
    @State private var sending = false
    @FocusState private var focused: Bool
    var focuses = false

    private func isBlank(_ s: String) -> Bool { s.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }

    var body: some View {
        TextField(prompt, text: $text, axis: .vertical)
            .lineLimit(3...10)
            .focused($focused)
            .accessibilityLabel(label)
            .onAppear { if focuses { focused = true } }
        if name.isEmpty {
            TextField("Your name", text: $newName)
                .textContentType(.name)
                // The prompt is gone once something is typed.
                .accessibilityLabel("Your name")
                .accessibilityHint("Put on your comments. Asked for once")
        }
        Button(action) {
            let screen = model.screenID
            sending = true
            Task {
                defer { sending = false }
                // One of them may be this screen's, changed on the computer.
                await model.waitForFiles()
                guard model.screenID == screen else { return }
                if name.isEmpty { name = newName.trimmingCharacters(in: .whitespacesAndNewlines) }
                if send() { focused = false }
            }
        }
        .buttonStyle(.borderedProminent)
        .frame(maxWidth: .infinity, alignment: .trailing)
        .keyboardShortcut(.return, modifiers: .command)
        .disabled(sending || isBlank(text) || name.isEmpty && isBlank(newName))
    }
}

private struct NewComment: View {
    @ObservedObject var model: DocumentModel
    @ObservedObject var panel: CommentPanel

    var body: some View {
        let place = panel.target.map(model.words) ?? ""
        Form {
            Section(place) {
                Writing(model: model, label: "Comment \(place.lowercasedFirst)", prompt: "Add a comment", action: "Comment", text: $panel.text, send: {
                    guard let target = panel.target, model.addComment(panel.text, at: target) else { return false }
                    panel.cancel()
                    return true
                }, focuses: true)
            }
        }
    }
}

/// A comment, its replies, and a field to answer.
private struct CommentThread: View {
    @ObservedObject var model: DocumentModel
    @ObservedObject var panel: CommentPanel
    let id: String
    @State private var deleting = false

    var body: some View {
        if let c = model.comments.first(where: { $0.id == id }) {
            Form {
                Section(model.details(of: c)) {
                    message(c.author, c.text)
                    ForEach(Array(c.replies.enumerated()), id: \.offset) { message($1.author, $1.text) }
                }
                Section {
                    Writing(model: model, label: "Reply to comment", prompt: "Reply", action: "Reply",
                            text: Binding { panel.replies[id] ?? "" } set: { panel.replies[id] = $0 }) {
                        guard model.replyToComment(id, panel.replies[id] ?? "") else { return false }
                        panel.replies[id] = nil
                        return true
                    }
                }
                Section {
                    ResolveButton(model: model, comment: c) { if !c.resolved { panel.showList() } }
                    Button("Delete Thread", systemImage: "trash", role: .destructive) { deleting = true }
                        .foregroundStyle(.red)
                        .confirmationDialog("Delete this comment and its replies?", isPresented: $deleting, titleVisibility: .visible) {
                            Button("Delete Thread", role: .destructive) {
                                Task {
                                    await model.waitForFiles()
                                    if model.removeComment(id) { panel.showList() }
                                }
                            }
                        } message: {
                            Text("This can’t be undone here.")
                        }
                }
            }
        } else {
            ContentUnavailableView("This comment was deleted", systemImage: "text.bubble")
        }
    }

    private func message(_ author: String?, _ text: String) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(author ?? "Someone").font(.subheadline.weight(.semibold))
            Text(text).textSelection(.enabled)
        }
        .accessibilityElement(children: .combine)
    }
}
