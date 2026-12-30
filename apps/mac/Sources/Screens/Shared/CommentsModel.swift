import Foundation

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
            "author": Host.personName,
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
            "author": Host.personName,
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
