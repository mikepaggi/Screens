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
            Text(place).font(.caption).foregroundStyle(.secondary)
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
                Button("Comment") { done(text) }
                    .keyboardShortcut(.return, modifiers: .command)
                    .buttonStyle(.borderedProminent)
                    .disabled(text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
        }
        .padding(12)
        .frame(width: 280)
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
        // Comments are not per breakpoint.
        guard var request = command("add_comment", fields) else { return }
        request["breakpoint"] = nil
        do {
            try core.call(request)
            reload()
            inspectorTab = .comments
            announce("Comment added")
        } catch {
            report(error, "Couldn’t add the comment")
        }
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
            return "- \(c.id)\(on): \(c.text)"
        }
        return """
        Please address these review comments on the Screens screen `\(screenID ?? "")`\(screen.map { " (\($0.name))" } ?? ""). \
        Use the Screens MCP tools (screens_get_screen, then the edit tools), keep to the design system, \
        and mark each one done with screens_resolve_comment.

        \(lines.joined(separator: "\n"))
        """
    }
}

/// The Comments tab of the inspector: add, resolve, delete, and hand the
/// open ones to an agent.
struct CommentsSection: View {
    @ObservedObject var model: DocumentModel
    @State private var showResolved = false

    var body: some View {
        let all = model.comments
        let open = all.filter { !$0.resolved }
        let resolved = all.filter(\.resolved)
        Section {
            if open.isEmpty { Text("No open comments").foregroundStyle(.secondary) }
            ForEach(open) { row($0) }
        } header: {
            HStack {
                Text("Open")
                Spacer()
                Button("Copy for Agent") {
                    NSPasteboard.general.clearContents()
                    NSPasteboard.general.setString(model.agentPrompt, forType: .string)
                    model.announce("Copied \(open.count) comments for an agent")
                }
                .buttonStyle(.borderless)
                .disabled(open.isEmpty)
                .help("Copy the open comments as a request for any agent connected to Screens over MCP")
            }
        } footer: {
            Text("To add one, choose Comment in the toolbar (C), then click to drop a pin or drag over an area.")
                .foregroundStyle(.secondary)
        }
        if !resolved.isEmpty {
            Section {
                DisclosureGroup("Resolved (\(resolved.count))", isExpanded: $showResolved) {
                    ForEach(resolved) { row($0) }
                }
            }
        }
    }

    private func row(_ c: DocComment) -> some View {
        HStack(alignment: .firstTextBaseline) {
            VStack(alignment: .leading, spacing: 2) {
                Text(c.text).foregroundStyle(c.resolved ? .secondary : .primary)
                Text([c.node.map { model.reply?.screen.node($0)?.displayName ?? $0 } ?? (c.w != nil ? "Area" : nil), c.author]
                    .compactMap { $0 }.joined(separator: " · "))
                    .font(.caption).foregroundStyle(.secondary)
            }
            .accessibilityElement(children: .combine)
            .accessibilityAction(named: "Select layer") { if let node = c.node { model.selection = node } }
            Spacer()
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
        .contentShape(.rect)
        .onTapGesture { if let node = c.node { model.selection = node } }
    }
}
