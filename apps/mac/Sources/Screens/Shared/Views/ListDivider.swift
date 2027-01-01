import SwiftUI

/// The line between the screens and the layers. Drag it, or press Up and Down
/// Arrow on it, to give either more room. Double-click it or press Return to
/// fit the screens again. On iPad it has a handle, with a menu that does the same.
struct ListDivider: View {
    let height: CGFloat
    let range: ClosedRange<CGFloat>
    /// 0 to fit the rows.
    @Binding var chosen: Double
    /// The height when the drag began.
    @State private var start: CGFloat?

    #if os(macOS)
    private let stepHeight: CGFloat = 20

    var body: some View {
        Divider()
            .overlay {
                Color.clear
                    .frame(height: 10)
                    .contentShape(.rect)
                    .pointerStyle(.rowResize)
                    .gesture(drag(after: 1))
                    .simultaneousGesture(doubleTap)
                    .help("Drag to resize. Double-click to fit the screens.")
                    // Only from the keyboard, so a drag leaves the focus where it was.
                    .focusable(interactions: .activate)
                    .onKeyPress(keys: [.upArrow, .downArrow, .return], action: press)
                    .accessibilityRepresentation {
                        Slider(value: Binding(get: { min(max(height, range.lowerBound), range.upperBound) }, set: { set($0) }), in: sliderRange, step: stepHeight) {
                            Text("Height of Screens list")
                        }
                        .accessibilityValue("\(Int(height)) points")
                        .accessibilityAction(named: "Fit the screens", fit)
                    }
            }
    }

    /// A slider can't have an empty range, as before the first layout.
    private var sliderRange: ClosedRange<CGFloat> { range.lowerBound...max(range.upperBound, range.lowerBound + stepHeight) }
    #else
    static let thickness: CGFloat = 28
    private let stepHeight: CGFloat = 30
    @FocusState private var focused: Bool

    var body: some View {
        ZStack {
            Divider()
            Capsule()
                // In the foreground style it is given: in the sidebar, `.secondary` is too faint.
                .fill(focused ? AnyShapeStyle(Color.accentColor) : AnyShapeStyle(.foreground))
                .frame(width: 36, height: 5)
        }
        .frame(maxWidth: .infinity)
        .frame(height: Self.thickness)
        // A finger needs more than the line; this reaches over the lists' edges.
        .contentShape(Rectangle().inset(by: -8))
        .contextMenu { items }
        .highPriorityGesture(drag(after: 2))
        .simultaneousGesture(doubleTap)
        .focusable()
        .focused($focused)
        .onKeyPress(keys: [.upArrow, .downArrow, .return], action: press)
        // Over the lists, which are beside it.
        .zIndex(1)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Height of Screens list")
        .accessibilityValue("\(Int(height)) points")
        .accessibilityAdjustableAction { step($0 == .increment ? 1 : -1) }
        .accessibilityActions { items }
    }

    @ViewBuilder private var items: some View {
        Button("More Room for Screens", systemImage: "arrow.down") { step(3) }
        Button("More Room for Layers", systemImage: "arrow.up") { step(-3) }
        Button("Fit the Screens", systemImage: "arrow.up.and.line.horizontal.and.arrow.down", action: fit)
    }
    #endif

    private func drag(after distance: CGFloat) -> some Gesture {
        // The divider moves with the drag, so not its own coordinates.
        DragGesture(minimumDistance: distance, coordinateSpace: .global)
            .onChanged { drag in
                let from = start ?? height
                start = from
                set(from + drag.translation.height)
            }
            .onEnded { _ in start = nil }
    }

    private var doubleTap: some Gesture { TapGesture(count: 2).onEnded(fit) }

    private func press(_ press: KeyPress) -> KeyPress.Result {
        switch press.key {
        case .upArrow: step(-1)
        case .downArrow: step(1)
        default: fit()
        }
        return .handled
    }

    private func set(_ height: CGFloat) { chosen = min(max(height, range.lowerBound), range.upperBound) }
    private func step(_ steps: CGFloat) { set(height + steps * stepHeight) }
    private func fit() { chosen = 0 }
}
