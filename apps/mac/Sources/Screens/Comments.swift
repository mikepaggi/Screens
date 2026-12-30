import AppKit
import SwiftUI

/// The box that pops up over the canvas to write a new comment.
struct CommentComposer: View {
    let place: String
    let done: (String?) -> Void
    @State private var text = ""
    @FocusState private var focused: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(place).font(.ui(.caption1)).foregroundStyle(.secondary)
            TextField("Comment", text: $text, prompt: Text("Add a comment"), axis: .vertical)
                .lineLimit(3...8)
                .textFieldStyle(.plain)
                .focused($focused)
                .onSubmit { done(text) }
                .accessibilityLabel("Comment \(place.prefix(1).lowercased() + place.dropFirst())")
            HStack {
                Spacer()
                Button("Cancel") { done(nil) }
                    .keyboardShortcut(.cancelAction)
                    .sizedButtons()
                Button("Comment") { done(text) }
                    .keyboardShortcut(.return, modifiers: .command)
                    .sizedButtons(prominent: true)
                    .disabled(text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
        }
        .padding(12)
        .followsTextSize()
        .frame(width: TextSize.panel(280, growth: 0.6))
        .onAppear { focused = true }
    }
}

/// The window toolbar's comments button, with how many are open on this
/// screen. Opens the comments popover.
struct CommentsToolbarButton: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        let count = model.comments.filter { !$0.resolved }.count
        Button { model.showingComments.toggle() } label: {
            HStack(spacing: 4) {
                Image(systemName: "text.bubble")
                if count > 0 { Text("\(count)").font(.control(upTo: 1.3)).monospacedDigit().foregroundStyle(.secondary) }
            }
            .padding(.horizontal, 4)
        }
        .help("Comments (Shift-Cmd-C): read and resolve this screen’s comments, or copy them for an agent")
        .accessibilityLabel("Comments")
        .accessibilityValue(count == 0 ? "No open comments" : "\(count) open")
        .popover(isPresented: $model.showingComments, arrowEdge: .bottom) {
            CommentsPopover(model: model)
        }
        .disabled(model.reply == nil)
    }
}

/// The screen's comments: open a thread, resolve, delete, and hand the open
/// ones to an agent.
struct CommentsPopover: View {
    @ObservedObject var model: DocumentModel
    @State private var showResolved = false

    var body: some View {
        let all = model.comments
        let open = all.filter { !$0.resolved }
        let resolved = all.filter(\.resolved)
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text(open.isEmpty ? "No open comments" : open.count == 1 ? "1 open comment" : "\(open.count) open comments")
                    .font(.ui(.headline))
                    .accessibilityAddTraits(.isHeader)
                Spacer()
                Button("Copy for Agent") {
                    NSPasteboard.general.clearContents()
                    NSPasteboard.general.setString(model.agentPrompt, forType: .string)
                    model.announce(open.count == 1 ? "Copied 1 comment for an agent" : "Copied \(open.count) comments for an agent")
                }
                .controlSize(TextSize.control(.small))
                .sizedButtons()
                .disabled(open.isEmpty)
                .help("Copy the open comments as a request for any agent connected to Screens over MCP")
            }
            if !all.isEmpty {
                ScrollView {
                    VStack(alignment: .leading, spacing: 10) {
                        ForEach(open) { row($0) }
                        if !resolved.isEmpty {
                            if !open.isEmpty { Divider() }
                            DisclosureGroup("Resolved (\(resolved.count))", isExpanded: $showResolved) {
                                VStack(alignment: .leading, spacing: 10) {
                                    ForEach(resolved) { row($0) }
                                }
                                .padding(.top, 8)
                            }
                        }
                    }
                }
                .frame(maxHeight: 360)
                // A scroll view gives up its height to fit the popover, so without
                // this the popover keeps its size as comments come and go.
                .fixedSize(horizontal: false, vertical: true)
            }
            Divider()
            Text("To add one, choose Comment in the tool bar (C), then click to drop a pin or drag over an area.")
                .font(.ui(.callout))
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(14)
        .followsTextSize()
        .frame(width: TextSize.panel(360, growth: 0.6))
    }

    private func row(_ c: DocComment) -> some View {
        HStack(alignment: .firstTextBaseline) {
            if c.resolved {
                // Resolved comments have no pin to open a thread over.
                summary(c).accessibilityElement(children: .combine)
            } else {
                Button { model.threadRequest = c.id } label: { summary(c).contentShape(.rect) }
                    .buttonStyle(.plain)
                    .help("Open the thread at its pin")
                    .accessibilityHint("Opens the thread")
                    .accessibilityAction(named: "Select layer") { if let node = c.node { model.selection = node } }
            }
            Button {
                model.resolveComment(c.id, !c.resolved)
            } label: {
                Image(systemName: c.resolved ? "arrow.uturn.backward" : "checkmark.circle")
            }
            .buttonStyle(.borderless)
            .help(c.resolved ? "Reopen" : "Resolve")
            .accessibilityLabel(c.resolved ? "Reopen" : "Resolve")
            Button(role: .destructive) { model.removeComment(c.id) } label: { Image(systemName: "trash") }
                .buttonStyle(.borderless)
                .help("Delete")
                .accessibilityLabel("Delete")
        }
    }

    /// What a comment says, then its layer, author and number of replies.
    private func summary(_ c: DocComment) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(c.text).foregroundStyle(c.resolved ? .secondary : .primary)
                .fixedSize(horizontal: false, vertical: true)
            Text(model.details(of: c))
                .font(.ui(.caption1)).foregroundStyle(.secondary)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// Says when a popover that AppKit shows has finished opening.
