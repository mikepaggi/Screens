import SwiftUI

// The buttons over the canvas for what is done with the pointer, a finger or
// keys there. They are the same in both apps, but larger on iPad, for fingers.

/// What these buttons need from a canvas.
@MainActor
protocol ControlledCanvas: MotionCanvas {
    var player: MotionPlayer { get }
    /// Nil for the middle of the canvas.
    func zoom(by factor: CGFloat, around point: CGPoint?)
    func setZoom(_ zoom: CGFloat)
    func fit()
    /// Gives the canvas the keyboard, so that Return and Escape are about the tool just chosen.
    func takeKeyboard()
    #if !os(macOS)
    /// Moves by half of what is in view.
    func page(dx: CGFloat, dy: CGFloat)
    /// Brings the selected layer into view.
    func revealSelection()
    #endif
}

/// Each app's `CanvasRef`, which has the canvas and how it is shown.
@MainActor
protocol CanvasHolder: ObservableObject {
    associatedtype Canvas: ControlledCanvas
    var view: Canvas? { get }
    var zoom: CGFloat { get }
    var motion: CanvasMotion { get }
}

extension CanvasHolder {
    /// Gives the canvas the keyboard after a page from the library was over it.
    func takeOver() {
        // It is hidden until SwiftUI has taken that away.
        DispatchQueue.main.async { [self] in
            view?.takeKeyboard()
            #if !os(macOS)
            view?.revealSelection()
            #endif
        }
    }
}

/// Pauses and plays the images that move. Only there while the canvas has any.
struct MotionControl<Holder: CanvasHolder>: View {
    @ObservedObject var canvas: Holder
    #if !os(macOS)
    @Environment(\.dynamicTypeSize) private var textSize
    #endif

    var body: some View {
        if canvas.motion != .none {
            let playing = canvas.motion.isPlaying
            Button { canvas.view?.player.toggle() } label: {
                barLabel(playing ? "Pause Motion" : "Play Motion", playing ? "pause.fill" : "play.fill")
            }
            #if os(macOS)
            .help(playing ? "Pause Motion (⌥⌘P)" : "Play Motion (⌥⌘P)")
            .buttonStyle(.plain)
            .padding(4)
            .fixedSize()
            .canvasBarGlass()
            #else
            .foregroundStyle(.primary)
            .padding(.horizontal, textSize.isAccessibilitySize ? 14 : 0)
            .glassEffect(.regular, in: .capsule)
            #endif
        }
    }
}

/// The same in the View menu.
struct MotionCommand<Holder: CanvasHolder>: View {
    @ObservedObject var canvas: Holder

    var body: some View {
        Button(canvas.motion.isPlaying ? "Pause Motion" : "Play Motion") { canvas.view?.player.toggle() }
            .keyboardShortcut("p", modifiers: [.command, .option])
            .disabled(canvas.motion == .none)
    }
}

/// Zoom buttons and the current level. On iPad, also a menu for what dragging does.
struct ZoomControl<Holder: CanvasHolder>: View {
    @ObservedObject var canvas: Holder

    private var percent: String { "\(Int((canvas.zoom * 100).rounded()))%" }

    var body: some View {
        #if os(macOS)
        HStack(spacing: 2) {
            zoomOut.help("Zoom Out")
            level
                .menuIndicator(.hidden)
                .fixedSize()
                .help("Zoom level")
            zoomIn.help("Zoom In")
        }
        .buttonStyle(.plain)
        .padding(4)
        .fixedSize()
        .canvasBarGlass()
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Zoom controls")
        #else
        HStack(spacing: 0) {
            move
            zoomOut
            level
            zoomIn
        }
        .foregroundStyle(.primary)
        .padding(.horizontal, 6)
        .glassEffect(.regular, in: .capsule)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Zoom controls")
        #endif
    }

    private var zoomOut: some View { Button { canvas.view?.zoom(by: 0.8, around: nil) } label: { barLabel("Zoom Out", "minus") } }
    private var zoomIn: some View { Button { canvas.view?.zoom(by: 1.25, around: nil) } label: { barLabel("Zoom In", "plus") } }

    private var level: some View {
        Menu {
            Button("Zoom to Fit") { canvas.view?.fit() }
            #if os(macOS)
            Divider()
            #endif
            ForEach([50, 100, 200, 400], id: \.self) { p in
                Button("\(p)%") { canvas.view?.setZoom(CGFloat(p) / 100) }
            }
        } label: {
            #if os(macOS)
            // As wide as the widest level (zoom stops at 3200%) at every level,
            // so the buttons stay put under the pointer.
            Text("3200%").hidden()
                .overlay { Text(percent) }
                .font(.ui(upTo: barScale))
                .monospacedDigit()
                .lineLimit(1)
                .padding(.horizontal, 4)
                .frame(height: TextSize.scaled(28, upTo: barScale))
                .contentShape(.rect)
            #else
            Text(percent).monospacedDigit().frame(minWidth: 64, minHeight: 44).contentShape(.rect)
            #endif
        }
        .accessibilityLabel("Zoom")
        .accessibilityValue(percent)
    }

    #if !os(macOS)
    private var move: some View {
        Menu {
            // Stays open, to move more than once.
            Group {
                Button("Move Up", systemImage: "arrow.up") { canvas.view?.page(dx: 0, dy: -1) }
                Button("Move Down", systemImage: "arrow.down") { canvas.view?.page(dx: 0, dy: 1) }
                Button("Move Left", systemImage: "arrow.left") { canvas.view?.page(dx: -1, dy: 0) }
                Button("Move Right", systemImage: "arrow.right") { canvas.view?.page(dx: 1, dy: 0) }
            }
            .menuActionDismissBehavior(.disabled)
        } label: {
            barLabel("Move Around", "arrow.up.and.down.and.arrow.left.and.right")
        }
    }
    #endif
}

/// The symbol of a button over the canvas, in a space that is easy to hit.
@MainActor func barLabel(_ title: String, _ symbol: String) -> some View {
    Label(title, systemImage: symbol)
        .labelStyle(.iconOnly)
        #if os(macOS)
        .font(.ui(upTo: barScale))
        .frame(width: TextSize.scaled(28, upTo: barScale), height: TextSize.scaled(28, upTo: barScale))
        #else
        .frame(minWidth: 44, minHeight: 44)
        #endif
        .contentShape(.rect)
}
