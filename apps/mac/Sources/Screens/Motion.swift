import AppKit
import SwiftUI

// Images that move, such as Lottie animations, in the inspector.
// `Shared/MotionPlayer.swift` plays them, and `Shared/Views/CanvasControls.swift`
// has the button that pauses them.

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
