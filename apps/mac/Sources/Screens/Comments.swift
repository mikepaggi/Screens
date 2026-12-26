import AppKit
import SwiftUI

/// Where a new comment goes: a layer (with its rect, to show it), a point,
/// or an area dragged out on the canvas. Rects are in screen points.
enum CommentTarget: Equatable {
    case layer(String, CGRect)
    case point(CGPoint)
    case area(CGRect)

    var rect: CGRect {
        switch self {
        case .layer(_, let r), .area(let r): r
        case .point(let p): CGRect(origin: p, size: .zero)
        }
    }
}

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
                .accessibilityLabel("Comment on \(place)")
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

/// A review comment on the open screen, from its document.
struct DocComment: Identifiable, Hashable {
    let id: String
    let node: String?
    let x: Double?
    let y: Double?
    /// With `x`, `y`: the area the comment is about.
    let w: Double?
    let h: Double?
    let text: String
    let author: String?
    let resolved: Bool
    /// The thread: answers, oldest first.
    let replies: [Reply]

    struct Reply: Hashable {
        let text: String
        let author: String?
    }

    init?(_ v: JSONValue) {
        guard let id = v["id"]?.string, let text = v["text"]?.string else { return nil }
        self.id = id
        self.text = text
        node = v["node"]?.string
        x = v["x"]?.number
        y = v["y"]?.number
        w = v["w"]?.number
        h = v["h"]?.number
        author = v["author"]?.string
        resolved = v["resolved"]?.bool ?? false
        replies = v["replies"]?.array?.compactMap { r in
            r["text"]?.string.map { Reply(text: $0, author: r["author"]?.string) }
        } ?? []
    }
}

extension DocumentModel {
    var comments: [DocComment] {
        reply?.document["comments"]?.array?.compactMap(DocComment.init) ?? []
    }

    /// Adds a comment where the Comment tool placed it.
    func addComment(_ text: String, at target: CommentTarget) {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, let core else { return }
        var fields: [String: Any] = [
            "text": trimmed,
            "author": NSFullUserName(),
            "created": ISO8601DateFormatter().string(from: Date()),
        ]
        switch target {
        case .layer(let id, _):
            fields["node"] = id
        case .point(let p):
            fields["x"] = p.x.rounded()
            fields["y"] = p.y.rounded()
        case .area(let r):
            fields["x"] = r.minX.rounded()
            fields["y"] = r.minY.rounded()
            fields["w"] = r.width.rounded()
            fields["h"] = r.height.rounded()
        }
        // Comments are not per breakpoint or state.
        guard var request = command("add_comment", fields) else { return }
        request["breakpoint"] = nil
        request["state"] = nil
        do {
            try core.call(request)
            reload()
            announce("Comment added")
        } catch {
            report(error, "Couldn’t add the comment")
        }
    }

    func replyToComment(_ id: String, _ text: String) {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        commentCommand("reply_comment", id, [
            "text": trimmed,
            "author": NSFullUserName(),
            "created": ISO8601DateFormatter().string(from: Date()),
        ], done: "Reply added")
    }

    func resolveComment(_ id: String, _ resolved: Bool = true) {
        commentCommand("resolve_comment", id, ["resolved": resolved], done: resolved ? "Resolved" : "Reopened")
    }

    func removeComment(_ id: String) {
        commentCommand("remove_comment", id, [:], done: "Comment deleted")
    }

    private func commentCommand(_ cmd: String, _ id: String, _ extra: [String: Any], done: String) {
        guard let core, var request = command(cmd, extra.merging(["comment": id]) { a, _ in a }) else { return }
        request["breakpoint"] = nil
        request["state"] = nil
        do {
            try core.call(request)
            reload()
            announce(done)
        } catch {
            report(error, "Couldn’t change the comment")
        }
    }

    /// Open comments as a request an agent can act on through the Screens
    /// MCP tools, for pasting into any agent chat.
    var agentPrompt: String {
        let screen = reply?.screen
        let lines = comments.filter { !$0.resolved }.map { c -> String in
            let on: String
            if let id = c.node {
                on = " (on `\(id)`, \(screen?.node(id)?.displayName ?? id))"
            } else if let x = c.x, let y = c.y, let w = c.w, let h = c.h {
                on = " (the area at \(formatted(x)), \(formatted(y)), \(formatted(w)) × \(formatted(h)) pt)"
            } else if let x = c.x, let y = c.y {
                on = " (at \(formatted(x)), \(formatted(y)))"
            } else {
                on = ""
            }
            let thread = c.replies.map { "\n  - \($0.author ?? "Someone") replied: \($0.text)" }.joined()
            return "- \(c.id)\(on): \(c.text)\(thread)"
        }
        return """
        Please address these review comments on the Screens screen `\(screenID ?? "")`\(screen.map { " (\($0.name))" } ?? ""). \
        Use the Screens MCP tools (screens_get_screen, then the edit tools), keep to the design system, \
        answer in each thread with screens_reply_comment, and mark each one done with screens_resolve_comment.

        \(lines.joined(separator: "\n"))
        """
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
            Text([c.node.map { model.reply?.screen.node($0)?.displayName ?? $0 } ?? (c.w != nil ? "Area" : nil), c.author,
                  c.replies.isEmpty ? nil : c.replies.count == 1 ? "1 reply" : "\(c.replies.count) replies"]
                .compactMap { $0 }.joined(separator: " · "))
                .font(.ui(.caption1)).foregroundStyle(.secondary)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// A comment's thread, in a popover over its pin: the comment, its replies,
/// a field to reply, and Resolve.
struct CommentThread: View {
    @ObservedObject var model: DocumentModel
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
            .onAppear { focused = true }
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
