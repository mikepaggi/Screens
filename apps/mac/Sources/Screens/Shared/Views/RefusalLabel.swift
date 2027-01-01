import SwiftUI

/// Why a change was refused, or would be if saved.
struct RefusalLabel: View {
    let refusal: Refusal

    var body: some View {
        Label {
            #if os(macOS)
            VStack(alignment: .leading, spacing: 4) {
                Text(refusal.title).font(.ui(.headline))
                reasons.foregroundStyle(.secondary)
            }
            #else
            VStack(alignment: .leading, spacing: 2) {
                Text(refusal.title).font(.ui(.subheadline).bold())
                reasons.font(.ui(.subheadline))
            }
            #endif
        } icon: {
            Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.orange)
        }
        #if os(macOS)
        .accessibilityElement(children: .combine)
        #else
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(refusal.title). \(refusal.reasons.joined(separator: " "))")
        #endif
    }

    private var reasons: some View {
        ForEach(refusal.reasons, id: \.self) { Text($0).fixedSize(horizontal: false, vertical: true) }
    }
}
