import SwiftUI

// How deep a layer is nested, as indent guides in the layers panel. On the canvas,
// `Shared/NestingOutlines.swift` outlines the frames the selected layer is inside.

/// A line for each frame a row of the layers panel is inside, under that
/// frame's arrow. The lines of the frames around the selection are thicker as
/// well as darker.
struct IndentGuides: View {
    /// How far each level is indented.
    static let step: CGFloat = 14

    /// The frames the row is inside, outermost first.
    let path: [String]
    let selected: Set<String>
    @Environment(\.colorSchemeContrast) private var contrast

    var body: some View {
        HStack(spacing: 0) {
            ForEach(path, id: \.self) { frame in
                let on = selected.contains(frame)
                Rectangle()
                    .fill(on ? AnyShapeStyle(.primary.opacity(contrast == .increased ? 1 : 0.6))
                          : AnyShapeStyle(.primary.opacity(contrast == .increased ? 0.5 : 0.18)))
                    .frame(width: on ? (contrast == .increased ? 3 : 2) : 1)
                    .frame(width: Self.step)
            }
        }
        .accessibilityHidden(true)
        .allowsHitTesting(false)
    }
}
