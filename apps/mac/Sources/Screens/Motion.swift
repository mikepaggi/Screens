import AppKit
import SwiftUI

// Images that move, such as Lottie animations: the button that pauses them on
// the canvas, and how one plays in the inspector. `Shared/MotionPlayer.swift`
// plays them.

/// Pauses and plays the images that move. On glass over the canvas, only there
/// while the canvas has any.
struct MotionControl: View {
    @ObservedObject var canvas: CanvasRef

    var body: some View {
        if canvas.motion != .none {
            let playing = canvas.motion.isPlaying
            Button { canvas.view?.player.toggle() } label: {
                Label(playing ? "Pause Motion" : "Play Motion", systemImage: playing ? "pause.fill" : "play.fill")
                    .labelStyle(.iconOnly)
                    .font(.ui(upTo: barScale))
                    .frame(width: TextSize.scaled(28, upTo: barScale), height: TextSize.scaled(28, upTo: barScale))
                    .contentShape(.rect)
            }
            .help(playing ? "Pause Motion (⌥⌘P)" : "Play Motion (⌥⌘P)")
            .buttonStyle(.plain)
            .padding(4)
            .fixedSize()
            .canvasBarGlass()
        }
    }
}

/// The same in the View menu.
struct MotionCommand: View {
    @ObservedObject var canvas: CanvasRef

    var body: some View {
        Button(canvas.motion.isPlaying ? "Pause Motion" : "Play Motion") { canvas.view?.player.toggle() }
            .keyboardShortcut("p", modifiers: [.command, .option])
            .disabled(canvas.motion == .none)
    }
}

/// How an image that moves plays.
struct PlaybackSection: View {
    @ObservedObject var model: DocumentModel
    let node: DocNode
    let source: JSONValue

    var body: some View {
        if let motion = model.motion(of: node) {
            Section("Playback") {
                LabeledContent("Length", value: motion.length)
                Toggle("Loop", isOn: Binding(
                    get: { source["playback.loop"]?.bool ?? true },
                    // At a breakpoint or in a state, playing again can be the change.
                    set: { model.set("playback.loop", $0 && !model.overriding ? nil : $0, on: node.id) }))
                CommitField(title: "Still frame, in seconds", value: formatted(source["playback.still"]?.number ?? motion.still)) { save($0, motion) }
                    .help("The frame shown where nothing moves: in exported images, and with Reduce Motion on")
                    .accessibilityHint("The frame shown where nothing moves: in exported images, and with Reduce Motion on")
            }
        }
    }

    private func save(_ text: String, _ motion: MotionReply.Motion) -> Bool {
        guard let time = parseNumber(text), (0...motion.duration).contains(time) else {
            NSSound.beep()
            model.announce("Enter a time from 0 to \(formatted(motion.duration)) seconds")
            return false
        }
        return model.set("playback.still", time, on: node.id)
    }
}
