import AppKit
import SwiftUI

// MARK: - Views

/// Which repository the project uses, in the changes popover, with what can
/// be changed about it.
struct HistoryRow: View {
    @ObservedObject var model: DocumentModel
    let history: GitHistory
    @State private var confirmRestore = false

    private var title: String {
        history.local ? "Local history, for this project only" : "In the “\(history.name)” repository"
    }

    private var detail: String? {
        if let note = model.historyNote { return note }
        guard let around = history.surrounding, around.choice != .keep else { return nil }
        return "The project is inside the “\(around.name)” repository, but doesn’t use it."
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 8) {
                Label(title, systemImage: history.local ? "internaldrive" : "folder")
                    .font(.ui(.callout))
                    .foregroundStyle(.secondary)
                    .lineLimit(2)
                    .help(history.root)
                Spacer(minLength: 0)
                if let around = history.surrounding {
                    Button("Change…") {
                        model.showingGit = false
                        model.choosingRepository = around
                    }
                    .accessibilityLabel("Change repository")
                    .help("Use the “\(around.name)” repository instead")
                }
                if let backup = history.backup {
                    Menu("Local History") {
                        Button("Show Backup in Finder") {
                            NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: backup.folder)])
                        }
                        Button("Put Back…") { confirmRestore = true }
                    }
                    .fixedSize()
                    .help("The history this project had before it used this repository")
                }
            }
            .sizedButtons()
            .controlSize(TextSize.control(.small))
            .disabled(model.gitBlocked)
            if let detail {
                Text(detail).font(.ui(.callout)).fixedSize(horizontal: false, vertical: true)
            }
            if let synced = history.synced {
                Label("\(synced.title). \(synced.advice)", systemImage: "exclamationmark.triangle")
                    .font(.ui(.callout))
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityLabel("Warning: \(synced.title). \(synced.advice)")
            }
        }
        .confirmationDialog("Put the local history back?", isPresented: $confirmRestore) {
            Button("Put Back") { Task { if let error = await model.chooseRepository("restore") { model.gitError = error } } }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("The project uses its own history again. Its files stay as they are, and so do commits already made in “\(history.name)”.")
        }
    }
}

/// Asks which repository to use, after a project with local history was moved
/// into another one.
struct RepositorySheet: View {
    @ObservedObject var model: DocumentModel
    let around: GitHistory.Surrounding
    @Environment(\.dismiss) private var dismiss
    /// Why the last try failed.
    @State private var failure: String?
    private var choosing: Bool { model.gitSync == .choosing }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("Use the “\(around.name)” repository?")
                .font(.ui(.headline))
                .accessibilityAddTraits(.isHeader)
            text("This project has a local history of its own, and is now inside another repository. While it keeps its own, git leaves its files out of “\(around.name)”.")
            Text(around.root)
                .font(.ui(.callout))
                .foregroundStyle(.secondary)
                .lineLimit(2)
                .truncationMode(.middle)
                .accessibilityLabel("Repository folder: \(around.root)")
            option("Use “\(around.name)”", "folder",
                   "Your files stay as they are, and show up as new files to commit there. "
                   + (around.onlyLocal.map { "The local history (\($0)) moves to a backup, which you can put back." }
                      ?? "The local history has no commits yet."))
            option("Keep separate history", "internaldrive", "Nothing changes. You can switch later in Changes.")
            if let failure {
                Label(failure.prefix(1).uppercased() + failure.dropFirst(), systemImage: "exclamationmark.triangle")
                    .foregroundStyle(.red)
                    .font(.ui(.callout))
                    .textSelection(.enabled)
                    .fixedSize(horizontal: false, vertical: true)
            }
            if choosing, model.gitSyncSlow {
                HStack(spacing: 8) {
                    ProgressView().controlSize(TextSize.control(.small)).accessibilityHidden(true)
                    Text(GitSync.choosing.title).foregroundStyle(.secondary)
                }
            }
            // Side by side, or stacked when large text needs the room.
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 8) { notNow; Spacer(); keep; use }
                VStack(alignment: .trailing, spacing: 8) { use; keep; notNow }.frame(maxWidth: .infinity, alignment: .trailing)
            }
        }
        .padding(20)
        .followsTextSize()
        .frame(width: TextSize.panel(460, growth: 0.6))
        .disabled(choosing && model.gitSyncSlow)
        .interactiveDismissDisabled(choosing)
    }

    private var notNow: some View {
        Button("Not Now") { dismiss() }.sizedButtons().keyboardShortcut(.cancelAction)
    }
    private var keep: some View {
        Button("Keep Separate") { choose("keep") }.sizedButtons()
    }
    private var use: some View {
        Button("Use “\(around.name)”") { choose("switch") }.sizedButtons(prominent: true).keyboardShortcut(.defaultAction)
    }

    private func choose(_ choice: String) {
        Task {
            failure = await model.chooseRepository(choice)
            if failure == nil { dismiss() }
        }
    }

    private func text(_ words: String) -> some View {
        Text(words).fixedSize(horizontal: false, vertical: true)
    }

    private func option(_ title: String, _ symbol: String, _ detail: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Image(systemName: symbol).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(title).fontWeight(.semibold)
                text(detail).foregroundStyle(.secondary)
            }
        }
        .accessibilityElement(children: .combine)
    }
}
