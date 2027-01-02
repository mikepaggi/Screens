import SwiftUI

/// How the core labels the look of a component in one variant or state.
func lookTitle(_ label: String?) -> String {
    guard let label else { return "Default" }
    if label.hasPrefix("state:") { return componentStateTitle(String(label.dropFirst(6))) }
    return label.replacingOccurrences(of: "=", with: ": ")
}

// MARK: - Choosing a state

/// The state shown, on glass beside the breakpoints.
struct StateBar: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        Menu { StateItems(model: model) } label: {
            HStack(spacing: 6) {
                Image(systemName: "square.stack.3d.down.right")
                Text(model.state.map(stateTitle) ?? "Normal").lineLimit(1)
                Image(systemName: "chevron.down").font(.ui(.caption2, upTo: barScale).weight(.semibold))
            }
            .font(.ui(upTo: barScale))
            .padding(.horizontal, 10)
            .frame(height: TextSize.scaled(28, upTo: barScale))
            .contentShape(.capsule)
        }
        .menuIndicator(.hidden)
        .buttonStyle(.plain)
        .fixedSize()
        .padding(4)
        .canvasBarGlass()
        .help("Choose the state of the screen to show and edit, such as empty or error")
        .accessibilityLabel("State")
        .accessibilityValue(model.state.map(stateTitle) ?? "Normal design")
    }
}
