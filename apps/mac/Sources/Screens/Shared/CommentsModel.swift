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

/// Where an open comment shows on the canvas, in screen points.
struct CommentPlace {
    let comment: DocComment
    /// Its pin: the top right corner of the layer or area, or the point.
    let pin: CGPoint
    /// The area it is about, when it is about one.
    let area: CGRect?
}

extension DocumentModel {
    var comments: [DocComment] {
        reply?.document["comments"]?.array?.compactMap(DocComment.init) ?? []
    }

    var openComments: [DocComment] { comments.filter { !$0.resolved } }

    /// The open comments that have a place here. One on a layer that isn't
    /// shown, such as at another breakpoint, has none.
    var commentPlaces: [CommentPlace] {
        guard let screen = reply?.screen else { return [] }
        return openComments.compactMap { c in
            if let id = c.node, let node = screen.node(id) {
                let r = node.rect.cgRect
                return CommentPlace(comment: c, pin: CGPoint(x: r.maxX, y: r.minY), area: nil)
            }
            guard let x = c.x, let y = c.y else { return nil }
            guard let w = c.w, let h = c.h else { return CommentPlace(comment: c, pin: CGPoint(x: x, y: y), area: nil) }
            let r = CGRect(x: x, y: y, width: w, height: h)
            return CommentPlace(comment: c, pin: CGPoint(x: r.maxX, y: r.minY), area: r)
        }
    }

    /// "On Title", for the box a new comment is written in.
    func words(for target: CommentTarget) -> String {
        switch target {
        case .layer(let id, _): "On \(reply?.screen.node(id)?.displayName ?? id)"
        case .point: "On the screen"
        case .area(let r): "On an area, \(formatted(r.width.rounded())) × \(formatted(r.height.rounded())) pt"
        }
    }

    /// Where a new comment on a layer goes, or with none in the middle of the screen.
    func commentTarget(on id: String?) -> CommentTarget? {
        guard let screen = reply?.screen else { return nil }
        if let id, let node = screen.node(id) { return .layer(id, node.rect.cgRect) }
        return .point(CGPoint(x: screen.width / 2, y: screen.height / 2))
    }

    /// A comment's layer, author and number of replies.
    func details(of c: DocComment) -> String {
        [c.node.map { reply?.screen.node($0)?.displayName ?? $0 } ?? (c.w != nil ? "Area" : nil), c.author,
         c.replies.isEmpty ? nil : c.replies.count == 1 ? "1 reply" : "\(c.replies.count) replies"]
            .compactMap { $0 }.joined(separator: " · ")
    }

    /// Adds a comment where the Comment tool placed it. False when it wasn't saved.
    @discardableResult
    func addComment(_ text: String, at target: CommentTarget) -> Bool {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, let core else { return false }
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
        guard var request = command("add_comment", fields) else { return false }
        request["breakpoint"] = nil
        request["state"] = nil
        do {
            try core.save(request)
            reload()
            announce("Comment added")
            return true
        } catch {
            report(error, "Couldn’t add the comment")
            return false
        }
    }

    @discardableResult
    func replyToComment(_ id: String, _ text: String) -> Bool {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return false }
        return commentCommand("reply_comment", id, [
            "text": trimmed,
            "author": Host.personName,
            "created": ISO8601DateFormatter().string(from: Date()),
        ], done: "Reply added")
    }

    @discardableResult
    func resolveComment(_ id: String, _ resolved: Bool = true) -> Bool {
        commentCommand("resolve_comment", id, ["resolved": resolved], done: resolved ? "Resolved" : "Reopened")
    }

    @discardableResult
    func removeComment(_ id: String) -> Bool {
        commentCommand("remove_comment", id, [:], done: "Comment deleted")
    }

    private func commentCommand(_ cmd: String, _ id: String, _ extra: [String: Any], done: String) -> Bool {
        guard let core, var request = command(cmd, extra.merging(["comment": id]) { a, _ in a }) else { return false }
        request["breakpoint"] = nil
        request["state"] = nil
        do {
            try core.save(request)
            reload()
            announce(done)
            return true
        } catch {
            report(error, "Couldn’t change the comment")
            return false
        }
    }

    func copyCommentsForAgent() {
        Host.copy(agentPrompt)
        announce("Copied \(counted(openComments.count, "comment")) for an agent")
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
