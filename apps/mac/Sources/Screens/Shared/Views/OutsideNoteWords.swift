import SwiftUI

/// What the note about changes made outside the app says.
struct OutsideNoteWords: View {
    let title: String
    let caption: String
    /// Why they can't be undone.
    let problem: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title).font(.ui(.headline))
            Text(caption).font(.ui(.callout)).foregroundStyle(.secondary)
            if let problem { Text(problem).font(.ui(.callout)).foregroundStyle(.secondary) }
        }
        .fixedSize(horizontal: false, vertical: true)
        .accessibilityElement(children: .combine)
    }
}
