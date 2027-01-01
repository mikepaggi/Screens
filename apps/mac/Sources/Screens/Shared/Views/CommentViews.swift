import SwiftUI

/// A comment and its replies, each with who wrote it.
struct CommentMessages: View {
    let comment: DocComment

    var body: some View {
        message(comment.author, comment.text)
        ForEach(Array(comment.replies.enumerated()), id: \.offset) { _, reply in
            #if os(macOS)
            // A form has lines of its own.
            Divider()
            #endif
            message(reply.author, reply.text)
        }
    }

    private func message(_ author: String?, _ text: String) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            #if os(macOS)
            Text(author ?? "Someone").font(.ui(.callout).weight(.semibold))
            #else
            Text(author ?? "Someone").font(.ui(.subheadline).weight(.semibold))
            #endif
            Text(text).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
        }
        .accessibilityElement(children: .combine)
        #if os(macOS)
        .accessibilityAddTraits(.isStaticText)
        #endif
    }
}

/// Resolves a comment, or opens it again. Only its symbol shows on the Mac.
struct ResolveButton: View {
    let model: DocumentModel
    let comment: DocComment
    var done: () -> Void = {}

    private var title: String { comment.resolved ? "Reopen" : "Resolve" }

    var body: some View {
        Button {
            Task {
                // None can be saved while files that changed elsewhere are read.
                await model.waitForFiles()
                if model.resolveComment(comment.id, !comment.resolved) { done() }
            }
        } label: {
            #if os(macOS)
            Image(systemName: symbol)
            #else
            Label(title, systemImage: symbol)
                .frame(minWidth: 44, minHeight: 44)
                .contentShape(.rect)
            #endif
        }
        .buttonStyle(.borderless)
        #if os(macOS)
        .help(title)
        .accessibilityLabel(title)
        #else
        // The check mark in it would say that it is.
        .accessibilityRemoveTraits(.isSelected)
        #endif
    }

    private var symbol: String { comment.resolved ? "arrow.uturn.backward.circle" : "checkmark.circle" }
}

/// What a comment says, then its layer, author and number of replies.
struct CommentSummary: View {
    let model: DocumentModel
    let comment: DocComment

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(comment.text).foregroundStyle(comment.resolved ? .secondary : .primary)
                .fixedSize(horizontal: false, vertical: true)
            Text(model.details(of: comment)).font(.ui(.caption1)).foregroundStyle(.secondary)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// Shows and hides the comments, with how many are open on this screen.
struct CommentsButton: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        let count = model.openComments.count
        Button { model.showingComments.toggle() } label: {
            HStack(spacing: 4) {
                Image(systemName: "text.bubble")
                if count > 0 {
                    Text("\(count)").monospacedDigit()
                        #if os(macOS)
                        .font(.control(upTo: 1.3)).foregroundStyle(.secondary)
                        #endif
                }
            }
            #if os(macOS)
            .padding(.horizontal, 4)
            #endif
        }
        #if os(macOS)
        .help("Comments (Shift-Cmd-C): read and resolve this screen’s comments, or copy them for an agent")
        #endif
        .accessibilityLabel("Comments")
        .accessibilityValue(count == 0 ? "No open comments" : "\(count) open")
        .disabled(model.reply == nil)
    }
}
