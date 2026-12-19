import AppKit
import SwiftUI

/// A review comment on the open screen, from its document.
struct DocComment: Identifiable, Hashable {
    let id: String
    let node: String?
    let x: Double?
    let y: Double?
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
        author = v["author"]?.string
        resolved = v["resolved"]?.bool ?? false
    }
}

extension DocumentModel {
    var comments: [DocComment] {
        reply?.document["comments"]?.array?.compactMap(DocComment.init) ?? []
    }

    /// Adds a comment on the selected layer, or on the screen.
    func addComment(_ text: String) {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, let core else { return }
        var fields: [String: Any] = [
            "text": trimmed,
            "author": NSFullUserName(),
            "created": ISO8601DateFormatter().string(from: Date()),
        ]
        if let selection { fields["node"] = selection }
        // Comments are not per breakpoint.
        guard var request = command("add_comment", fields) else { return }
        request["breakpoint"] = nil
        do {
            try core.call(request)
            reload()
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
            let on = c.node.map { id in " (on `\(id)`, \(screen?.node(id)?.displayName ?? id))" } ?? ""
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
    @State private var draft = ""
    @State private var showResolved = false

    var body: some View {
        let all = model.comments
        let open = all.filter { !$0.resolved }
        let resolved = all.filter(\.resolved)
        Section {
            TextField("Comment", text: $draft, prompt: Text("Add a comment"), axis: .vertical)
                .lineLimit(2...6)
                .onSubmit(add)
            HStack {
                Text(model.selectedNode.map { "On \($0.displayName)" } ?? "On the screen")
                    .font(.caption).foregroundStyle(.secondary)
                Spacer()
                Button("Add", action: add)
                    .keyboardShortcut(.return, modifiers: .command)
                    .disabled(draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
        } header: {
            Text("New comment")
        }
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
        }
        if !resolved.isEmpty {
            Section {
                DisclosureGroup("Resolved (\(resolved.count))", isExpanded: $showResolved) {
                    ForEach(resolved) { row($0) }
                }
            }
        }
    }

    private func add() {
        model.addComment(draft)
        draft = ""
    }

    private func row(_ c: DocComment) -> some View {
        HStack(alignment: .firstTextBaseline) {
            VStack(alignment: .leading, spacing: 2) {
                Text(c.text).foregroundStyle(c.resolved ? .secondary : .primary)
                Text([c.node.map { model.reply?.screen.node($0)?.displayName ?? $0 }, c.author]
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