@MainActor final class PopoverState: ObservableObject {
    @Published var isOpen = false
}

/// A comment's thread, in a popover over its pin: the comment, its replies,
/// a field to reply, and Resolve.
struct CommentThread: View {
    @ObservedObject var model: DocumentModel
    @ObservedObject var popover: PopoverState
    let id: String
    let close: () -> Void
    @State private var draft = ""
    @FocusState private var focused: Bool

    var body: some View {
        if let c = model.comments.first(where: { $0.id == id }) {
            VStack(alignment: .leading, spacing: 10) {
                HStack {
                    Text(c.resolved ? "Resolved" : "Comment").font(.ui(.headline))
                    Spacer()
                    Button {
                        model.resolveComment(c.id, !c.resolved)
                        if !c.resolved { close() }
                    } label: {
                        Image(systemName: c.resolved ? "arrow.uturn.backward.circle" : "checkmark.circle")
                    }
                    .buttonStyle(.borderless)
                    .help(c.resolved ? "Reopen" : "Resolve")
                    .accessibilityLabel(c.resolved ? "Reopen" : "Resolve")
                    Button(role: .destructive) {
                        model.removeComment(c.id)
                        close()
                    } label: { Image(systemName: "trash") }
                        .buttonStyle(.borderless)
                        .help("Delete thread")
                        .accessibilityLabel("Delete thread")
                }
                ScrollView {
                    VStack(alignment: .leading, spacing: 10) {
                        message(c.author, c.text)
                        ForEach(Array(c.replies.enumerated()), id: \.offset) { _, r in
                            Divider()
                            message(r.author, r.text)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .frame(maxHeight: 260)
                .fixedSize(horizontal: false, vertical: true)
                // VoiceOver takes an area with one text in it for that text, and
                // would pass over a first reply. A new area is read afresh.
                .id(c.replies.isEmpty)
                TextField("Reply", text: $draft, prompt: Text("Reply"), axis: .vertical)
                    .lineLimit(1...6)
                    .textFieldStyle(.roundedBorder)
                    .focused($focused)
                    .onSubmit(send)
                    .accessibilityLabel("Reply to comment")
                HStack {
                    Spacer()
                    Button("Reply", action: send)
                        .sizedButtons()
                        .keyboardShortcut(.return, modifiers: .command)
                        .disabled(draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }
            }
            .padding(12)
            .followsTextSize()
            .frame(width: TextSize.panel(300, growth: 0.6))
            // The popover gives the keyboard to its first button as it opens. On
            // macOS 26 that is after this view has appeared, so this asks again.
            .task { focused = true }
            .onChange(of: popover.isOpen) { _, isOpen in if isOpen { focused = true } }
        } else {
            Text("This comment was deleted.").padding(12)
        }
    }

    private func message(_ author: String?, _ text: String) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(author ?? "Someone").font(.ui(.callout).weight(.semibold))
            Text(text).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
        }
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isStaticText)
    }

    private func send() {
        model.replyToComment(id, draft)
        draft = ""
    }
}
